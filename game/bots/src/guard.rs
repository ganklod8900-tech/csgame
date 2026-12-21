//! Teammates hold separate approaches while one player uses the console.
//! The plan uses only friendly positions, static geometry and the navigation
//! graph. An opposing team's channel never produces a destination.
use super::flat;
use bw_shared::{Level, arena::Frame};
use glam::Vec3;
use tide_nav::NavMesh;

#[derive(Clone, Copy)]
pub(super) struct Post {
    pub point: Vec3,
    pub watch: Vec3,
    pub actor: Vec3,
}

#[derive(Default)]
pub(super) struct Detail {
    owner: Option<u8>,
    posts: [Option<Post>; 10],
}
impl Detail {
    pub fn post(&self, i: usize) -> Option<Post> {
        self.posts[i]
    }

    pub fn update(&mut self, frame: &Frame, level: &Level, nav: &NavMesh) {
        let actor = frame.status.actor;
        if self.owner == actor {
            return;
        }
        self.owner = actor;
        self.posts.fill(None);
        let Some(owner) = actor.map(|i| &frame.players[i as usize]) else {
            return;
        };
        let anchor = owner.body.feet;
        let forward = flat(owner.look.forward()).normalize_or_zero();
        // Sample once per change of operator. Do not run pathfinding for
        // candidates that will be discarded.
        let mut candidates = [None; 24];
        for (i, entry) in candidates.iter_mut().enumerate() {
            let a = i as f32 * std::f32::consts::TAU / 24.;
            let dir = Vec3::new(a.cos(), 0., a.sin());
            if dir.dot(forward) > 0.78 {
                continue;
            }
            let r = if i % 2 == 0 { 3.6 } else { 4.8 };
            let target = anchor + dir * r;
            let Some(point) = nav.project_from(anchor, target) else {
                continue;
            };
            let delta = flat(point - anchor);
            if flat(point - target).length_squared() > 1.25
                || delta.length_squared() < 2.75_f32.powi(2)
                || delta.normalize().dot(forward) > 0.8
                || !level
                    .world
                    .clear(anchor + Vec3::Y * 1.25, point + Vec3::Y * 1.25)
            {
                continue;
            }
            // Prefer a lane where a sentry can see out past the next crate.
            let far = point + Vec3::Y * 1.4;
            let left = Vec3::new(-dir.z, 0., dir.x);
            let mut best = (0., dir);
            for offset in [0., -0.9, 0.9] {
                let look = (dir + left * offset).normalize();
                let d = level
                    .world
                    .ray(far, look, 16.)
                    .map_or(16., |h| h.point.distance(far));
                if d > best.0 {
                    best = (d, look)
                }
            }
            *entry = Some((
                Post {
                    point,
                    watch: best.1,
                    actor: anchor,
                },
                best.0,
            ));
        }
        // Reserve each post for one living friendly bot. The order is
        // deterministic, with the closest agents moving out of the way first.
        let mut members = [None; 5];
        let mut len = 0;
        for friend in &frame.players {
            if friend.side == owner.side && friend.bot && friend.id != owner.id && friend.alive() {
                members[len] = Some((friend.id, friend.body.feet));
                len += 1;
            }
        }
        members[..len].sort_unstable_by(|a, b| {
            a.unwrap()
                .1
                .distance_squared(anchor)
                .total_cmp(&b.unwrap().1.distance_squared(anchor))
        });
        for (id, here) in members.into_iter().flatten() {
            let mut best = (f32::INFINITY, None);
            let approach = flat(here - anchor).normalize_or_zero();
            for &(candidate, range) in candidates.iter().flatten() {
                let dir = flat(candidate.point - anchor).normalize();
                let mut cost = flat(here - candidate.point).length()
                    + 3.4 * (1. - dir.dot(approach))
                    - range * 0.2;
                for assigned in self.posts.iter().flatten() {
                    if assigned.point.distance_squared(candidate.point) < 2.4_f32.powi(2) {
                        cost = f32::INFINITY;
                        break;
                    }
                    cost += 3. * (candidate.watch.dot(assigned.watch) - 0.58).max(0.);
                }
                if cost < best.0 {
                    best = (cost, Some(candidate))
                }
            }
            self.posts[id as usize] = best.1;
        }
    }
}

