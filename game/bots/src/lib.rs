//! Tactical agents. Perception is sampled through the same visibility test as
//! replication. A squad may share only the last observed point, never a live
//! opponent reference. Every action goes through a regular input command.
mod callouts;
mod guard;
mod screen;
use bw_modes::{Mode, Phase};
use bw_shared::{
    Command, Level,
    arena::{Arena, Frame, Purchase},
};
use bw_weapons::Kind;
use glam::{Quat, Vec2, Vec3};
use serde::{Deserialize, Serialize};
use std::f32::consts::PI;
use tide_core::Look;
use tide_nav::{NavMesh, Search};

#[derive(Default, Clone, Copy, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub enum Difficulty {
    Recruit,
    #[default]
    Operator,
    Veteran,
}
impl Difficulty {
    fn skill(self) -> (f32, f32, f32) {
        match self {
            Self::Recruit => (0.54, 0.072, 3.6),
            Self::Operator => (0.27, 0.032, 5.9),
            Self::Veteran => (0.16, 0.012, 8.5),
        }
    }
}
#[derive(Clone, Copy, Default)]
struct Sighting {
    pos: Vec3,
    time: f32,
}
#[derive(Default)]
struct Brain {
    way: Vec<Vec3>,
    waypoint: usize,
    goal: Vec3,
    repath: f32,
    think: f32,
    acquired: f32,
    tracking: Option<usize>,
    enemy: Vec3,
    last_pos: Vec3,
    stuck: f32,
    round: u16,
    last_buy: u16,
    shoot_timer: f32,
    jump_delay: f32,
    cover: Option<Sighting>,
    smoke: screen::Plan,
    last_look: Look,
}
/// Offsets in the attacker's frame of reference. Both squads swap roles
/// between halves, while the physical deployment lines stay in place.
#[derive(Clone, Copy)]
struct Approach {
    mid: Vec3,
    back: Vec3,
    right: Vec3,
    patrol: [Vec3; 4],
}
impl Approach {
    fn new(l: &Level) -> Self {
        let map = &l.world.map;
        let center = |side| {
            let mut n = 0;
            let mut sum = Vec3::ZERO;
            for s in &map.spawns {
                if s.side == side {
                    sum += s.center;
                    n += 1;
                }
            }
            flat(sum) / n as f32
        };
        let (home, away) = (center(0), center(1));
        let mid = (home + away) * 0.5;
        let back = (home - away).normalize_or(Vec3::Z);
        let right = Vec3::Y.cross(back);
        let patrol = [
            map.sites[0].center + back * 2.,
            mid - right * 2. - back,
            map.sites[1].center + back * 8.,
            home.lerp(mid, 0.32),
        ];
        Self {
            mid,
            back,
            right,
            patrol,
        }
    }
    fn offset(&self, x: f32, z: f32) -> Vec3 {
        self.right * x + self.back * z
    }
    fn approach(&self, level: &Level, site: usize, member: usize) -> (Vec3, f32) {
        let s = level.world.map.sites[site];
        let sign = if (s.center - self.mid).dot(self.right) < 0. {
            -1.
        } else {
            1.
        };
        let offset = self.offset(sign * (member as f32 - 2.) * 0.56, 2.5);
        (s.center + offset.clamp_length_max(s.radius * 0.75), sign)
    }
}

