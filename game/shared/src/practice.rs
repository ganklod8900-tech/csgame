//! A local, fixed-step training course. Only the carriage that has completed
//! its Blender deployment clip enters the normal hitscan query.
use super::{Command, Event, Level, Range};
use anyhow::{Result, ensure};
use bw_weapons::{Kind, Target, Zone};
use glam::Vec3;
use serde::{Deserialize, Serialize};
use std::path::Path;
use tide_physics::{Map, World};

pub const LANES: usize = 5;
pub const ROUNDS: usize = LANES * 3;
pub const HZ: u32 = 128;
pub const GUNS: [Kind; 4] = [Kind::Rifle, Kind::Pistol, Kind::Smg, Kind::Marksman];
const COUNTDOWN: u32 = HZ * 3;
const TRAVEL: f32 = 0.96;
const LIFT: u32 = 26;
const DROP: u32 = 49;
const DT: f32 = 1. / HZ as f32;

#[derive(Debug, Copy, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum Course {
    #[default]
    Snap,
    Sweep,
    Signal,
}
impl Course {
    pub const ALL: [Self; 3] = [Self::Snap, Self::Sweep, Self::Signal];
    pub fn parse(text: &str) -> Result<Self> {
        match text {
            "snap" => Ok(Self::Snap),
            "sweep" => Ok(Self::Sweep),
            "signal" => Ok(Self::Signal),
            _ => anyhow::bail!("--drill expects snap, sweep or signal"),
        }
    }
}

pub fn load_world(root: &Path) -> Result<World> {
    let map = Map::load(root.join("maps/slipway.json"))?;
    ensure!(
        map.spawns.len() == 1
            && map.spawns[0].side == 0
            && map.targets.len() == LANES
            && map.sites.is_empty()
            && map.props.is_empty(),
        "Slipway requires one firing position and five carriages"
    );
    let w = World::new(map);
    let origin = w.map.spawns[0].center;
    ensure!(
        !w.blocked(origin, bw_movement::RADIUS, 1.78) && w.ray(origin, Vec3::NEG_Y, 0.23).is_some(),
        "Firing position blocked or unsupported"
    );
    for &p in &w.map.targets {
        for dx in [-TRAVEL, 0., TRAVEL] {
            let base = p + dx * Vec3::X;
            ensure!(
                !w.blocked(base, 0.34, 1.78)
                    && w.clear(origin + Vec3::Y * 1.60, base + Vec3::Y * 1.58)
                    && w.clear(origin + Vec3::Y * 1.60, base + Vec3::Y * 1.07),
                "Blocked target track at {base:?}"
            );
        }
    }
    Ok(w)
}

#[derive(Default, Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct Score {
    pub points: u32,
    pub hits: u32,
    pub shots: u32,
    pub heads: u32,
    pub cleared: u32,
    pub held: u32,
    pub errors: u32,
    pub expired: u32,
    pub streak: u32,
    pub longest: u32,
    pub ticks_to_clear: u32,
}
impl Score {
    pub fn resolved(self) -> u32 {
        self.cleared + self.held + self.errors + self.expired
    }
    pub fn accuracy(self) -> Option<u32> {
        (self.hits * 100).checked_div(self.shots)
    }
    pub fn mean_ms(self) -> Option<u32> {
        (self.ticks_to_clear * 1000).checked_div(self.cleared * HZ)
    }
}
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum Stage {
    Wait,
    Lift,
    Open,
    Drop,
    Done,
}

#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum Verdict {
    Hit,
    Head,
    Held,
    Mistake,
    Timeout,
}

