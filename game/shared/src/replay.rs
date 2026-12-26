//! Seekable match recordings. Each independently checksummed frame can start playback.
mod highlights;
use super::*;
use crate::{arena::Frame, wire::content_id};
use anyhow::Context;
use bw_modes::Rules;
pub use highlights::{Highlight, IndexJob, KeyMoment};
use std::{
    fs::File,
    io::{BufReader, BufWriter, Read, Seek, SeekFrom, Write},
};
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Sample {
    pub frame: Frame,
    pub events: Vec<Event>,
}
#[derive(Serialize, Deserialize)]
struct Header {
    version: u32,
    content: u32,
    rules: Rules,
}
// Independent of the live transport handshake version.
const FORMAT: u32 = 7;
fn write_record<T: Serialize>(writer: &mut impl Write, record: &T) -> Result<()> {
    let value = tide_net::pack(record)?;
    writer.write_all(&(value.len() as u32).to_le_bytes())?;
    writer.write_all(&tide_net::fingerprint(&value).to_le_bytes())?;
    writer.write_all(&value)?;
    Ok(())
}
fn read_record<T: serde::de::DeserializeOwned>(reader: &mut impl Read) -> Result<T> {
    let mut header = [0u8; 8];
    reader.read_exact(&mut header)?;
    let n = u32::from_le_bytes(header[..4].try_into()?) as usize;
    ensure!(n <= tide_net::MAX_PACKET, "Invalid replay length");
    let mut b = vec![0; n];
    reader.read_exact(&mut b)?;
    ensure!(
        tide_net::fingerprint(&b).to_le_bytes() == header[4..],
        "Bad replay frame checksum"
    );
    tide_net::unpack(&b)
}
pub struct Writer {
    out: BufWriter<File>,
    pending: Vec<Event>,
    every: u32,
}
impl Writer {
    pub fn create(path: &Path, rules: Rules, l: &Level) -> Result<Self> {
        let mut out = BufWriter::new(File::create(path)?);
        out.write_all(b"TIDEPLAY")?;
        write_record(
            &mut out,
            &Header {
                version: FORMAT,
                content: content_id(l),
                rules,
            },
        )?;
        Ok(Self {
            out,
            pending: vec![],
            every: (rules.hz / 16) as u32,
        })
    }
    pub fn tick(&mut self, frame: &Frame, events: &[Event]) -> Result<()> {
        self.pending.extend_from_slice(events);
        self.pending.truncate(96);
        if frame.tick == 1
            || frame.tick.is_multiple_of(self.every)
            || frame.status.phase == bw_modes::Phase::Final
        {
            write_record(&mut self.out, &(frame, &self.pending))?;
            self.pending.clear();
            if frame.tick.is_multiple_of(self.every * 16) {
                self.out.flush()?
            }
        }
        Ok(())
    }
    pub fn flush(&mut self) -> Result<()> {
        self.out.flush()?;
        Ok(())
    }
}
pub struct Reader {
    input: BufReader<File>,
    pub rules: Rules,
    offsets: std::sync::Arc<[u64]>,
    next: Option<usize>,
    catalog: Catalog,
}
impl Reader {
    fn header(input: &mut BufReader<File>) -> Result<Header> {
        let mut magic = [0; 8];
        input.read_exact(&mut magic)?;
        ensure!(&magic == b"TIDEPLAY", "Unknown recording");
        let head: Header = read_record(input)?;
        ensure!(head.version == FORMAT, "Unsupported recording version");
        Ok(head)
    }
    pub fn venue(path: &Path, root: &Path) -> Result<Venue> {
        let head = Self::header(&mut BufReader::new(File::open(path)?))?;
        Venue::matching(root, head.content)
    }
    pub fn open(path: &Path, l: &Level) -> Result<Self> {
        let mut input = BufReader::new(File::open(path)?);
        let head = Self::header(&mut input)?;
        ensure!(
            head.content == content_id(l),
            "Recording requires matching game data"
        );
        let mut offsets = vec![];
        let end = input.get_ref().metadata()?.len();
        loop {
            let start = input.stream_position()?;
            if start + 8 > end {
                break;
            }
            let mut b = [0u8; 4];
            input.read_exact(&mut b)?;
            let n = u32::from_le_bytes(b);
            ensure!(
                n > 0 && n <= tide_net::MAX_PACKET as u32,
                "Corrupt recording"
            );
            if start + 8 + u64::from(n) > end {
                break;
            }
            offsets.push(start);
            input.seek_relative(i64::from(n) + 4)?;
        }
        ensure!(!offsets.is_empty(), "Empty recording");
        Ok(Self {
            input,
            rules: head.rules.validate()?,
            offsets: offsets.into(),
            next: None,
            catalog: l.catalog.clone(),
        })
    }
    pub fn count(&self) -> usize {
        self.offsets.len()
    }
    pub fn at(&mut self, i: usize) -> Result<Sample> {
        if self.next != Some(i) {
            self.input.seek(SeekFrom::Start(
                *self.offsets.get(i).context("End of replay")?,
            ))?;
        } else {
            ensure!(i < self.count(), "End of replay");
        }
        self.next = None;
        let sample: Sample = read_record(&mut self.input)?;
        ensure!(
            sample
                .frame
                .players
                .iter()
                .enumerate()
                .all(|(i, p)| p.valid_for(i as u8, &self.catalog))
                && validation::status(&sample.frame.status)
                && sample.frame.objects.valid()
                && sample.events.len() <= 96
                && sample.events.iter().all(Event::valid),
            "Invalid replay state"
        );
        self.next = Some(i + 1);
        Ok(sample)
    }
}