pub struct Squad {
    agents: [Brain; 10],
    seen: [Option<Sighting>; 2],
    pub difficulty: Difficulty,
    work: Search,
    guards: guard::Detail,
    orders: callouts::Orders,
    screen_until: [f32; 2],
}
impl Squad {
    pub fn new(difficulty: Difficulty) -> Self {
        Self {
            agents: Default::default(),
            seen: [None; 2],
            difficulty,
            work: Default::default(),
            guards: Default::default(),
            orders: Default::default(),
            screen_until: [0.; 2],
        }
    }
    pub fn update(&mut self, l: &Level, nav: &NavMesh, a: &mut Arena) -> [Command; 10] {
        let mut cmds = [Command::default(); 10];
        let step = a.rules.dt();
        let clock = a.frame.tick as f32 * step;
        let (relay, ffa) = (
            a.rules.mode == Mode::Relay,
            a.rules.mode == Mode::Deathmatch,
        );
        let status = a.frame.status;
        if self.agents[0].round != status.round {
            self.seen = [None; 2];
            self.guards = Default::default();
            self.screen_until = [0.; 2];
        }
        let lanes = Approach::new(l);
        self.guards.update(&a.frame, l, nav);
        self.orders.update(a, nav);
        for (i, brain) in self.agents.iter_mut().enumerate() {
            let p = &a.frame.players[i];
            if brain.round != status.round {
                *brain = Brain {
                    round: status.round,
                    think: (i % 5) as f32 * 0.018,
                    ..Default::default()
                }
            }
            if !p.bot || !p.alive() || !a.enabled[i] {
                continue;
            }
            cmds[i] = Command::idle(p.look);
            if status.phase == Phase::Buy {
                if brain.last_buy != status.round {
                    let budget = p.credits;
                    let kind = if i % 5 == 4 && budget > 4900 {
                        Kind::Marksman
                    } else if budget >= 2650 {
                        Kind::Rifle
                    } else {
                        Kind::Smg
                    };
                    if p.kit.slots[0].is_none() {
                        a.buy(l, i, Purchase::Weapon(kind));
                    }
                    a.buy(l, i, Purchase::Plate);
                    a.buy(l, i, Purchase::Tool);
                    let kit = a.frame.players[i].kit;
                    if relay
                        && screen::support(i, self.difficulty)
                        && kit.slots[0].is_some()
                        && kit.slots[3].is_none()
                    {
                        a.buy(l, i, Purchase::Weapon(Kind::Smoke));
                    }
                    brain.last_buy = status.round;
                }
                screen::restore(&a.frame.players[i], &mut cmds[i]);
                continue;
            }
            if !status.fighting() {
                continue;
            }
            let (delay, error, rate) = self.difficulty.skill();
            let me = p.body.feet;
            let eye = p.body.eye();
            let team = p.side as usize;
            let attack = status.attack == p.side;
            let member = i % 5;
            let site = if status.phase == Phase::Armed {
                status.site as usize
            } else if attack {
                (status.round as usize + 1 + (member == 4) as usize) % 2
            } else {
                member % 2
            };
            let (objective, sign) = lanes.approach(l, site, member);
            let can = relay && a.frame.can_interact(l, i);
            if can && (status.actor.is_none() || status.actor == Some(i as u8)) {
                brain.smoke.cancel();
                cmds[i].interact = true;
                continue;
            }
            brain.think -= step;
            brain.repath -= step;
            brain.jump_delay -= step;
            brain.shoot_timer -= step;
            if brain.think <= 0. {
                brain.think = 0.087 + (i % 4) as f32 * 0.009;
                let seen = perceive(&a.frame, l, i, ffa);
                if seen != brain.tracking {
                    brain.acquired = clock;
                    brain.tracking = seen;
                }
                if let Some(enemy) = seen {
                    let enemy = &a.frame.players[enemy];
                    let aim_high = self.difficulty == Difficulty::Veteran && i % 2 == 0;
                    brain.enemy = enemy.body.eye()
                        - Vec3::Y
                            * if aim_high {
                                0.012
                            } else if enemy.body.crouched {
                                0.31
                            } else {
                                0.39
                            };
                    if !ffa {
                        self.seen[team] = Some(Sighting {
                            pos: enemy.body.feet,
                            time: clock,
                        });
                    }
                    if (p.hp < 50 || p.kit.reload > 0.) && brain.cover.is_none() {
                        let candidate = l
                            .world
                            .map
                            .cover
                            .iter()
                            .copied()
                            .filter(|&p| {
                                me.distance_squared(p) < 81.
                                    && !l.world.clear(p + Vec3::Y * 1., brain.enemy)
                            })
                            .min_by(|a, b| {
                                me.distance_squared(*a).total_cmp(&me.distance_squared(*b))
                            });
                        brain.cover = candidate.map(|pos| Sighting { pos, time: clock })
                    }
                }
            }
            if brain.cover.is_some_and(|s| clock - s.time > 1.66) {
                brain.cover = None
            }
            let mut goal = if relay {
                if let Some(device) = status.device {
                    if attack {
                        device + lanes.offset(sign * (member as f32 - 1.) * 1.5, 4.6)
                    } else {
                        device + lanes.back * 0.68
                    }
                } else if !attack {
                    let anchor = if member == 2 {
                        lanes.mid + lanes.offset(1., -4.)
                    } else {
                        objective + lanes.offset(sign * 1.1, -3.6)
                    };
                    if clock % 24. > 18. && member < 2 {
                        objective + lanes.back * 7.
                    } else {
                        anchor
                    }
                } else {
                    objective
                }
            } else {
                lanes.patrol[(member + (clock * 0.11) as usize + team * 2) % 4]
            };
            if !ffa
                && !attack
                && status.device.is_none()
                && let Some(shared) = self.seen[team].filter(|s| clock - s.time < 4.4)
            {
                goal = shared.pos
            }
            let post = self.guards.post(i);
            let order = self
                .orders
                .for_member(i)
                .filter(|_| brain.tracking.is_none() && post.is_none() && brain.cover.is_none());
            if let Some(destination) = order.and_then(|o| o.goal) {
                goal = destination;
            }
            if let Some(guard) = post {
                goal = guard.point;
            }
            if let Some(cover) = brain.cover
                && post.is_none_or(|hold| flat(hold.actor - cover.pos).length_squared() > 6.25)
            {
                goal = cover.pos
            }
            if brain.repath <= 0. || brain.goal.distance_squared(goal) > 2.25 {
                brain.way = nav.route(me, goal, &mut self.work);
                brain.waypoint = 0;
                brain.goal = goal;
                brain.repath = 1.4 + 0.09 * member as f32;
            }
            while brain.waypoint < brain.way.len()
                && flat(brain.way[brain.waypoint] - me).length() < 0.32
            {
                brain.waypoint += 1
            }
            let next = brain.way.get(brain.waypoint).copied().unwrap_or(goal);
            let mut travel = flat(next - me);
            if let Some(guard) = post
                && flat(guard.point - me).length_squared() < 0.25
            {
                travel = Vec3::ZERO;
            }
            let mut wish = travel.normalize_or_zero();
            if travel.length() < 0.38 && brain.waypoint >= brain.way.len() {
                wish = Vec3::ZERO
            }
            if me.distance_squared(brain.last_pos) < 0.000005 && wish.length_squared() > 0.1 {
                brain.stuck += step
            } else {
                brain.stuck = 0.
            }
            brain.last_pos = me;
            let mut aim = if travel.length() > 0.34 {
                Look::aim(travel)
            } else {
                Look {
                    yaw: if attack { 0. } else { PI },
                    pitch: 0.,
                }
            };
            let cmd = &mut cmds[i];
            if brain.tracking.is_some() {
                let delta = brain.enemy - eye;
                let dist = delta.length();
                let phase = clock * 4.87 + i as f32 * 1.77;
                aim = Look::aim(delta);
                aim.yaw += phase.sin() * error - p.kit.recoil.x * 0.76;
                aim.pitch += (phase * 0.71).cos() * error * 0.72 - p.kit.recoil.y * 0.8;
                let priority =
                    relay && !attack && status.phase == Phase::Armed && status.remaining < 11.;
                if brain.cover.is_none() && !priority {
                    wish = if dist > 31. || clock - brain.acquired > 3.7 {
                        wish
                    } else {
                        Vec3::ZERO
                    };
                    cmd.motion.duck = dist > 12. && i % 2 == 0;
                }
                let gun = p.kit.gun();
                let spec = &l.catalog[gun.kind];
                cmd.trigger.zoom = gun.kind == Kind::Marksman && dist > 12.;
                let aligned = p.look.forward().dot(aim.forward()) > 0.994;
                if clock - brain.acquired >= delay && aligned && brain.shoot_timer <= 0. {
                    cmd.trigger.fire = true;
                    if !spec.full_auto || p.kit.burst >= 4 {
                        brain.shoot_timer = spec.period + delay * 0.55;
                    }
                }
                if gun.ammo == 0
                    && p.kit.slot == 0
                    && p.kit.slots[1].is_some_and(|g| g.ammo > 0)
                    && dist < 10.
                {
                    cmd.trigger.select = 2;
                }
            } else {
                if p.kit.slot == 1 && p.kit.slots[0].is_some_and(|g| g.ammo > 0) {
                    cmd.trigger.select = 1
                }
                let gun = p.kit.gun();
                cmd.trigger.reload = gun.ammo < l.catalog[gun.kind].clip / 2;
                if wish == Vec3::ZERO {
                    if let Some(hold) = post {
                        aim = Look::aim(hold.watch);
                        aim.yaw += 0.46 * (1.16 * clock + i as f32).sin();
                    } else {
                        aim.yaw += 1.26 * (clock * 0.84 + i as f32).sin();
                    }
                    if let Some(s) = self.seen[team].filter(|s| clock - s.time < 3.) {
                        aim = Look::aim(flat(s.pos - me))
                    }
                }
            }
            if brain.stuck > 0.32 && brain.jump_delay <= 0. {
                brain.repath = 0.;
                cmd.motion.jump = true;
                brain.jump_delay = 1.12;
            }
            if brain.stuck > 0.61 {
                wish = Vec3::new(wish.z, 0., -wish.x);
                if brain.stuck > 1.1 {
                    brain.stuck = 0.
                }
            }
            if let Some(hold) = post {
                wish = hold.steer(me, wish);
            }
            if let Some(point) = order.and_then(|o| o.watch()) {
                let direction = flat(point - me);
                if direction.length_squared() > 0.25 {
                    aim = Look::aim(direction);
                }
            }
            if relay && screen::support(i, self.difficulty) {
                let target = if brain.tracking.is_none() && post.is_none() && brain.cover.is_none()
                {
                    screen::goal(l, p, status, site)
                } else {
                    None
                };
                if let Some(plan) =
                    brain
                        .smoke
                        .decide(l, p, target, clock, &mut self.screen_until[team], step)
                {
                    aim = plan.look;
                    wish = Vec3::ZERO;
                    cmd.motion = Default::default();
                    cmd.trigger = Default::default();
                    cmd.trigger.select = 4;
                    cmd.trigger.fire = plan.fire;
                    brain.stuck = 0.;
                } else {
                    screen::restore(p, cmd);
                }
            }
            let angle = (aim.yaw - p.look.yaw + PI).rem_euclid(PI * 2.) - PI;
            cmd.look.yaw += angle.clamp(-rate * step, rate * step);
            cmd.look.pitch += (aim.pitch - p.look.pitch).clamp(-rate * step, rate * step);
            cmd.look.clamp();
            brain.last_look = cmd.look;
            let relative = Quat::from_rotation_y(cmd.look.yaw) * wish;
            cmd.motion.axis = Vec2::new(relative.x, -relative.z).clamp_length_max(1.);
        }
        cmds
    }
}
fn flat(v: Vec3) -> Vec3 {
    v.with_y(0.)
}
fn perceive(frame: &Frame, l: &Level, id: usize, ffa: bool) -> Option<usize> {
    let me = &frame.players[id];
    let from = me.body.eye();
    let mut best = f32::INFINITY;
    let mut seen = None;
    for (i, target) in frame.players.iter().enumerate() {
        if id == i || !target.alive() || target.side == me.side && !ffa {
            continue;
        }
        let delta = target.body.eye() - from;
        let sq = delta.length_squared();
        if sq >= best
            || sq > 64. * 64.
            || sq > 6.25 && me.look.forward().dot(delta.normalize_or_zero()) < 0.15
        {
            continue;
        }
        if frame.visible(l, id, i) {
            best = sq;
            seen = Some(i)
        }
    }
    seen
}
#[cfg(test)]
mod tests {
    use super::*;
    use bw_modes::Rules;
    use std::path::Path;
    #[test]
    fn play_out_round() {
        for venue in bw_shared::Venue::ALL {
            play_round(venue);
        }
    }

