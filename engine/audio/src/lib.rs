//! 48 kHz spatial mixer. Events, not samples, cross the bounded command queue.
//! Stereo convolution uses short measured HRIRs. The device callback never
//! touches the map, files or render thread state.
mod mic;
use anyhow::{Context, Result, ensure};
use cpal::{
    self, FromSample, SizedSample,
    traits::{DeviceTrait, HostTrait, StreamTrait},
};
use glam::{Quat, Vec2, Vec3, Vec4};
pub use mic::Microphone;
use serde::{Deserialize, Serialize};
use std::{
    collections::HashMap,
    path::Path,
    sync::mpsc::{self, Receiver, SyncSender},
};

pub const RATE: u32 = 48000;
const TAPS: usize = 96;
const AZ: usize = 24;
const EL: usize = 7;
const LIMIT: usize = 48;
#[derive(Clone, Copy, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct Levels {
    pub master: f32,
    pub effects: f32,
    pub steps: f32,
    pub ambience: f32,
    pub cues: f32,
    pub headphones: bool,
    pub radio: f32,
}
impl Default for Levels {
    fn default() -> Self {
        Self {
            master: 0.8,
            effects: 0.89,
            steps: 1.,
            ambience: 0.47,
            cues: 0.83,
            headphones: true,
            radio: 0.8,
        }
    }
}
#[derive(Debug, Copy, Clone, Default)]
pub enum Bus {
    #[default]
    Effects,
    Steps,
    Ambience,
    Cues,
}
impl Levels {
    fn gain(self, bus: Bus) -> f32 {
        (self.master
            * match bus {
                Bus::Effects => self.effects,
                Bus::Steps => self.steps,
                Bus::Ambience => self.ambience,
                Bus::Cues => self.cues,
            })
        .clamp(0., 1.)
    }
}
#[derive(Default, Debug, Clone, Copy)]
pub struct Listener {
    pub origin: Vec3,
    pub rotation: Quat,
    pub levels: Levels,
}
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Id(usize);
#[derive(Debug, Clone, Copy)]
pub struct Play {
    pub id: Id,
    pub bus: Bus,
    pub gain: f32,
    pub pitch: f32,
    pub point: Option<Vec3>,
    pub obstruction: f32,
    pub repeat: bool,
}
impl Play {
    pub fn new(id: Id, bus: Bus, gain: f32) -> Self {
        Self {
            id,
            bus,
            gain,
            pitch: 1.,
            point: None,
            obstruction: 0.,
            repeat: false,
        }
    }
    pub fn at(mut self, point: Vec3, obstruction: f32) -> Self {
        self.point = Some(point);
        self.obstruction = obstruction;
        self
    }
    pub fn pitch(mut self, pitch: f32) -> Self {
        self.pitch = pitch;
        self
    }
}
type Filter = [Vec4; TAPS / 4];
struct Response {
    left: Filter,
    right: Filter,
}
struct Library {
    samples: Vec<Vec<f32>>,
    filters: Vec<Response>,
}
pub struct Bank {
    data: Library,
    names: HashMap<String, Id>,
}
impl Bank {
    pub fn load(root: &Path) -> Result<Self> {
        let mut names = HashMap::new();
        let mut samples = Vec::new();
        let mut paths = std::fs::read_dir(root)?
            .map(|x| x.map(|e| e.path()))
            .collect::<std::io::Result<Vec<_>>>()?;
        paths.sort();
        for p in paths {
            if !p.extension().is_some_and(|x| x == "wav") {
                continue;
            }
            let mut wav = hound::WavReader::open(&p)?;
            let spec = wav.spec();
            ensure!(
                spec.sample_rate == RATE
                    && spec.channels == 1
                    && spec.bits_per_sample == 16
                    && wav.len() <= RATE * 300,
                "Expected mono PCM16 48 kHz, at most five minutes in {}",
                p.display()
            );
            let signal = wav
                .samples::<i16>()
                .map(|s| s.map(|v| v as f32 / 32768.))
                .collect::<Result<Vec<_>, _>>()?;
            ensure!(signal.len() > 1, "Empty {}", p.display());
            names.insert(
                p.file_stem()
                    .context("unnamed wave")?
                    .to_string_lossy()
                    .to_string(),
                Id(samples.len()),
            );
            samples.push(signal);
        }
        ensure!(!samples.is_empty(), "No WAVs in {}", root.display());
        let path = root.join("kemar.bin");
        let mut filters = vec![];
        if path.is_file() {
            let bytes = std::fs::read(path)?;
            ensure!(
                bytes.len() == 8 + AZ * EL * 2 * TAPS * 4 && &bytes[..8] == b"BWKEMAR1",
                "Invalid HRTF bank"
            );
            let mut floats = bytes[8..]
                .as_chunks::<4>()
                .0
                .iter()
                .map(|b| f32::from_le_bytes(*b));
            let mut read = || {
                std::array::from_fn(|_| {
                    Vec4::from_array(std::array::from_fn(|_| floats.next().unwrap()))
                })
            };
            for _ in 0..AZ * EL {
                let response = Response {
                    left: read(),
                    right: read(),
                };
                ensure!(
                    response
                        .left
                        .iter()
                        .chain(&response.right)
                        .all(|v| v.is_finite() && v.abs().max_element() <= 4.),
                    "Invalid HRTF coefficient"
                );
                filters.push(response);
            }
        }
        Ok(Self {
            data: Library { samples, filters },
            names,
        })
    }
    pub fn id(&self, key: &str) -> Result<Id> {
        self.names
            .get(key)
            .copied()
            .with_context(|| format!("Missing sound {key}"))
    }
    pub fn count(&self) -> usize {
        self.names.len()
    }
    pub fn hrtf(&self) -> bool {
        !self.data.filters.is_empty()
    }
}
#[derive(Clone, Copy)]
struct Route {
    gain: Vec2,
    filter: Option<usize>,
    damp: f32,
}
impl Play {
    fn route(self, listener: Listener, hrtf: bool) -> Route {
        let mut volume = self.gain.clamp(0., 3.) * listener.levels.gain(self.bus);
        let mut pan = Vec2::splat(0.707);
        let mut filter = None;
        let mut damp = 1.;
        if let Some(pos) = self.point {
            let offset = listener.rotation.inverse() * (pos - listener.origin);
            let dir = offset.normalize_or_zero();
            let blocked = self.obstruction.clamp(0., 1.);
            let d = offset.length();
            volume *= (1. - blocked * 0.73) / (1. + 0.115 * (d - 1.).max(0.) + d * d * 0.002);
            damp = 0.96 / (1. + blocked * 8. + d * 0.021);
            if listener.levels.headphones && hrtf && d > 0.2 {
                let az = (dir.x.atan2(-dir.z) * AZ as f32 / std::f32::consts::TAU).round() as isize;
                let row = (dir.y.clamp(-1., 1.).asin().to_degrees() / 20.)
                    .round()
                    .clamp(-3., 3.) as isize
                    + 3;
                filter = Some(row as usize * AZ + az.rem_euclid(AZ as isize) as usize);
                pan = Vec2::splat(0.67);
            } else {
                let x = 0.92 * dir.x;
                pan = Vec2::new(((1. - x) * 0.5).sqrt(), ((1. + x) * 0.5).sqrt());
            }
        }
        Route {
            gain: pan * volume,
            filter,
            damp,
        }
    }
}
struct Voice {
    play: Play,
    cursor: f32,
    route: Route,
    sample: f32,
    buffer: [f32; TAPS * 2],
    index: usize,
    previous: Option<usize>,
    transition: f32,
    volume: Vec2,
}
impl Voice {
    fn new(p: Play, route: Route) -> Self {
        Self {
            play: p,
            cursor: 0.,
            route,
            sample: 0.,
            buffer: [0.; TAPS * 2],
            index: 0,
            previous: route.filter,
            transition: 1.,
            volume: route.gain,
        }
    }
    fn update(&mut self, route: Route) {
        if self.route.filter != route.filter {
            self.previous = self.route.filter;
            self.transition = 0.;
        }
        self.route = route;
    }
    #[inline]
    fn spatial(&self, filters: &[Response], key: Option<usize>) -> Vec2 {
        let Some(i) = key else {
            return Vec2::splat(self.sample);
        };
        let f = &filters[i];
        let b = &self.buffer[self.index..self.index + TAPS];
        let mut l = Vec4::ZERO;
        let mut r = Vec4::ZERO;
        for (i, chunk) in b.as_chunks::<4>().0.iter().enumerate() {
            let input = Vec4::from_slice(chunk);
            l += input * f.left[i];
            r += input * f.right[i];
        }
        Vec2::new(l.element_sum(), r.element_sum())
    }
    #[inline]
    fn next(&mut self, data: &Library) -> Option<Vec2> {
        let samples = &data.samples[self.play.id.0];
        if self.cursor >= samples.len() as f32 {
            if self.play.repeat {
                self.cursor -= samples.len() as f32;
            } else if self.cursor >= (samples.len() + TAPS * 2) as f32 {
                return None;
            }
        }
        let i = self.cursor as usize;
        let f = self.cursor.fract();
        let x = samples.get(i).copied().unwrap_or_default();
        let y = samples.get(i + 1).copied().unwrap_or_default();
        self.cursor += self.play.pitch;
        self.sample += ((x + (y - x) * f) - self.sample) * self.route.damp;
        self.volume += (self.route.gain - self.volume) * 0.012;
        if self.play.point.is_some() {
            self.index = if self.index == 0 {
                TAPS - 1
            } else {
                self.index - 1
            };
            self.buffer[self.index] = self.sample;
            self.buffer[self.index + TAPS] = self.sample;
        }
        let mut value = self.spatial(&data.filters, self.route.filter);
        if self.transition < 1. {
            value = self
                .spatial(&data.filters, self.previous)
                .lerp(value, self.transition);
            self.transition += 1. / 240.;
        }
        Some(value * self.volume)
    }
}
// Two looping tracks outside the spatial voice budget. No allocation, file
// access or phase reset when the player reverses a transition from the menu.
#[derive(Default, Clone, Copy)]
struct Bed {
    id: Option<Id>,
    cursor: usize,
    mix: f32,
    gain: f32,
}
const FADE_FRAMES: usize = RATE as usize / 3;
#[derive(Default)]
struct Background {
    beds: [Bed; 2],
    current: usize,
}
impl Background {
    fn select(&mut self, id: Id, gain: f32) {
        if let Some(i) = self.beds.iter().position(|b| b.id == Some(id)) {
            self.current = i;
            self.beds[i].gain = gain;
            return;
        }
        // If there is a third request mid-fade, keep the louder of the old pair.
        self.current = usize::from(self.beds[0].mix > self.beds[1].mix);
        self.beds[self.current] = Bed {
            id: Some(id),
            gain,
            ..Bed::default()
        };
    }
    #[inline]
    fn next(&mut self, data: &Library, levels: Levels) -> f32 {
        let mut sample = 0.;
        for (i, b) in self.beds.iter_mut().enumerate() {
            let Some(id) = b.id else { continue };
            let step = 1. / FADE_FRAMES as f32;
            b.mix = if i == self.current {
                (b.mix + step).min(1.)
            } else {
                (b.mix - step).max(0.)
            };
            if b.mix == 0. {
                b.id = None;
                continue;
            }
            let audio = &data.samples[id.0];
            sample += audio[b.cursor] * b.gain * b.mix;
            b.cursor += 1;
            if b.cursor == audio.len() {
                b.cursor = 0;
            }
        }
        sample * 0.707 * levels.gain(Bus::Ambience)
    }
}
pub struct Mixer {
    data: Library,
    background: Background,
    active: Vec<Voice>,
    ears: Listener,
    radio: tide_voice::Playout,
    output: tide_voice::Output,
    last: [f32; 2],
    phase: u32,
}
impl Mixer {
    pub fn new(bank: Bank) -> Self {
        let (output, radio) = tide_voice::channel();
        Self {
            radio,
            output,
            last: [0.; 2],
            phase: 0,
            data: bank.data,
            background: Background::default(),
            active: Vec::with_capacity(LIMIT),
            ears: Listener::default(),
        }
    }
    pub fn listen(&mut self, ears: Listener) {
        self.ears = ears;
        for v in &mut self.active {
            v.update(v.play.route(ears, !self.data.filters.is_empty()));
        }
    }
    pub fn start(&mut self, mut play: Play) {
        if play.id.0 >= self.data.samples.len()
            || !play.gain.is_finite()
            || !play.pitch.is_finite()
            || play.point.is_some_and(|p| !p.is_finite())
        {
            return;
        }
        play.pitch = play.pitch.clamp(0.51, 1.94);
        let route = play.route(self.ears, !self.data.filters.is_empty());
        let priority = |r: Route| r.gain.max_element();
        if !play.repeat && priority(route) < 0.001 {
            return;
        }
        if self.active.len() >= LIMIT {
            let Some((i, v)) = self
                .active
                .iter()
                .enumerate()
                .filter(|(_, v)| !v.play.repeat)
                .min_by(|a, b| priority(a.1.route).total_cmp(&priority(b.1.route)))
            else {
                return;
            };
            if priority(v.route) > priority(route) {
                return;
            }
            self.active.swap_remove(i);
        }
        self.active.push(Voice::new(play, route))
    }
    pub fn frame(&mut self) -> [f32; 2] {
        let mut s = Vec2::splat(self.background.next(&self.data, self.ears.levels));
        self.active.retain_mut(|v| {
            if let Some(y) = v.next(&self.data) {
                s += y;
                true
            } else {
                false
            }
        });
        // Team radio is non-spatial and independent of the spatial SFX cap.
        const RATIO: u32 = RATE / tide_voice::RATE;
        if self.phase == 0 {
            self.last = [self.last[1], self.radio.sample()];
        }
        let levels = self.ears.levels;
        let t = self.phase as f32 / RATIO as f32;
        self.phase = (self.phase + 1) % RATIO;
        let radio = self.last[0] * (1. - t) + self.last[1] * t;
        s += Vec2::splat(radio * (levels.master * levels.radio).clamp(0., 1.));
        let s = s * 1.17;
        (s / (Vec2::ONE + s.abs() * 0.52))
            .clamp(-Vec2::ONE, Vec2::ONE)
            .to_array()
    }
}
enum Command {
    Ears(Listener),
    Background(Id, f32),
    Start(Play),
    Reset,
}
pub struct Audio {
    _output: Option<cpal::Stream>,
    pub radio: tide_voice::Output,
    tx: SyncSender<Command>,
}
/// Pull the same stereo mix used by the device callback, without opening
/// either a speaker or a microphone. The caller supplies the sample clock.
pub struct Offline {
    rx: Receiver<Command>,
    mixer: Mixer,
}
impl Offline {
    pub fn fill(&mut self, samples: &mut [[f32; 2]]) {
        pump(&mut self.mixer, &self.rx);
        for frame in samples {
            *frame = self.mixer.frame()
        }
    }
}
fn pump(mixer: &mut Mixer, rx: &Receiver<Command>) {
    mixer.radio.poll();
    for cmd in rx.try_iter().take(384) {
        match cmd {
            Command::Ears(ears) => mixer.listen(ears),
            Command::Background(id, gain) => {
                if id.0 < mixer.data.samples.len() && gain.is_finite() {
                    mixer.background.select(id, gain.clamp(0., 3.));
                }
            }
            Command::Start(fx) => mixer.start(fx),
            Command::Reset => mixer.active.retain(|v| v.play.repeat),
        }
    }
}
impl Audio {
    pub fn offline(bank: Bank) -> (Self, Offline) {
        let (tx, rx) = mpsc::sync_channel(384);
        let mixer = Mixer::new(bank);
        let radio = mixer.output.clone();
        (
            Self {
                _output: None,
                tx,
                radio,
            },
            Offline { rx, mixer },
        )
    }
    pub fn open(bank: Bank) -> Result<Self> {
        let host = cpal::default_host();
        let device = host.default_output_device().context("No playback device")?;
        let config = device.default_output_config()?;
        let fmt = config.sample_format();
        let config = config.config();
        ensure!(
            config.channels > 0 && config.sample_rate.0 >= 8000,
            "Unsupported output"
        );
        let (tx, rx) = mpsc::sync_channel(384);
        tracing::info!(name=?device.name(),hz=config.sample_rate.0,channels=config.channels,hrtf=bank.hrtf(),"audio output");
        let mixer = Mixer::new(bank);
        let radio = mixer.output.clone();
        let stream = match fmt {
            cpal::SampleFormat::F32 => stream::<f32>(&device, &config, rx, mixer),
            cpal::SampleFormat::I16 => stream::<i16>(&device, &config, rx, mixer),
            cpal::SampleFormat::U16 => stream::<u16>(&device, &config, rx, mixer),
            cpal::SampleFormat::I32 => stream::<i32>(&device, &config, rx, mixer),
            cpal::SampleFormat::F64 => stream::<f64>(&device, &config, rx, mixer),
            _ => anyhow::bail!("Unsupported output format {fmt:?}"),
        }?;
        stream.play()?;
        Ok(Self {
            _output: Some(stream),
            radio,
            tx,
        })
    }
    pub fn play(&self, request: Play) {
        let _ = self.tx.try_send(Command::Start(request));
    }
    pub fn update(&self, listener: Listener) {
        let _ = self.tx.try_send(Command::Ears(listener));
    }
    /// Retry next frame if the bounded output queue is currently full.
    pub fn ambience(&self, id: Id, gain: f32) -> bool {
        self.tx.try_send(Command::Background(id, gain)).is_ok()
    }
    pub fn clear_oneshots(&self) {
        let _ = self.tx.try_send(Command::Reset);
    }
}
fn stream<T: SizedSample + FromSample<f32>>(
    device: &cpal::Device,
    config: &cpal::StreamConfig,
    rx: Receiver<Command>,
    mut mixer: Mixer,
) -> Result<cpal::Stream> {
    let ratio = RATE as f32 / config.sample_rate.0 as f32;
    let n = config.channels as usize;
    let mut phase = 0.;
    let mut a = Vec2::ZERO;
    let mut b = a;
    Ok(device.build_output_stream(
        config,
        move |samples: &mut [T], _| {
            pump(&mut mixer, &rx);
            for channels in samples.chunks_exact_mut(n) {
                while phase >= 1. {
                    phase -= 1.;
                    a = b;
                    b = Vec2::from(mixer.frame());
                }
                let v = a.lerp(b, phase);
                phase += ratio;
                if n == 1 {
                    channels[0] = T::from_sample((v.x + v.y) * 0.5)
                } else {
                    channels[0] = T::from_sample(v.x);
                    channels[1] = T::from_sample(v.y);
                    channels[2..].fill(T::from_sample(0.));
                }
            }
        },
        |e| tracing::warn!("audio stream: {e}"),
        None,
    )?)
}
#[cfg(test)]
mod tests {
    use super::*;
    fn load() -> Bank {
        Bank::load(&Path::new(env!("CARGO_MANIFEST_DIR")).join("../../assets/sounds")).unwrap()
    }
    #[test]
    fn background_crossfades_without_losing_phase_or_occupying_a_spatial_voice() {
        let bank = load();
        let [coast, summit] = ["coast", "summit"].map(|key| bank.id(key).unwrap());
        let (output, mut offline) = Audio::offline(bank);
        let mut block = vec![[0.; 2]; FADE_FRAMES + 8];
        assert!(output.ambience(coast, 0.21));
        offline.fill(&mut block);
        assert!(block.iter().any(|f| f[0].abs() > 0.003));
        assert!(output.ambience(summit, 0.21));
        output.clear_oneshots();
        offline.fill(&mut block[..FADE_FRAMES / 2]);
        for b in offline.mixer.background.beds {
            assert!((b.mix - 0.5).abs() < 0.001);
        }
        assert!(output.ambience(coast, 0.21));
        offline.fill(&mut block);
        let background = &offline.mixer.background;
        let retained = background.beds[background.current];
        assert_eq!(retained.id, Some(coast));
        assert_eq!(retained.cursor, 2 * block.len() + FADE_FRAMES / 2);
        assert!(background.beds[1 - background.current].id.is_none());
        assert!(offline.mixer.active.is_empty());
        let mut ears = Listener::default();
        ears.levels.ambience = 0.;
        output.update(ears);
        offline.fill(&mut block);
        assert!(block.iter().all(|f| *f == [0.; 2]));
    }