#[derive(Clone, Copy, Debug, Default)]
struct Cue {
    rail: usize,
    shield: bool,
    dir: f32,
}
fn schedule(mut seed: u32, course: Course) -> [Cue; ROUNDS] {
    // Three shuffled laps. Each rail is presented once per lap. In Signal
    // exactly one presentation of each rail is protected.
    let mut pick = |size: usize| {
        seed = seed.wrapping_mul(1664525).wrapping_add(1013904223);
        ((seed as u64 * size as u64) >> 32) as usize
    };
    let mut deck = [Cue::default(); ROUNDS];
    let mut shield = [0, 1, 1, 2, 2];
    for i in (1..LANES).rev() {
        shield.swap(i, pick(i + 1));
    }
    if shield[2] == 0 {
        shield.swap(2, 0);
    }
    let mut previous = LANES;
    for (lap, group) in deck.as_chunks_mut::<LANES>().0.iter_mut().enumerate() {
        let mut rails = [0, 1, 2, 3, 4];
        for i in (1..LANES).rev() {
            rails.swap(i, pick(i + 1));
        }
        if lap == 0 {
            let center = rails.iter().position(|&i| i == 2).unwrap();
            rails.swap(0, center);
        } else if rails[0] == previous {
            rails.swap(0, 1 + pick(LANES - 1));
        }
        for (slot, rail) in group.iter_mut().zip(rails) {
            *slot = Cue {
                rail,
                shield: course == Course::Signal && lap == shield[rail],
                dir: if pick(2) == 0 { 1. } else { -1. },
            };
            previous = rail;
        }
    }
    deck
}

#[derive(Debug, Copy, Clone)]
pub struct Pose {
    pub feet: Vec3,
    pub stand: f32,
    pub shield: bool,
}
pub struct Trial {
    pub course: Course,
    pub weapon: Kind,
    pub stage: Stage,
    pub score: Score,
    pub last: Option<Verdict>,
    pub age: u32,
    deck: [Cue; ROUNDS],
    index: usize,
    open_time: u32,
    shots_at_start: u32,
    hits_at_start: u32,
}

impl Trial {
    pub fn new(
        l: &Level,
        range: &mut Range,
        course: Course,
        weapon: Kind,
        seed: u32,
    ) -> Result<Self> {
        ensure!(GUNS.contains(&weapon), "Unsupported drill weapon");
        ensure!(
            l.world.map.targets.len() == LANES && !l.world.map.spawns.is_empty(),
            "Load Slipway before starting a trial"
        );
        *range = Range::new(l);
        range.equip(l, weapon);
        Ok(Self {
            course,
            weapon,
            stage: Stage::Wait,
            score: Score::default(),
            last: None,
            age: 0,
            deck: schedule(seed, course),
            index: 0,
            open_time: 0,
            shots_at_start: 0,
            hits_at_start: 0,
        })
    }
    pub fn ordinal(&self) -> usize {
        self.index + 1
    }
    pub fn rail(&self) -> usize {
        self.deck[self.index].rail
    }
    pub fn protected(&self) -> bool {
        self.deck[self.index].shield
    }
    pub fn remaining(&self) -> f32 {
        let total = match self.stage {
            Stage::Wait => COUNTDOWN,
            Stage::Lift => LIFT,
            Stage::Open => self.window(),
            Stage::Drop => DROP,
            Stage::Done => 0,
        };
        total.saturating_sub(self.age) as f32 * DT
    }
    fn window(&self) -> u32 {
        if self.deck[self.index].shield {
            HZ + HZ / 4
        } else if self.course == Course::Sweep {
            HZ * 3
        } else {
            HZ * 2
        }
    }
    pub fn pose(&self, level: &Level, rail: usize) -> Pose {
        let cue = self.deck[self.index];
        let mut feet = level.world.map.targets[rail];
        if rail != cue.rail || matches!(self.stage, Stage::Wait | Stage::Done) {
            return Pose {
                feet,
                stand: 0.,
                shield: false,
            };
        }
        let stand = match self.stage {
            Stage::Lift => self.age.min(LIFT),
            Stage::Open => LIFT,
            Stage::Drop => LIFT.saturating_sub(self.age),
            _ => 0,
        };
        if self.course != Course::Snap {
            let rate = if self.course == Course::Sweep {
                3.78
            } else {
                2.12
            };
            let returning = if self.stage == Stage::Drop {
                let t = self.age.min(DROP) as f32 / DROP as f32;
                1. - t * t * (3. - 2. * t)
            } else {
                1.
            };
            feet.x += cue.dir * TRAVEL * (self.open_time as f32 * DT * rate).sin() * returning;
        }
        Pose {
            feet,
            stand: stand as f32 / LIFT as f32 * 0.2,
            shield: cue.shield,
        }
    }