/// Two decoded samples suffice for a presentation at any display rate.
/// Every *crossed* sample contributes its events once, even below 16 FPS.
pub struct Timeline {
    reader: Reader,
    index: usize,
    left: Sample,
    right: Option<Sample>,
    fresh: bool,
}
impl Timeline {
    pub fn open(path: &Path, l: &Level) -> Result<Self> {
        let mut reader = Reader::open(path, l)?;
        let left = reader.at(0)?;
        Ok(Self {
            reader,
            index: 0,
            left,
            right: None,
            fresh: true,
        })
    }
    pub fn rules(&self) -> Rules {
        self.reader.rules
    }
    pub fn duration(&self) -> f32 {
        (self.reader.count() - 1) as f32 / 16.
    }
    pub fn frame(&mut self, seconds: f32, jump: bool, event: impl FnMut(Event)) -> Result<Frame> {
        self.sampled_frame(seconds, jump, 0, |_, _, _| {}, event)
    }
    /// Visit each crossed recording sample once, regardless of display rate.
    /// On a jump, rebuild at most `history` entries including the destination.
    /// This bounded lookback deliberately emits no audio or gameplay events.
    pub fn sampled_frame(
        &mut self,
        seconds: f32,
        jump: bool,
        history: usize,
        mut sample: impl FnMut(&Frame, f32, bool),
        mut event: impl FnMut(Event),
    ) -> Result<Frame> {
        ensure!(seconds.is_finite(), "Invalid replay position");
        let position =
            (seconds.clamp(0., self.duration()) * 16.).min((self.reader.count() - 1) as f32);
        let id = position as usize;
        let seek = jump || id < self.index || id > self.index + 64;
        if self.fresh && !seek {
            sample(&self.left.frame, 0., true);
            self.left.events.iter().copied().for_each(&mut event);
        }
        self.fresh = false;
        if seek {
            let first = id.saturating_sub(history.saturating_sub(1));
            for i in first..id {
                let past = self.reader.at(i)?;
                sample(&past.frame, i as f32 / 16., i == first);
            }
            if self.index != id {
                self.left = self.reader.at(id)?;
                self.right = None;
                self.index = id;
            }
            sample(&self.left.frame, id as f32 / 16., id == first);
        }
        while self.index < id {
            self.left = match self.right.take() {
                Some(s) => s,
                None => self.reader.at(self.index + 1)?,
            };
            self.index += 1;
            sample(&self.left.frame, self.index as f32 / 16., false);
            self.left.events.iter().copied().for_each(&mut event);
        }
        if self.index + 1 < self.reader.count() && self.right.is_none() {
            self.right = Some(self.reader.at(self.index + 1)?);
        }
        let mut out = self.left.frame.clone();
        if let Some(r) = &self.right {
            interpolate(&mut out, &r.frame, position.fract());
        }
        Ok(out)
    }
}
fn interpolate(frame: &mut Frame, next: &Frame, t: f32) {
    if frame.status.round != next.status.round || next.tick <= frame.tick || t <= 0. {
        return;
    }
    // Keep tick-driven animation and device lights on presentation time.
    // Discrete game events still belong to their original stored samples.
    frame.tick += ((next.tick - frame.tick) as f32 * t) as u32;
    let mix = |a: f32, b: f32| a + (b - a) * t;
    if frame.status.phase == next.status.phase {
        frame.status.remaining = mix(frame.status.remaining, next.status.remaining);
        if frame.status.actor == next.status.actor {
            frame.status.progress = mix(frame.status.progress, next.status.progress);
        }
    }
    for (p, q) in frame.players.iter_mut().zip(&next.players) {
        if p.alive() != q.alive()
            || p.name != q.name
            || p.body.feet.distance_squared(q.body.feet) > 9.
        {
            continue;
        }
        p.body.feet = p.body.feet.lerp(q.body.feet, t);
        p.body.velocity = p.body.velocity.lerp(q.body.velocity, t);
        let yaw = q.look.yaw - p.look.yaw;
        let a = p.look.yaw + yaw.sin().atan2(yaw.cos()) * t;
        p.look.yaw = a.sin().atan2(a.cos());
        p.look.pitch = mix(p.look.pitch, q.look.pitch);
        p.dead_time = mix(p.dead_time, q.dead_time);
        if p.kit.kind() == q.kit.kind() && p.kit.shots == q.kit.shots {
            p.kit.since_fire = mix(p.kit.since_fire, q.kit.since_fire);
            p.kit.recoil = p.kit.recoil.lerp(q.kit.recoil, t);
            if p.kit.reload >= q.kit.reload {
                p.kit.reload = mix(p.kit.reload, q.kit.reload);
            }
            if p.kit.draw >= q.kit.draw {
                p.kit.draw = mix(p.kit.draw, q.kit.draw);
            }
        }
    }
    for g in &mut frame.objects.flying {
        if let Some(h) = next.objects.flying.iter().find(|h| {
            g.owner == h.owner && g.kind == h.kind && h.age >= g.age && h.age - g.age < 0.1
        }) {
            g.pos = g.pos.lerp(h.pos, t);
            g.age = mix(g.age, h.age);
        }
    }
    for s in &mut frame.objects.smoke {
        if let Some(r) = next
            .objects
            .smoke
            .iter()
            .find(|r| s.pos == r.pos && r.age >= s.age)
        {
            s.age = mix(s.age, r.age);
        }
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn smooth_camera_events_and_seek() -> Result<()> {
        let l = Level::load(Path::new("../../assets"))?;
        let rules = Rules::default();
        let mut a = arena::Arena::new(&l, rules);
        let file =
            std::env::temp_dir().join(format!("tide-replay-{}-test.replay", std::process::id()));
        {
            let mut writer = Writer::create(&file, rules, &l)?;
            for i in 0..8 {
                a.frame.tick = 4 * (i + 1);
                a.frame.players[0].body.feet.x = i as f32;
                a.frame.players[0].look.yaw = if i == 0 { 3.1 } else { -3.1 };
                writer.tick(
                    &a.frame,
                    &[Event::Break {
                        pos: Vec3::X * i as f32,
                    }],
                )?;
            }
            writer.flush()?;
        }
        let mut replay = Timeline::open(&file, &l)?;
        let mut events = vec![];
        let f = replay.frame(0.5 / 16., false, |e| events.push(e))?;
        assert_eq!(f.tick, 6);
        assert_eq!(f.players[0].body.feet.x, 0.5);
        assert!(f.players[0].look.yaw.abs() > 3.13);
        replay.frame(5.7 / 16., false, |e| events.push(e))?;
        replay.frame(5.8 / 16., false, |e| events.push(e))?;
        assert_eq!(events.len(), 6);
        let f = replay.frame(2. / 16., true, |_| panic!("repeated sound after a seek"))?;
        assert_eq!(f.players[0].body.feet.x, 2.);
        let mut visited = vec![];
        replay.sampled_frame(
            6.4 / 16.,
            true,
            3,
            |frame, t, reset| {
                visited.push((frame.tick, t, reset));
            },
            |_| panic!("a historical event was emitted"),
        )?;
        assert_eq!(
            visited,
            [
                (20, 4. / 16., true),
                (24, 5. / 16., false),
                (28, 6. / 16., false)
            ]
        );
        visited.clear();
        replay.sampled_frame(
            6.8 / 16.,
            false,
            3,
            |_, _, _| panic!("repeated sample"),
            |_| panic!("repeated event"),
        )?;
        replay.sampled_frame(
            7. / 16.,
            false,
            3,
            |f, t, r| visited.push((f.tick, t, r)),
            |e| events.push(e),
        )?;
        assert_eq!(visited, [(32, 7. / 16., false)]);
        assert_eq!(events.len(), 7);
        drop(replay);
        std::fs::remove_file(file)?;
        Ok(())
    }
}