impl Post {
    /// Avoid leaving a bot in front of the console while it is reloading
    /// or briefly stopping to aim. Movement still uses ordinary collisions.
    pub fn steer(self, feet: Vec3, wish: Vec3) -> Vec3 {
        let delta = flat(feet - self.actor);
        let dist = delta.length();
        if dist >= 2.5 {
            return wish;
        }
        let target = flat(self.point - self.actor).normalize_or_zero();
        let away = delta.try_normalize().unwrap_or(target);
        let toward = wish.dot(away).min(0.);
        let mut adjusted = wish - away * toward;
        if toward < -0.2 {
            let tangent = Vec3::new(-away.z, 0., away.x);
            let side = if tangent.dot(target) < 0. { -1. } else { 1. };
            adjusted += tangent * side * 0.85;
        }
        (adjusted + away * ((2.5 - dist) * 1.25).min(1.)).clamp_length_max(1.)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Squad;
    use bw_modes::Rules;
    use bw_shared::{arena::Arena, replay::Timeline};
    use std::path::Path;
    fn setup() -> (Level, NavMesh, Timeline) {
        let level = Level::load(Path::new("../../assets")).unwrap();
        let nav = NavMesh::load("../../assets/maps/caldera.nav", &level.world).unwrap();
        let timeline = Timeline::open(Path::new("../../replays/riptide.replay"), &level).unwrap();
        (level, nav, timeline)
    }
    #[test]
    fn guards_use_distinct_walkable_posts_outside_the_console_view() {
        let (level, nav, mut replay) = setup();
        let mut detail = Detail::default();
        for t in [11.875, 40.5, 62.375, 84.4, 102.8] {
            let mut frame = replay.frame(t, true, |_| {}).unwrap();
            let owner = frame.status.actor.unwrap() as usize;
            let side = frame.players[owner].side;
            let p = frame.players[owner].body.feet;
            let forward = flat(frame.players[owner].look.forward()).normalize_or_zero();
            for friend in &mut frame.players {
                friend.hp = 100;
            }
            detail.update(&frame, &level, &nav);
            let mut assigned = Vec::<Vec3>::new();
            for (i, player) in frame.players.iter().enumerate() {
                if i == owner || player.side != side {
                    assert!(detail.post(i).is_none());
                    continue;
                }
                let post = detail
                    .post(i)
                    .unwrap_or_else(|| panic!("no guard post at time {t} slot {i}"));
                assert_eq!(Some(post.point), nav.project(post.point));
                assert!(flat(post.point - p).length() > 2.7);
                assert!(flat(post.point - p).normalize().dot(forward) <= 0.8);
                assert!(assigned.iter().all(|q| q.distance(post.point) >= 2.39));
                assert!(post.watch.is_normalized());
                assigned.push(post.point);
                assert!(!nav.route(p, post.point, &mut Default::default()).is_empty());
            }
            assert_eq!(assigned.len(), 4);
            frame.status.actor = None;
            detail.update(&frame, &level, &nav);
            assert!(detail.posts.iter().all(Option::is_none));
        }
    }

    #[test]
    fn defuser_keeps_control_and_crowded_ally_moves_away() {
        let (level, nav, mut replay) = setup();
        for hz in [64, 128] {
            let mut arena = Arena::new(
                &level,
                Rules {
                    hz,
                    ..replay.rules()
                },
            );
            arena.frame = replay.frame(101.25, true, |_| {}).unwrap();
            let mut squad = Squad::new(Default::default());
            let owner = arena.frame.status.actor.unwrap() as usize;
            let p = arena.frame.players[owner].body.feet;
            let ally = arena
                .frame
                .players
                .iter()
                .enumerate()
                .filter(|(i, q)| {
                    *i != owner && q.side == arena.frame.players[owner].side && q.alive()
                })
                .min_by(|(_, a), (_, b)| {
                    a.body
                        .feet
                        .distance_squared(p)
                        .total_cmp(&b.body.feet.distance_squared(p))
                })
                .unwrap()
                .0;
            let start = arena.frame.players[ally].body.feet.distance(p);
            assert!(start < 1.75, "recorded distance {start}");
            for _ in 0..hz {
                let cmds = squad.update(&level, &nav, &mut arena);
                assert!(cmds[owner].interact && !cmds[ally].interact);
                assert!(cmds.iter().all(|cmd| cmd.valid()));
                arena.step(&level, cmds, [0; 10]);
            }
            let end = arena.frame.players[ally].body.feet.distance(p);
            println!("guard spacing {hz} Hz: {start:.3} -> {end:.3} m");
            assert!(end > 2.4, "{hz} Hz, {start} -> {end}");
            assert_eq!(arena.frame.status.actor, Some(owner as u8));

            // Cancel through the same command used by a human. The previous
            // sentry should get back to the device, rather than guard a
            // cancelled interaction indefinitely.
            arena.frame.players[owner].bot = false;
            let release = squad.update(&level, &nav, &mut arena);
            arena.step(&level, release, [0; 10]);
            assert!(arena.frame.status.actor.is_none());
            assert_eq!(arena.frame.status.progress, 0.);
            let mut replacement = None;
            for _ in 0..3 * hz {
                let cmds = squad.update(&level, &nav, &mut arena);
                arena.step(&level, cmds, [0; 10]);
                if arena.frame.status.actor.is_some() {
                    replacement = arena.frame.status.actor;
                    break;
                }
            }
            let replacement =
                usize::from(replacement.expect("a friendly bot resumed the objective"));
            assert_ne!(owner, replacement);
            assert_eq!(
                arena.frame.players[owner].side,
                arena.frame.players[replacement].side
            );
        }
    }
}
