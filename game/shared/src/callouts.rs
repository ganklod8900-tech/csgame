//! Short-lived squad directives. Only the host chooses a point. A callout is
//! attached to the static world, never to an actor, inventory or hidden contact.
use crate::{
    Level,
    arena::{Arena, Frame, PLAYERS},
};
use bw_modes::{Mode, Rules, Status};
use glam::Vec3;
use serde::{Deserialize, Serialize};

pub const LIFETIME_SECS: u32 = 5;
pub const COOLDOWN_SECS: u32 = 2;
const MAX_DISTANCE: f32 = 96.;

#[derive(Clone, Copy, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub enum Intent {
    Rally,
    Danger,
}

/// Slot, tick and round are preconditions, not authority. In particular a
/// delayed action cannot operate the next body after a side change.
#[derive(Clone, Copy, Debug, Serialize, Deserialize)]
pub struct Request {
    pub slot: u8,
    pub tick: u32,
    pub round: u16,
    pub intent: Intent,
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Mark {
    pub source: u8,
    pub point: Vec3,
    pub tick: u32,
    pub round: u16,
    pub intent: Intent,
}

/// Five fixed slots put a hard bound on the wire size and avoid a heap
/// allocation for each observer. These are intentionally outside replay Frame.
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct SquadMarks(pub [Option<Mark>; PLAYERS / 2]);

fn allowed(mode: Mode, status: Status) -> bool {
    matches!(mode, Mode::Relay | Mode::TeamDeathmatch) && status.fighting()
}

impl Mark {
    pub fn age(self, tick: u32, hz: u16) -> f32 {
        tick.wrapping_sub(self.tick) as f32 / f32::from(hz)
    }

    pub fn active(self, rules: Rules, status: Status, tick: u32) -> bool {
        allowed(rules.mode, status)
            && self.round == status.round
            && tick.wrapping_sub(self.tick) < LIFETIME_SECS * u32::from(rules.hz)
    }
}

impl SquadMarks {
    pub fn iter(&self) -> impl Iterator<Item = &Mark> {
        self.0.iter().flatten()
    }

    pub fn valid(&self, rules: Rules, status: Status, tick: u32, observer: usize) -> bool {
        observer < PLAYERS
            && self.0.iter().enumerate().all(|(i, mark)| {
                mark.is_none_or(|m| {
                    let sender = m.source as usize;
                    sender / 5 == observer / 5
                        && sender % 5 == i
                        && m.point.is_finite()
                        && m.point.abs().max_element() < 16384.
                        && m.active(rules, status, tick)
                })
            })
    }
}

impl Frame {
    /// Cast only against static colliders. Aiming at a player gives precisely
    /// the same result as aiming at the same piece of scenery without them.
    pub fn callout_point(&self, level: &Level, id: usize) -> Option<Vec3> {
        let p = self.players.get(id)?;
        let eye = p.body.eye();
        let hit = level.world.ray(eye, p.look.forward(), MAX_DISTANCE)?;
        if hit.distance < 0.12 || self.objects.smoke.iter().any(|c| c.blocks(eye, hit.point)) {
            return None;
        }
        Some(hit.point)
    }
}

impl Arena {
    pub fn mark(&mut self, l: &Level, id: usize, request: Request) -> Option<Mark> {
        let frame = &self.frame;
        let p = frame.players.get(id)?;
        let hz = u32::from(self.rules.hz);
        if id != request.slot as usize
            || !self.enabled[id]
            || p.bot
            || !p.alive()
            || request.round != frame.status.round
            || !allowed(self.rules.mode, frame.status)
            || frame.tick.wrapping_sub(request.tick) > hz
            || self.marks[id].is_some_and(|m| {
                m.round == request.round && frame.tick.wrapping_sub(m.tick) < COOLDOWN_SECS * hz
            })
        {
            return None;
        }
        let mark = Mark {
            source: id as u8,
            point: frame.callout_point(l, id)?,
            tick: frame.tick,
            round: frame.status.round,
            intent: request.intent,
        };
        self.marks[id] = Some(mark);
        Some(mark)
    }

