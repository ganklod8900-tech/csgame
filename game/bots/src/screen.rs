//! Smoke use is coordinated by a short reservation per team. This planner
//! only sees its owner, the chosen point and static map collisions. Advance
//! a few virtual ticks at a time, then submit a normal equip/fire command.
use super::{Difficulty, flat};
use bw_modes::{Phase, Status};
use bw_shared::{Cloud, Command, Level, Player, Projectile};
use bw_weapons::Kind;
use glam::Vec3;
use tide_core::Look;

pub(super) fn support(slot: usize, difficulty: Difficulty) -> bool {
    difficulty != Difficulty::Recruit && matches!(slot % 5, 1 | 3)
}

pub(super) fn goal(l: &Level, p: &Player, s: Status, site: usize) -> Option<Vec3> {
    if p.kit.reload > 0. || p.kit.cooldown > 0. || !p.body.grounded || p.hurt > 0.1 {
        return None;
    }
    let here = p.body.feet;
    let target = match s.phase {
        Phase::Live if s.attack == p.side && s.actor.is_none() && s.remaining > 9. => {
            let center = l.world.map.sites[site].center;
            // Screen the far approach to the point the squad has chosen.
            center + flat(center - here).normalize_or_zero() * 3.7
        }
        Phase::Armed if s.attack != p.side && s.actor.is_none() && s.remaining > 11. => s.device?,
        _ => return None,
    };
    let distance = flat(target - here).length();
    (7.5..=18.).contains(&distance).then_some(target)
}

pub(super) fn restore(p: &Player, cmd: &mut Command) {
    if p.kit.kind().grenade() {
        // A spent item returns to the previous slot in Kit::step.
        cmd.trigger = Default::default();
        if p.kit.gun().ammo > 0 {
            cmd.trigger.select = if p.kit.slots[0].is_some_and(|gun| gun.ammo > 0) {
                1
            } else {
                2
            };
        }
    }
}

#[derive(Default)]
pub(super) struct Plan {
    attempt: Option<Attempt>,
    retry: f32,
}
struct Attempt {
    point: Vec3,
    end: f32,
    step: usize,
    origin: Vec3,
    path: Option<Projectile>,
    result: Option<Look>,
}
impl Plan {
    pub fn cancel(&mut self) {
        self.attempt = None;
    }
    /// The active player, a public objective and the absence of a visible
    /// threat are established by the caller. Do not search a live enemy list.
    pub fn decide(
        &mut self,
        l: &Level,
        p: &Player,
        goal: Option<Vec3>,
        clock: f32,
        team_until: &mut f32,
        dt: f32,
    ) -> Option<Decision> {
        let Some(point) = goal else {
            self.cancel();
            return None;
        };
        if !p.kit.slots[3].is_some_and(|gun| gun.kind == Kind::Smoke && gun.ammo > 0) {
            self.cancel();
            return None;
        }
        if self.attempt.is_none() {
            if clock < self.retry || clock < *team_until {
                return None;
            }
            self.retry = clock + 5.;
            *team_until = clock + 2.25;
            self.attempt = Some(Attempt {
                point,
                end: clock + 1.8,
                step: 0,
                origin: p.body.eye(),
                path: None,
                result: None,
            });
        }
        let work = self.attempt.as_mut()?;
        if clock > work.end || work.point.distance_squared(point) > 1. {
            self.cancel();
            return None;
        }
        let eye = p.body.eye();
        if work.origin.distance_squared(eye) > 0.0064 {
            // Getting pushed by another player invalidates this path.
            work.path = None;
            work.result = None;
            work.origin = eye;
        }
        let mut aim = Look::aim(work.point - work.origin);
        if flat(p.body.velocity).length() < 0.16 && work.result.is_none() {
            // The game physics step is shared with the server, including
            // bounces. Spread the work across ticks and reject poor coverage.
            const ARCS: [(f32, f32); 12] = [
                (0.1, 0.),
                (0.1, -0.13),
                (0.1, 0.13),
                (0.235, 0.),
                (0.19, -0.11),
                (0.19, 0.11),
                (0.255, 0.),
                (0.06, 0.),
                (-0.14, 0.),
                (0.30, 0.),
                (0.16, 0.),
                (-0.36, 0.),
            ];
            let Some(&(pitch, yaw)) = ARCS.get(work.step) else {
                self.cancel();
                return None;
            };
            aim.pitch = pitch;
            aim.yaw += yaw;
            aim.clamp();
            let path = work
                .path
                .get_or_insert_with(|| Projectile::launch(p.id, Kind::Smoke, aim, work.origin));
            for _ in 0..16 {
                if !path.advance(&l.world, dt) {
                    let landing = path.pos;
                    work.path = None;
                    work.step += 1;
                    // Require the fully grown cloud to obscure both eye
                    // heights at the requested point, even at the edge.
                    let cloud = Cloud {
                        age: 1.,
                        ..Cloud::open(landing)
                    };
                    if [1.05, 1.61].into_iter().all(|height| {
                        let eye = work.point + Vec3::Y * height;
                        cloud.blocks(eye, eye)
                    }) {
                        work.result = Some(aim);
                    }
                    break;
                }
            }
        }
        let ready = work.result;
        let look = ready.unwrap_or_else(|| Look::aim(work.point - eye));
        let fire = ready.is_some()
            && p.kit.kind() == Kind::Smoke
            && p.kit.draw <= 0.
            && p.look.forward().dot(look.forward()) > 0.99998;
        if fire {
            *team_until = clock + 11.;
            self.cancel();
        }
        Some(Decision { look, fire })
    }
}

