//! Validate replicated state and replay data before prediction, animation and indexing.
use super::*;
use bw_modes::Status;
use wire::{Notice, is_clean};
fn vector(v: Vec3) -> bool {
    v.is_finite() && v.abs().max_element() < 16384.
}
pub(crate) fn status(s: &Status) -> bool {
    s.attack < 2
        && s.site < 2
        && (0.0..=3600.).contains(&s.remaining)
        && (0.0..=1.).contains(&s.progress)
        && s.actor.is_none_or(|v| v < 10)
        && s.device.is_none_or(vector)
        && s.victor.is_none_or(|v| v < 2)
}
impl Player {
    pub(crate) fn valid_for(&self, id: u8, catalog: &Catalog) -> bool {
        let k = &self.kit;
        self.id == id
            && id < 10
            && self.side == id / 5
            && is_clean(&self.name, 18)
            && self.hp <= 100
            && self.armor <= 100
            && self.credits <= 16000
            && vector(self.body.feet)
            && vector(self.body.velocity)
            && self.look.valid()
            && k.slot < 4
            && k.slots[k.slot as usize].is_some()
            && k.slots.iter().enumerate().all(|(i, g)| {
                g.is_none_or(|g| {
                    g.kind.slot() == i
                        && g.ammo <= catalog[g.kind].clip
                        && g.reserve <= catalog[g.kind].reserve
                })
            })
            && [
                self.dead_time,
                self.footstep,
                self.hurt,
                k.since_fire,
                k.draw,
                k.reload,
                k.cooldown,
            ]
            .into_iter()
            .all(|n| n.is_finite() && n >= 0.)
            && k.recoil.is_finite()
            && k.recoil.length() <= 1.
            && k.draw <= 1.
            && k.reload <= 10.
            && k.cooldown <= 4.
    }
}
impl Objects {
    pub(crate) fn valid(&self) -> bool {
        self.smoke.len() <= 8
            && self.flying.len() <= 30
            && self
                .smoke
                .iter()
                .all(|c| vector(c.pos) && (0.0..=13.).contains(&c.age))
            && self.flying.iter().all(|g| {
                g.owner < 10
                    && g.kind.grenade()
                    && vector(g.pos)
                    && vector(g.vel)
                    && (0.0..=1.65).contains(&g.age)
            })
    }
}
impl Event {
    pub fn valid(&self) -> bool {
        match *self {
            Self::Hit { source, victim, .. } | Self::Kill { source, victim, .. } => {
                source < 10 && victim < 10
            }
            Self::Shot {
                source, pos, dir, ..
            } => source < 10 && vector(pos) && vector(dir),
            Self::Step { source, pos, .. } | Self::Reload { source, pos } => {
                source < 10 && vector(pos)
            }
            Self::Impact {
                source,
                point,
                normal,
                ..
            } => source < 10 && vector(point) && vector(normal),
            Self::Plant { pos }
            | Self::Defuse { pos }
            | Self::Break { pos }
            | Self::Burst { pos, .. } => vector(pos),
        }
    }
}
impl Notice {
    pub fn valid(&self) -> bool {
        match self {
            Self::Event(event) => event.valid(),
            Self::Line { from, text } => from.is_none_or(|p| p < 10) && is_clean(text, 96),
            Self::Roster(names) => names.iter().all(|s| is_clean(s, 18)),
            Self::Purchase { .. } => true,
        }
    }
}