    pub fn squad_marks(&self, observer: usize) -> SquadMarks {
        if observer >= PLAYERS
            || !self.enabled[observer]
            || !allowed(self.rules.mode, self.frame.status)
        {
            return SquadMarks::default();
        }
        let start = observer / 5 * 5;
        SquadMarks(std::array::from_fn(|index| {
            let id = start + index;
            self.marks[id].filter(|m| {
                self.enabled[id]
                    && !self.frame.players[id].bot
                    && m.active(self.rules, self.frame.status, self.frame.tick)
            })
        }))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Cloud, Venue};
    use bw_modes::Phase;
    use std::path::Path;

    fn setup(venue: Venue, hz: u16) -> (Level, Arena, Request) {
        let level = Level::load_at(Path::new("../../assets"), venue).unwrap();
        let mut a = Arena::new(
            &level,
            Rules {
                hz,
                ..Default::default()
            },
        );
        a.frame.status.phase = Phase::Live;
        a.frame.tick = 1024;
        a.frame.players[1].bot = false;
        a.frame.players[1].look.pitch = -1.2;
        let req = Request {
            slot: 1,
            tick: a.frame.tick,
            round: a.frame.status.round,
            intent: Intent::Rally,
        };
        (level, a, req)
    }

    #[test]
    fn private_static_points_replace_expire_and_never_follow_a_player() {
        for (venue, hz) in [(Venue::Caldera, 64), (Venue::Fjell, 128)] {
            let (level, mut a, mut req) = setup(venue, hz);
            let point = a.frame.callout_point(&level, 1).unwrap();
            a.frame.players[8].body.feet = point;
            let first = a.mark(&level, 1, req).unwrap();
            assert_eq!(point, first.point);
            a.frame.players[8].body.feet += Vec3::X * 3.;
            for id in 0..10 {
                let marks = a.squad_marks(id);
                assert!(marks.valid(a.rules, a.frame.status, a.frame.tick, id));
                assert_eq!(marks.iter().next().copied(), (id < 5).then_some(first));
            }
            let old = a.squad_marks(2);
            assert!(!old.valid(a.rules, a.frame.status, a.frame.tick, 9));
            a.frame.tick += u32::from(hz) * COOLDOWN_SECS - 1;
            req.tick = a.frame.tick;
            req.intent = Intent::Danger;
            assert!(a.mark(&level, 1, req).is_none());
            a.frame.tick += 1;
            let second = a.mark(&level, 1, req).unwrap();
            assert_eq!(second.intent, Intent::Danger);
            assert_eq!(a.squad_marks(2).iter().count(), 1);
            a.frame.tick += LIFETIME_SECS * u32::from(hz) - 1;
            assert_eq!(a.squad_marks(2).0[1], Some(second));
            a.frame.tick += 1;
            assert_eq!(a.squad_marks(2), SquadMarks::default());
        }
    }

    #[test]
    fn reject_wrong_slots_times_modes_and_obscured_rays() {
        let (level, mut a, req) = setup(Venue::Fjell, 128);
        for wrong in [
            Request { slot: 8, ..req },
            Request { tick: 895, ..req },
            Request { tick: 1025, ..req },
            Request { round: 2, ..req },
        ] {
            assert!(a.mark(&level, 1, wrong).is_none());
        }
        for mode in [Mode::Training, Mode::Deathmatch] {
            a.rules.mode = mode;
            assert!(a.mark(&level, 1, req).is_none());
        }
        a.rules.mode = Mode::TeamDeathmatch;
        for phase in [Phase::Buy, Phase::End, Phase::Final] {
            a.frame.status.phase = phase;
            assert!(a.mark(&level, 1, req).is_none());
        }
        a.frame.status.phase = Phase::Live;
        a.frame.players[1].hp = 0;
        assert!(a.mark(&level, 1, req).is_none());
        a.frame.players[1].hp = 100;
        let eye = a.frame.players[1].body.eye();
        a.frame.objects.smoke.push(Cloud { pos: eye, age: 2. });
        assert!(a.mark(&level, 1, req).is_none());
        a.frame.objects.smoke.clear();
        a.mark(&level, 1, req).unwrap();
        let mut batch = a.squad_marks(3);
        batch.0.swap(1, 2);
        assert!(!batch.valid(a.rules, a.frame.status, a.frame.tick, 3));
        batch.0.swap(1, 2);
        batch.0[1].as_mut().unwrap().point.x = f32::NAN;
        assert!(!batch.valid(a.rules, a.frame.status, a.frame.tick, 3));
        a.frame.status.round += 1;
        assert_eq!(a.squad_marks(3), SquadMarks::default());
    }
}
