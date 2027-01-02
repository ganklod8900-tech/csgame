//! Pure match rules. "Side" is a permanent squad index. Attack duty changes at halftime.
use anyhow::{Result, ensure};
use glam::Vec3;
use serde::{Deserialize, Serialize};
use std::str::FromStr;
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum Mode {
    #[default]
    Relay,
    Deathmatch,
    TeamDeathmatch,
    Training,
}
impl FromStr for Mode {
    type Err = anyhow::Error;
    fn from_str(s: &str) -> Result<Self> {
        match s.to_lowercase().as_str() {
            "relay" => Ok(Self::Relay),
            "dm" | "deathmatch" => Ok(Self::Deathmatch),
            "tdm" => Ok(Self::TeamDeathmatch),
            "range" | "training" => Ok(Self::Training),
            _ => anyhow::bail!("Expected relay, dm, tdm or training"),
        }
    }
}
#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct Rules {
    pub mode: Mode,
    pub hz: u16,
    pub buy: f32,
    pub live: f32,
    pub fuse: f32,
    pub plant: f32,
    pub disarm: f32,
    pub intermission: f32,
    pub half: u8,
    pub limit: u16,
    pub respawn: f32,
    pub speed: f32,
    pub friendly_fire: bool,
}
impl Default for Rules {
    fn default() -> Self {
        Self {
            mode: Mode::Relay,
            hz: 64,
            buy: 14.,
            live: 100.,
            fuse: 36.,
            plant: 3.,
            disarm: 8.,
            intermission: 5.,
            half: 6,
            limit: 40,
            respawn: 2.5,
            speed: 1.,
            friendly_fire: false,
        }
    }
}
impl Rules {
    pub fn validate(self) -> Result<Self> {
        ensure!(matches!(self.hz, 64 | 128), "Tickrate must be 64 or 128");
        ensure!(
            (1..=99).contains(&self.half) && self.limit > 0,
            "Invalid score cap"
        );
        ensure!((0.45..=1.45).contains(&self.speed), "Invalid speed");
        ensure!(
            [
                self.buy,
                self.live,
                self.fuse,
                self.plant,
                self.disarm,
                self.intermission,
                self.respawn
            ]
            .into_iter()
            .all(|v| (0.1..=3600.).contains(&v)),
            "Invalid time"
        );
        Ok(self)
    }
    pub fn disarm_time(self, tool: bool) -> f32 {
        if tool { self.disarm * 0.5 } else { self.disarm }
    }
    pub fn dt(self) -> f32 {
        1. / self.hz as f32
    }
}
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum Phase {
    #[default]
    Buy,
    Live,
    Armed,
    End,
    Final,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Reason {
    Elimination,
    Timeout,
    Disarmed,
    Detonated,
    Score,
    Draw,
}
#[derive(Clone, Copy, Debug, Default, Serialize, Deserialize)]
pub struct Status {
    pub phase: Phase,
    pub remaining: f32,
    pub round: u16,
    pub score: [u16; 2],
    pub attack: u8,
    pub device: Option<Vec3>,
    pub site: u8,
    pub actor: Option<u8>,
    pub progress: f32,
    pub victor: Option<u8>,
    pub reason: Option<Reason>,
    pub losses: [u8; 2],
}
#[derive(Clone, Copy, Debug)]
pub struct Interaction {
    pub id: u8,
    pub position: Vec3,
    pub site: u8,
    pub tool: bool,
}
#[derive(Debug, Copy, Clone, PartialEq)]
pub enum Change {
    Live,
    Planted(u8),
    Won(u8, Reason),
    Reset { swapped: bool },
    Finished,
}
impl Status {
    pub fn start(r: Rules) -> Self {
        let (phase, remaining) = match r.mode {
            Mode::Training => (Phase::Live, r.live),
            Mode::Relay => (Phase::Buy, r.buy),
            Mode::Deathmatch | Mode::TeamDeathmatch => (Phase::Buy, r.buy.min(3.)),
        };
        Self {
            phase,
            remaining,
            round: 1,
            ..Default::default()
        }
    }
    pub fn fighting(&self) -> bool {
        matches!(self.phase, Phase::Live | Phase::Armed)
    }
    pub fn plant_side(&self) -> u8 {
        if self.phase == Phase::Armed {
            1 - self.attack
        } else {
            self.attack
        }
    }
    fn win(&mut self, side: u8, reason: Reason, r: Rules) -> Change {
        self.phase = Phase::End;
        self.victor = Some(side);
        self.reason = Some(reason);
        self.remaining = r.intermission;
        self.score[side as usize] += 1;
        self.losses[side as usize] = 0;
        let loss = &mut self.losses[1 - side as usize];
        *loss = loss.saturating_add(1).min(5);
        self.actor = None;
        self.progress = 0.;
        Change::Won(side, reason)
    }
    fn channel(
        &mut self,
        candidate: Option<Interaction>,
        time: f32,
        dt: f32,
    ) -> Option<Interaction> {
        let Some(i) = candidate else {
            self.actor = None;
            self.progress = 0.;
            return None;
        };
        if self.actor != Some(i.id) {
            self.progress = 0.;
            self.actor = Some(i.id)
        }
        self.progress += dt / time;
        if self.progress < 1. - 0.00001 {
            return None;
        }
        self.actor = None;
        self.progress = 0.;
        Some(i)
    }
    pub fn advance(
        &mut self,
        r: Rules,
        alive: [u8; 2],
        candidate: Option<Interaction>,
    ) -> Option<Change> {
        let dt = r.dt();
        if self.phase == Phase::Final || r.mode == Mode::Training {
            return None;
        }
        self.remaining = (self.remaining - dt).max(0.);
        if r.mode != Mode::Relay {
            if self.phase == Phase::Buy {
                if self.remaining > 0. {
                    return None;
                }
                self.phase = Phase::Live;
                self.remaining = r.live;
                return Some(Change::Live);
            }
            if self.remaining <= 0. || self.score.iter().any(|n| *n >= r.limit) {
                self.phase = Phase::Final;
                let tied = self.score[0] == self.score[1];
                self.reason = Some(if tied { Reason::Draw } else { Reason::Score });
                // Only team modes have a winning squad. Free-for-all identifies
                // its winning player through the final scoreboard.
                self.victor = (!tied && r.mode == Mode::TeamDeathmatch)
                    .then_some((self.score[1] > self.score[0]) as u8);
                return Some(Change::Finished);
            }
            return None;
        }
        let atk = self.attack;
        let defend = 1 - atk;
        match self.phase {
            Phase::Buy if self.remaining <= 0. => {
                self.phase = Phase::Live;
                self.remaining = r.live;
                return Some(Change::Live);
            }
            Phase::Live => {
                if alive[atk as usize] == 0 {
                    return Some(self.win(defend, Reason::Elimination, r));
                }
                if alive[defend as usize] == 0 {
                    return Some(self.win(atk, Reason::Elimination, r));
                }
                if self.remaining <= 0. {
                    return Some(self.win(defend, Reason::Timeout, r));
                }
                if let Some(i) = self.channel(candidate, r.plant, dt) {
                    self.device = Some(i.position);
                    self.site = i.site;
                    self.remaining = r.fuse;
                    self.phase = Phase::Armed;
                    return Some(Change::Planted(i.id));
                }
            }
            Phase::Armed => {
                if self.remaining <= 0. {
                    return Some(self.win(atk, Reason::Detonated, r));
                }
                if alive[defend as usize] == 0 {
                    return Some(self.win(atk, Reason::Elimination, r));
                }
                let seconds = r.disarm_time(candidate.is_some_and(|c| c.tool));
                if self.channel(candidate, seconds, dt).is_some() {
                    return Some(self.win(defend, Reason::Disarmed, r));
                }
            }
            Phase::End if self.remaining <= 0. => {
                if self.score.iter().any(|&v| v > r.half as u16) || self.round >= 2 * r.half as u16
                {
                    self.phase = Phase::Final;
                    self.victor = (self.score[0] != self.score[1])
                        .then_some((self.score[1] > self.score[0]) as u8);
                    if self.victor.is_none() {
                        self.reason = Some(Reason::Draw)
                    }
                    return Some(Change::Finished);
                }
                let swapped = self.round == r.half as u16;
                *self = Self {
                    attack: self.attack ^ swapped as u8,
                    round: self.round + 1,
                    score: self.score,
                    losses: if swapped { [0; 2] } else { self.losses },
                    ..Self::start(r)
                };
                return Some(Change::Reset { swapped });
            }
            _ => (),
        }
        None
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    fn player() -> Interaction {
        Interaction {
            id: 2,
            position: Vec3::ZERO,
            site: 1,
            tool: true,
        }
    }
    #[test]
    fn armed_stays_live_without_attackers() {
        let r = Rules {
            buy: 0.125,
            plant: 0.25,
            disarm: 0.5,
            ..Default::default()
        };
        let mut s = Status::start(r);
        for _ in 0..8 {
            s.advance(r, [5, 5], None);
        }
        assert_eq!(s.phase, Phase::Live);
        for _ in 0..16 {
            s.advance(r, [1, 1], Some(player()));
        }
        assert_eq!(s.phase, Phase::Armed);
        for _ in 0..16 {
            s.advance(r, [0, 1], Some(player()));
        }
        assert_eq!((s.reason, s.victor), (Some(Reason::Disarmed), Some(1)));
    }
    #[test]
    fn interrupted_channel_and_fuse() {
        let r = Rules {
            plant: 0.25,
            fuse: 0.25,
            ..Default::default()
        };
        let mut s = Status {
            phase: Phase::Live,
            ..Status::start(r)
        };
        for _ in 0..15 {
            s.advance(r, [5, 5], Some(player()));
        }
        s.advance(r, [5, 5], None);
        assert_eq!(s.progress, 0.);
        for _ in 0..16 {
            s.advance(r, [5, 5], Some(player()));
        }
        for _ in 0..16 {
            s.advance(r, [0, 1], None);
        }
        assert_eq!((s.reason, s.score), (Some(Reason::Detonated), [1, 0]));
    }
    #[test]
    fn halftime_and_draw() {
        let r = Rules {
            half: 1,
            buy: 0.125,
            intermission: 0.125,
            ..Default::default()
        };
        let mut s = Status::start(r);
        for _ in 0..17 {
            s.advance(r, [5, 0], None);
        }
        assert_eq!((s.attack, s.round), (1, 2));
        for _ in 0..17 {
            s.advance(r, [0, 5], None);
        }
        assert_eq!(s.phase, Phase::Final);
        assert_eq!(s.reason, Some(Reason::Draw))
    }
}