    #[test]
    fn summit_loop_has_no_seam_and_is_quieter_than_nearby_footsteps() {
        let bank = load();
        let wind = &bank.data.samples[bank.id("summit").unwrap().0];
        assert_eq!(wind.len(), 16 * RATE as usize);
        assert!((wind[0] - wind[wind.len() - 1]).abs() < 0.02);
        let count = RATE as usize / 8;
        let rms = |x: &[f32]| (x.iter().map(|v| v * v).sum::<f32>() / x.len() as f32).sqrt();
        let peak = wind.chunks_exact(count).map(rms).fold(0.0_f32, f32::max);
        let levels = Levels::default();
        let bed = peak * 0.21 * levels.gain(Bus::Ambience);
        for key in ["step_snow0", "step_snow1", "step_snow2"] {
            let step = &bank.data.samples[bank.id(key).unwrap().0];
            let near = rms(&step[..count]) * 0.38 * levels.gain(Bus::Steps);
            assert!(near > 3.16 * bed, "{key}: {near} vs {bed}");
        }
    }
    #[test]
    fn offline_blocks_follow_the_same_listener_events_and_samples_as_mixer() {
        let bank = load();
        let play = Play::new(bank.id("rift").unwrap(), Bus::Effects, 0.75).at(Vec3::X * 2., 0.17);
        let mut reference = Mixer::new(load());
        let ears = Listener::default();
        reference.listen(ears);
        reference.start(play);
        let (output, mut offline) = Audio::offline(bank);
        output.update(ears);
        output.play(play);
        let mut block = vec![[0.; 2]; RATE as usize / 30];
        let mut loud = 0.;
        for _ in 0..4 {
            offline.fill(&mut block);
            for frame in &block {
                assert_eq!(*frame, reference.frame());
                loud += frame[0].abs() + frame[1].abs();
            }
        }
        assert!(loud > 0.01);
        output.clear_oneshots();
        offline.fill(&mut block);
        assert!(block.iter().all(|frame| *frame == [0., 0.]));
    }
    fn energy(x: f32, occlusion: f32, phones: bool) -> Vec2 {
        let bank = load();
        let sound =
            Play::new(bank.id("rift").unwrap(), Bus::Effects, 0.5).at(Vec3::X * x, occlusion);
        let mut mixer = Mixer::new(bank);
        let mut ears = Listener::default();
        ears.levels.headphones = phones;
        mixer.listen(ears);
        mixer.start(sound);
        (0..12000)
            .map(|_| {
                let f = Vec2::from(mixer.frame());
                f * f
            })
            .sum()
    }
    #[test]
    fn radio_resamples_to_both_ears_and_respects_both_gains() {
        let mut mixer = Mixer::new(load());
        let out = mixer.output.clone();
        for seq in 1..=6 {
            assert!(out.push(tide_voice::Packet {
                sender: 3,
                stream: 18,
                seq,
                block: tide_voice::Block::encode(&[12000; tide_voice::SAMPLES]),
            }));
        }
        mixer.radio.poll();
        assert_eq!(out.active(), 1 << 3);
        let block = tide_voice::SAMPLES * RATE as usize / tide_voice::RATE as usize;
        for _ in 0..2 * block {
            assert_eq!(mixer.frame(), [0.; 2]);
        }
        for _ in 0..block / 2 {
            mixer.frame();
        }
        let [l, r] = mixer.frame();
        assert_eq!(l, r);
        assert!(l > 0.16 && l < 0.4);
        let mut ears = Listener::default();
        ears.levels.radio = 0.;
        mixer.listen(ears);
        assert_eq!(mixer.frame(), [0.; 2]);
        ears.levels.radio = 1.;
        ears.levels.master = 0.;
        mixer.listen(ears);
        assert_eq!(mixer.frame(), [0.; 2]);
        mixer.listen(Listener::default());
        assert!(mixer.frame()[0] > 0.16);
        out.toggle_mute(3);
        mixer.radio.poll();
        for _ in 0..6 {
            mixer.frame();
        }
        assert_eq!(out.active(), 0);
        for _ in 0..block {
            assert_eq!(mixer.frame(), [0.; 2]);
        }
    }
    #[test]
    fn stereo_tracks_direction_and_obstruction() {
        assert!(load().hrtf());
        for h in [false, true] {
            let r = energy(2., 0., h);
            let l = energy(-2., 0., h);
            assert!(r.y > r.x * 1.75 && l.x > l.y * 1.75, "{r} {l}");
            let wall = energy(2., 1., h);
            let far = energy(20., 0., h);
            assert!(r.y > wall.y * 4. && r.y > far.y * 4.);
        }
    }
    #[test]
    fn command_burst_caps_voices_and_does_not_clip() {
        let bank = load();
        let id = bank.id("confirm").unwrap();
        let mut m = Mixer::new(bank);
        for _ in 0..512 {
            m.start(Play::new(id, Bus::Cues, 2.));
        }
        assert_eq!(m.active.len(), LIMIT);
        for _ in 0..25000 {
            assert!(m.frame().into_iter().all(|v| v.abs() <= 1.));
        }
        assert!(m.active.is_empty());
    }
}