    fn switch(&mut self, stage: Stage) {
        self.stage = stage;
        self.age = 0;
    }
    fn resolve(&mut self, verdict: Verdict) {
        self.last = Some(verdict);
        let time = self.window();
        let score = &mut self.score;
        let gain = match verdict {
            Verdict::Hit | Verdict::Head => {
                score.cleared += 1;
                score.ticks_to_clear += self.open_time;
                let missed = (score.shots - self.shots_at_start)
                    .saturating_sub(score.hits - self.hits_at_start);
                let speed = 60 * time.saturating_sub(self.open_time) / time;
                let precision = 20u32.saturating_sub(missed * 5);
                100 + speed + precision + 20 * u32::from(verdict == Verdict::Head)
            }
            Verdict::Held => {
                score.held += 1;
                100
            }
            Verdict::Mistake => {
                score.errors += 1;
                score.points = score.points.saturating_sub(100);
                0
            }
            Verdict::Timeout => {
                score.expired += 1;
                0
            }
        };
        if gain == 0 {
            score.streak = 0;
        } else {
            score.points += gain;
            score.streak += 1;
            score.longest = score.longest.max(score.streak);
        }
        self.switch(Stage::Drop);
    }
    /// Advances exactly one simulation tick. Pass raw input from a local
    /// player. Pausing the course means not calling this method.
    pub fn step(&mut self, l: &Level, r: &mut Range, mut cmd: Command) {
        if self.stage == Stage::Done {
            return;
        }
        let lane = self.rail();
        let ready = self.stage == Stage::Open;
        let protected = self.deck[self.index].shield;
        cmd.motion = Default::default();
        cmd.trigger.select = 0;
        cmd.trigger.fire &= ready;
        r.active.clear();
        if ready && !protected {
            r.active.push(Target {
                id: lane as u8,
                feet: self.pose(l, lane).feet,
                crouch: false,
            });
        }
        let event_start = r.events.len();
        let shots = r.shots;
        r.simulate(l, cmd, DT);
        self.score.shots = r.shots;
        self.score.hits = r.hits;
        self.age += 1;
        match self.stage {
            Stage::Wait if self.age >= COUNTDOWN => self.switch(Stage::Lift),
            Stage::Lift if self.age >= LIFT => {
                r.targets[lane] = (if self.course == Course::Sweep { 100 } else { 1 }, 0.);
                self.shots_at_start = r.shots;
                self.hits_at_start = r.hits;
                self.switch(Stage::Open);
            }
            Stage::Open => {
                self.open_time = self.age;
                let mut kill = None;
                for event in &r.events[event_start..] {
                    if let Event::Hit {
                        zone, kill: down, ..
                    } = event
                    {
                        if *zone == Zone::Head {
                            self.score.heads += 1;
                        }
                        if *down {
                            kill = Some(*zone);
                        }
                    }
                }
                if protected && r.shots > shots {
                    self.resolve(Verdict::Mistake);
                } else if let Some(zone) = kill {
                    self.resolve(if zone == Zone::Head {
                        Verdict::Head
                    } else {
                        Verdict::Hit
                    });
                } else if self.age >= self.window() {
                    self.resolve(if protected {
                        Verdict::Held
                    } else {
                        Verdict::Timeout
                    });
                }
            }
            Stage::Drop if self.age >= DROP => {
                self.open_time = 0;
                if self.index + 1 == ROUNDS {
                    self.switch(Stage::Done);
                } else {
                    self.index += 1;
                    self.last = None;
                    self.switch(Stage::Lift);
                }
            }
            _ => {}
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::array;
    use tide_core::Look;

    fn setup() -> Level {
        let root = Path::new("../../assets");
        let mut level = Level::load(root).unwrap();
        level.world = load_world(root).unwrap();
        level
    }

    #[test]
    fn schedule_has_equal_laps_and_no_predictable_side_for_shields() {
        let mut variety = [false; LANES];
        for seed in 0..1024 {
            let deck = schedule(seed, Course::Signal);
            assert!(deck.windows(2).all(|w| w[0].rail != w[1].rail));
            assert!(deck[0].rail == 2 && !deck[0].shield);
            variety[deck[1].rail] = true;
            for lane in 0..LANES {
                assert_eq!(
                    deck.iter().filter(|c| c.rail == lane && c.shield).count(),
                    1
                );
                assert!(
                    deck.as_chunks::<LANES>()
                        .0
                        .iter()
                        .all(|lap| lap.iter().any(|c| c.rail == lane))
                );
            }
        }
        assert_eq!(variety, [true, true, false, true, true]);
    }

    #[test]
    fn moving_plates_match_live_collision_and_the_clip_timing() {
        let l = setup();
        let mut range = Range::new(&l);
        for course in Course::ALL {
            let mut trial = Trial::new(&l, &mut range, course, Kind::Rifle, 15).unwrap();
            let initial = range.player.body.feet;
            let mut traveled = 0_f32;
            for seq in 0..HZ * 80 {
                let lane = trial.rail();
                let pose = trial.pose(&l, lane);
                let mut cmd = Command::idle(Look::aim(
                    pose.feet + Vec3::Y * 1.587 - range.player.body.eye(),
                ));
                cmd.seq = seq;
                cmd.motion.axis.y = 1.;
                cmd.trigger.select = 4;
                cmd.trigger.fire = !pose.shield && (trial.stage != Stage::Open || trial.age == 37);
                if trial.stage == Stage::Open {
                    assert_eq!(pose.stand, 0.2);
                    traveled = traveled.max((pose.feet.x - l.world.map.targets[lane].x).abs());
                }
                trial.step(&l, &mut range, cmd);
                assert_eq!(range.player.kit.kind(), Kind::Rifle);
                assert!(range.player.body.feet.distance(initial) < 0.03);
                if !range.active.is_empty() {
                    assert!(!pose.shield);
                    assert_eq!(range.active[0].feet, pose.feet);
                    assert_eq!(pose.stand, 0.2);
                }
                range.events.clear();
                if trial.stage == Stage::Done {
                    break;
                }
            }
            let score = trial.score;
            println!("{course:?} final {score:?}, rail offset {traveled:.3} m");
            assert_eq!(trial.stage, Stage::Done);
            assert_eq!(score.resolved(), ROUNDS as u32);
            assert_eq!(
                score.cleared,
                if course == Course::Signal { 10 } else { 15 }
            );
            assert_eq!(score.hits, score.cleared);
            assert_eq!(score.accuracy(), Some(100));
            assert_eq!(score.heads, score.hits);
            assert_eq!(score.longest, ROUNDS as u32);
            assert_eq!(score.mean_ms(), Some(296));
            assert_eq!(traveled > 0.6, course != Course::Snap);
            let after = range.shots;
            for _ in 0..10 {
                trial.step(&l, &mut range, Command::default());
            }
            assert_eq!(range.shots, after);
            assert_eq!(score, trial.score);
        }
    }

    #[test]
    fn protected_shots_misses_and_idle_expiry_are_distinct() {
        let l = setup();
        let mut r = Range::new(&l);
        let mut trial = Trial::new(&l, &mut r, Course::Signal, Kind::Pistol, 0).unwrap();
        let mut outcomes = [0; LANES];
        for _ in 0..HZ * 60 {
            let mut cmd = Command::idle(Look {
                pitch: 0.4,
                yaw: 0.,
            });
            let rail = trial.rail();
            let pose = trial.pose(&l, rail);
            cmd.trigger.fire =
                trial.stage == Stage::Open && trial.age == 3 && (!pose.shield || rail % 2 == 1);
            trial.step(&l, &mut r, cmd);
            if trial.stage == Stage::Drop && trial.age == 0 {
                outcomes[rail] += 1;
            }
            r.events.clear();
        }
        let score = trial.score;
        assert_eq!(outcomes, array::from_fn(|_| 3));
        assert_eq!(
            (score.cleared, score.expired, score.held, score.errors),
            (0, 10, 3, 2)
        );
        assert_eq!(score.mean_ms(), None);
        assert_eq!(score.accuracy(), Some(0));
        assert_eq!(score.shots, 12);
        assert!(Trial::new(&l, &mut r, Course::Snap, Kind::Smoke, 0).is_err());
    }
}
