use anyhow::Result;
use bw_shared::{Event, Level, Venue};
use glam::Vec3;
use std::path::Path;
use tide_audio::{Audio, Bank, Bus, Id, Levels, Listener, Play};
use tide_core::Camera;
use tide_physics::Surface;

pub struct Sound {
    output: Audio,
    shots: [Id; 8],
    step: [[Id; 3]; 5],
    beds: [Id; 2],
    mountain: Option<bool>,
    impact: [Id; 5],
    reload: Id,
    detonate: Id,
    smoke: Id,
    discard: Id,
    confirm: Id,
    hit: Id,
    online: Id,
    offline: Id,
    tick: Id,
    rally: Id,
    danger: Id,
    switch: Id,
    seq: usize,
    ear: Vec3,
    next: f32,
    slot: usize,
}
fn index(surface: Surface, snow: bool) -> usize {
    match surface {
        Surface::Stone if snow => 4,
        Surface::Stone => 0,
        Surface::Wood => 1,
        Surface::Metal => 2,
        Surface::Glass => 3,
    }
}
impl Sound {
    pub fn radio(&self) -> tide_voice::Output {
        self.output.radio.clone()
    }
    pub fn load(root: &Path, levels: Levels) -> Result<Self> {
        Ok(Self::initialize(root, levels, false)?.0)
    }
    pub fn offline(root: &Path, levels: Levels) -> Result<(Self, tide_audio::Offline)> {
        let (sound, sink) = Self::initialize(root, levels, true)?;
        Ok((sound, sink.expect("offline audio initialized")))
    }
    fn initialize(
        root: &Path,
        levels: Levels,
        offline: bool,
    ) -> Result<(Self, Option<tide_audio::Offline>)> {
        let bank = Bank::load(&root.join("sounds"))?;
        let mut shots = [Id::default(); 8];
        let mut step = [[Id::default(); 3]; 5];
        let mut impact = [Id::default(); 5];
        for (i, key) in [
            "rift", "aster", "kestrel", "flux", "quarry", "fin", "throw", "throw",
        ]
        .into_iter()
        .enumerate()
        {
            shots[i] = bank.id(key)?;
        }
        for (i, key) in ["stone", "wood", "metal", "glass", "snow"]
            .into_iter()
            .enumerate()
        {
            impact[i] = bank.id(&format!("impact_{key}"))?;
            for (j, step) in step[i].iter_mut().enumerate() {
                *step = bank.id(&format!("step_{key}{j}"))?;
            }
        }
        let mut sink = None;
        let sound = Self {
            shots,
            beds: [bank.id("coast")?, bank.id("summit")?],
            mountain: None,
            step,
            impact,
            reload: bank.id("reload")?,
            detonate: bank.id("burst")?,
            smoke: bank.id("mist")?,
            discard: bank.id("break")?,
            confirm: bank.id("confirm")?,
            hit: bank.id("hit")?,
            online: bank.id("online")?,
            offline: bank.id("offline")?,
            tick: bank.id("tick")?,
            rally: bank.id("call_rally")?,
            danger: bank.id("call_danger")?,
            switch: bank.id("switch")?,
            output: if offline {
                let (tx, rx) = Audio::offline(bank);
                sink = Some(rx);
                tx
            } else {
                Audio::open(bank)?
            },
            seq: 0,
            ear: Vec3::ZERO,
            next: 0.,
            slot: usize::MAX,
        };
        sound.output.update(Listener {
            levels,
            ..Default::default()
        });
        Ok((sound, sink))
    }
    pub fn ears(&mut self, cam: Camera, levels: Levels, venue: Venue, practice: bool) {
        let mountain = venue == Venue::Fjell && !practice;
        if self.mountain != Some(mountain)
            && self.output.ambience(self.beds[usize::from(mountain)], 0.21)
        {
            self.mountain = Some(mountain);
        }
        self.ear = cam.eye;
        self.output.update(Listener {
            origin: cam.eye,
            rotation: cam.look.rotation(),
            levels,
        })
    }
    pub fn reset(&mut self) {
        self.output.clear_oneshots();
        self.next = 0.;
        self.slot = usize::MAX;
    }
    pub fn callout(&self, kind: bw_shared::callouts::Intent) {
        let sound = match kind {
            bw_shared::callouts::Intent::Rally => self.rally,
            bw_shared::callouts::Intent::Danger => self.danger,
        };
        self.output.play(Play::new(sound, Bus::Cues, 0.43));
    }
    pub fn device(&mut self, level: &Level, device: Option<Vec3>, remaining: f32, slot: usize) {
        if slot != self.slot {
            if self.slot != usize::MAX {
                self.output.play(Play::new(self.switch, Bus::Effects, 0.52))
            }
            self.slot = slot;
        }
        if let Some(pos) = device {
            if self.next == 0. || remaining <= self.next || remaining > self.next + 1.2 {
                self.emit(level, Some(pos), Play::new(self.tick, Bus::Cues, 1.1));
                self.next = remaining - (remaining / 28.).clamp(0.14, 0.92);
            }
        } else {
            self.next = 0.
        }
    }
    fn emit(&self, l: &Level, pos: Option<Vec3>, mut play: Play) {
        if let Some(p) = pos {
            let end = p + (self.ear - p).normalize_or_zero() * 0.045;
            let obstruction = if l.world.clear(self.ear, end) { 0. } else { 1. };
            play = play.at(p, obstruction)
        }
        self.output.play(play)
    }
    pub fn event(&mut self, l: &Level, own: u8, event: Event) {
        let point = |source: u8, pos: Vec3| (own != source).then_some(pos);
        let (p, play) = match event {
            Event::Shot {
                source, pos, kind, ..
            } => (
                point(source, pos),
                Play::new(
                    self.shots[kind.index()],
                    Bus::Effects,
                    if own == source { 0.94 } else { 1.25 },
                )
                .pitch(0.977 + ((self.seq * 13) % 8) as f32 * 0.006),
            ),
            Event::Hit { source, kill, .. } if source == own => (
                None,
                Play::new(if kill { self.confirm } else { self.hit }, Bus::Cues, 0.7),
            ),
            Event::Step {
                source,
                pos,
                surface,
            } => {
                if self.ear.distance_squared(pos) > 19. * 19. {
                    return;
                }
                let v = if own == source { 0.38 } else { 1.16 };
                (
                    point(source, pos + Vec3::Y * 0.07),
                    Play::new(
                        self.step
                            [index(surface, self.mountain == Some(true) && pos.y.abs() < 0.08)]
                            [self.seq % 3],
                        Bus::Steps,
                        v,
                    ),
                )
            }
            Event::Impact {
                point,
                normal,
                surface,
                ..
            } => (
                Some(point + normal * 0.04),
                Play::new(
                    self.impact[index(
                        surface,
                        self.mountain == Some(true) && normal.y > 0.9 && point.y.abs() < 0.08,
                    )],
                    Bus::Effects,
                    0.53,
                ),
            ),
            Event::Reload { source, pos } => (
                point(source, pos),
                Play::new(self.reload, Bus::Effects, 0.69),
            ),
            Event::Burst { pos, smoke } => (
                Some(pos),
                Play::new(
                    if smoke { self.smoke } else { self.detonate },
                    Bus::Effects,
                    1.62,
                ),
            ),
            Event::Break { pos } => (
                Some(pos + Vec3::Y * 0.4),
                Play::new(self.discard, Bus::Effects, 1.1),
            ),
            Event::Plant { pos } => (Some(pos), Play::new(self.online, Bus::Cues, 1.3)),
            Event::Defuse { pos } => (Some(pos), Play::new(self.offline, Bus::Cues, 1.3)),
            _ => return,
        };
        self.seq = self.seq.wrapping_add(1);
        self.emit(l, p, play)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use bw_shared::callouts::Intent;

    #[test]
    fn callout_radio_cues_are_distinct_centered_and_obey_their_volume() -> Result<()> {
        let capture = |intent, cues| -> Result<Vec<_>> {
            let (s, mut mix) = Sound::offline(
                Path::new("../../assets"),
                Levels {
                    cues,
                    ..Default::default()
                },
            )?;
            s.callout(intent);
            let mut audio = vec![[0.; 2]; 16000];
            mix.fill(&mut audio);
            assert!(
                audio
                    .iter()
                    .all(|[l, r]| l.is_finite() && l == r && l.abs() < 1.)
            );
            Ok(audio)
        };
        let rally = capture(Intent::Rally, 1.)?;
        let danger = capture(Intent::Danger, 1.)?;
        let silent = capture(Intent::Danger, 0.)?;
        assert!(silent.iter().all(|x| *x == [0., 0.]));
        for effect in [&rally, &danger] {
            assert!(effect.iter().any(|x| x[0].abs() > 0.01));
            assert!(effect[15000..].iter().all(|x| x[0].abs() < 1e-5));
        }
        assert_ne!(rally, danger);
        Ok(())
    }
}