    #[test]
    fn both_squads_can_route_to_both_sites_along_the_map_axes() {
        let root = Path::new("../../assets");
        for venue in bw_shared::Venue::ALL {
            let l = Level::load_at(root, venue).unwrap();
            let nav = NavMesh::load(venue.file(root, "nav"), &l.world).unwrap();
            let axes = Approach::new(&l);
            assert!(axes.back.dot(l.spawn(0, 0).1.forward()) < -0.99);
            let mut search = Search::default();
            for s in 0..2 {
                for member in 0..5 {
                    let (goal, _) = axes.approach(&l, s, member);
                    for side in 0..2 {
                        let start = l.spawn(side, member).0.feet;
                        let projected = nav.project_from(start, goal).unwrap();
                        assert!(
                            l.world.map.sites[s].contains(projected),
                            "{venue:?} {s} {member} at {projected:?}"
                        );
                        assert!(!nav.route(start, goal, &mut search).is_empty());
                    }
                }
            }
        }
    }

    fn play_round(venue: bw_shared::Venue) {
        let root = Path::new("../../assets");
        let l = Level::load_at(root, venue).unwrap();
        let n = NavMesh::load(venue.file(root, "nav"), &l.world).unwrap();
        let mut s = Squad::new(Default::default());
        let mut a = Arena::new(
            &l,
            Rules {
                buy: 0.5,
                live: 55.,
                fuse: 18.,
                ..Default::default()
            },
        );
        let mut kills = 0;
        let mut plants = 0;
        let mut shots = 0;
        for _ in 0..64 * 75 {
            let c = s.update(&l, &n, &mut a);
            assert!(c.iter().all(|v| v.valid()));
            a.step(&l, c, [0; 10]);
            for e in &a.events {
                match e {
                    bw_shared::Event::Kill { .. } => kills += 1,
                    bw_shared::Event::Shot { .. } => shots += 1,
                    bw_shared::Event::Plant { .. } => plants += 1,
                    _ => {}
                }
            }
            if a.frame.status.phase == Phase::End {
                break;
            }
        }
        println!(
            "{} ticks, {shots} shots, {kills} kills, {plants} plants: {:?}",
            a.frame.tick, a.frame.status.reason
        );
        for p in &a.frame.players {
            println!("{} at {:?}, hp {}", p.name, p.body.feet, p.hp);
        }
        assert!(kills + plants > 0 && shots > 0 && a.frame.status.phase == Phase::End)
    }
}