pub(super) struct Decision {
    pub look: Look,
    pub fire: bool,
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Squad;
    use bw_modes::Rules;
    use bw_shared::{
        Event,
        arena::{Arena, Purchase},
    };
    use std::path::Path;
    use tide_nav::NavMesh;

    #[test]
    fn smoke_is_optional_paid_equipment_and_allied_planning_is_exclusive() {
        let level = Level::load(Path::new("../../assets")).unwrap();
        let nav = NavMesh::load("../../assets/maps/caldera.nav", &level.world).unwrap();
        for difficulty in [
            Difficulty::Recruit,
            Difficulty::Operator,
            Difficulty::Veteran,
        ] {
            let mut game = Arena::new(&level, Rules::default());
            let mut squad = Squad::new(difficulty);
            for q in &mut game.frame.players {
                q.credits = 5350;
            }
            game.frame.players[3].credits = 900;
            let cmds = squad.update(&level, &nav, &mut game);
            let scout = &game.frame.players[1];
            let expected = difficulty != Difficulty::Recruit;
            let amount = 5350
                - Purchase::Weapon(Kind::Rifle).price(&level.catalog)
                - Purchase::Plate.price(&level.catalog)
                - if expected {
                    level.catalog[Kind::Smoke].price
                } else {
                    0
                };
            assert_eq!(scout.credits, amount);
            assert_eq!(scout.kit.slots[3].is_some(), expected);
            assert!(game.frame.players[3].kit.slots[3].is_none());
            if expected {
                let mut a = Plan::default();
                let mut b = Plan::default();
                let mut reserved = 0.;
                let goal = Some(Vec3::new(0., 0., -7.));
                assert!(
                    a.decide(&level, scout, goal, 1., &mut reserved, 1. / 64.)
                        .is_some()
                );
                assert!(
                    b.decide(&level, scout, goal, 1., &mut reserved, 1. / 64.)
                        .is_none()
                );
                assert!(
                    a.decide(&level, scout, None, 1.1, &mut reserved, 1. / 64.)
                        .is_none()
                );
                assert!(a.attempt.is_none());
            }
            game.step(&level, cmds, [0; 10]);
            assert_eq!(game.frame.players[1].kit.kind(), Kind::Rifle);
        }
    }

