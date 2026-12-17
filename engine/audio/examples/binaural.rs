//! Offline audition of exactly the same mixer used in the client, at 48 kHz.
use anyhow::Result;
use glam::Vec3;
use std::path::Path;
use tide_audio::{Bank, Bus, Listener, Mixer, Play};
fn main() -> Result<()> {
    let bank = Bank::load(Path::new("assets/sounds"))?;
    let mut events = vec![];
    for i in 0..10 {
        let a = i as f32 * std::f32::consts::PI / 9.;
        let step = bank.id(&format!(
            "step_{}{}",
            if i < 5 { "stone" } else { "metal" },
            i % 3
        ))?;
        events.push((
            i * 15840,
            Play::new(step, Bus::Steps, 1.32).at(Vec3::new(-a.cos() * 2., -1.5, -a.sin() * 2.), 0.),
        ));
    }
    for (ms, key, point, wall) in [
        (3480, "rift", Some(Vec3::new(2.8, 0., -4.)), 0.),
        (3571, "rift", Some(Vec3::new(2.8, 0., -4.)), 0.),
        (4160, "rift", Some(Vec3::new(2.8, 0., -4.)), 1.),
        (4251, "rift", Some(Vec3::new(2.8, 0., -4.)), 1.),
        (5250, "aster", None, 0.),
        (5542, "hit", None, 0.),
        (5840, "reload", None, 0.),
        (7270, "online", Some(Vec3::new(-2.5, -0.6, -1.)), 0.),
    ] {
        let mut s = Play::new(bank.id(key)?, Bus::Effects, 0.9);
        s.point = point;
        s.obstruction = wall;
        events.push((ms * 48, s));
    }
    let mut writer = hound::WavWriter::create(
        std::env::args()
            .nth(1)
            .unwrap_or_else(|| "binaural.wav".into()),
        hound::WavSpec {
            channels: 2,
            sample_rate: 48000,
            bits_per_sample: 16,
            sample_format: hound::SampleFormat::Int,
        },
    )?;
    let mut mixer = Mixer::new(bank);
    mixer.listen(Listener::default());
    let mut events = events.into_iter().peekable();
    for frame in 0..48000 * 9 {
        while events.peek().is_some_and(|(clock, _)| *clock == frame) {
            mixer.start(events.next().unwrap().1);
        }
        for x in mixer.frame() {
            writer.write_sample((x * 32767.) as i16)?;
        }
    }
    writer.finalize()?;
    Ok(())
}