    #[test]
    fn a_real_bot_throws_through_the_server_and_switches_back_at_both_rates() {
        let level = Level::load(Path::new("../../assets")).unwrap();
        let nav = NavMesh::load("../../assets/maps/caldera.nav", &level.world).unwrap();
        for hz in [64, 128] {
            let mut game = Arena::new(
                &level,
                Rules {
                    hz,
                    buy: 0.75,
                    live: 47.,
                    ..Default::default()
                },
            );
            let mut squad = Squad::new(Difficulty::Operator);
            // Two friendly entries into the west lane. The player on the
            // other side stays in spawn and supplies no visibility data.
            for i in 0..10 {
                game.set_enabled(i, matches!(i, 1 | 3 | 5));
            }
            game.frame.players[5].bot = false;
            game.frame.players[1].credits = 5350;
            game.frame.players[3].credits = 5350;
            let mut count = 0;
            let mut requested = None;
            let mut deployed = None;
            let mut owner = 0;
            for _ in 0..(hz * 16) {
                let commands = squad.update(&level, &nav, &mut game);
                assert!(commands.iter().all(|cmd| cmd.valid()));
                assert!(game.events.len() <= 96);
                for (i, cmd) in commands.iter().enumerate() {
                    if cmd.trigger.fire && cmd.trigger.select == 4 {
                        requested = goal(&level, &game.frame.players[i], game.frame.status, 0);
                    }
                }
                game.step(&level, commands, [0; 10]);
                for event in &game.events {
                    if let Event::Shot {
                        source,
                        kind: Kind::Smoke,
                        ..
                    } = *event
                    {
                        count += 1;
                        owner = source as usize;
                        assert!(
                            commands[owner].trigger.fire && commands[owner].trigger.select == 4
                        );
                    }
                    if let Event::Burst { smoke: true, pos } = *event {
                        deployed = Some(pos);
                    }
                }
                if deployed.is_some() {
                    break;
                }
            }
            let center = level.world.map.sites[0].center;
            println!("smoke at {hz} Hz: {count} throws, position {deployed:?}");
            assert_eq!(count, 1);
            let cloud = deployed.unwrap();
            assert!(flat(cloud - center).length() < 6.8);
            assert_eq!(game.frame.objects.smoke.len(), 1);
            for _ in 0..hz / 2 {
                let commands = squad.update(&level, &nav, &mut game);
                game.step(&level, commands, [0; 10]);
            }
            let aim = requested.unwrap() + Vec3::Y * 1.6;
            assert!(game.frame.objects.smoke[0].blocks(aim, aim));
            assert_eq!(game.frame.players[owner].kit.kind(), Kind::Rifle);
            assert!(game.frame.players[owner].kit.slots[3].is_none());
        }
    }

    #[test]
    fn ten_players_finish_a_paid_round_with_smoke() {
        let level = Level::load(Path::new("../../assets")).unwrap();
        let nav = NavMesh::load("../../assets/maps/caldera.nav", &level.world).unwrap();
        for hz in [64, 128] {
            let mut game = Arena::new(
                &level,
                Rules {
                    hz,
                    buy: 0.75,
                    live: 50.,
                    fuse: 18.,
                    ..Default::default()
                },
            );
            for q in &mut game.frame.players {
                q.credits = 5350;
            }
            let mut squad = Squad::new(Difficulty::Operator);
            let mut throws = 0;
            let mut clouds = 0;
            let mut last = [None; 2];
            for _ in 0..(hz * 70) {
                let inputs = squad.update(&level, &nav, &mut game);
                assert!(inputs.iter().all(|cmd| cmd.valid()));
                game.step(&level, inputs, [0; 10]);
                for e in &game.events {
                    match e {
                        Event::Shot {
                            source,
                            kind: Kind::Smoke,
                            ..
                        } => {
                            let actor = &game.frame.players[*source as usize];
                            let prior = last[actor.side as usize].replace(game.frame.tick);
                            assert!(
                                prior.is_none_or(|t| game.frame.tick - t >= u32::from(hz) * 11)
                            );
                            throws += 1;
                        }
                        Event::Burst { smoke: true, .. } => clouds += 1,
                        _ => {}
                    }
                }
                if game.frame.status.phase == Phase::End {
                    break;
                }
            }
            println!(
                "squad smoke at {hz} Hz: {throws} throws, {clouds} clouds, {:?}",
                game.frame.status.reason
            );
            assert!(clouds > 0 && throws >= clouds);
            assert_eq!(game.frame.status.phase, Phase::End);
        }
    }
}
