//! Free-for-all uses the cover and deployment markers authored in Blender.
//! Visibility is an authority-only query, never sent to a bot or client.
use super::*;
use arena::{Arena, PLAYERS};
use bw_modes::Mode;

pub(crate) fn candidates(level: &Level) -> Vec<(Body, Look)> {
    let w = &level.world;
    let mut points = Vec::new();
    let markers = w
        .map
        .spawns
        .iter()
        .map(|s| s.center)
        .chain(w.map.cover.iter().copied())
        .chain(w.map.sites.iter().map(|s| s.center));
    for hint in markers.take(512) {
        if !hint.is_finite() {
            continue;
        }
        let Some(floor) = w.ray(hint + Vec3::Y * 0.28, -Vec3::Y, 0.63) else {
            continue;
        };
        if floor.normal.y < 0.995
            || w.blocked(floor.point, 0.45, 1.86)
            || w.map
                .props
                .iter()
                .any(|p| floor.point.distance_squared(*p) < 0.9)
        {
            continue;
        }
        let body = Body::at(floor.point);
        let center = (-floor.point).with_y(0.).normalize_or_zero();
        // Face the interior along a walkable exit instead of facing the crate.
        let mut best = None;
        for j in -10..10 {
            let look = Look {
                yaw: j as f32 * std::f32::consts::TAU / 20.,
                pitch: 0.,
            };
            let d = look.forward();
            let leg = w
                .ray(floor.point + Vec3::Y * 0.54, d, 6.)
                .map_or(6., |h| h.distance);
            if leg < 2.8 {
                continue;
            }
            let head = w.ray(body.eye(), d, 16.).map_or(16., |h| h.distance);
            let score = leg + head + d.dot(center) * 6.;
            if best.is_none_or(|(x, _)| score > x) {
                best = Some((score, look));
            }
        }
        if let Some((_, look)) = best {
            points.push((body, look));
        }
    }
    points
}

impl Arena {
    pub(crate) fn scatter(&mut self, l: &Level) {
        self.deployments = candidates(l);
        // Greedy farthest-point placement. Only already placed players count.
        for p in &mut self.frame.players {
            p.hp = 0;
        }
        for i in 0..PLAYERS {
            let (body, look) = self.reenter(l, i);
            let p = &mut self.frame.players[i];
            p.body = body;
            p.look = look;
            p.hp = 100;
        }
    }
    pub(crate) fn reenter(&self, l: &Level, id: usize) -> (Body, Look) {
        let owner = &self.frame.players[id];
        let fallback = l.spawn((id / 5) as u8, (id + owner.deaths as usize * 3) % 5);
        if self.rules.mode != Mode::Deathmatch || self.deployments.is_empty() {
            return fallback;
        }
        let n = self.deployments.len();
        let start = (self.match_seed as usize + id * 17 + owner.deaths as usize * 47) % n;
        let mut best = fallback;
        let mut high = f32::NEG_INFINITY;
        for k in 0..n {
            let point = self.deployments[(start + k) % n];
            let (body, _) = point;
            let mut nearest = 32f32;
            let mut danger = 0.;
            for p in &self.frame.players {
                if p.id as usize == id || !p.alive() {
                    continue;
                }
                let distance = p.body.feet.distance(body.feet);
                nearest = nearest.min(distance);
                if distance < 5. {
                    danger += 300. * (5. - distance);
                }
                if l.world.clear(p.body.eye(), body.eye())
                    || l.world.clear(p.body.eye(), body.feet + Vec3::Y * 0.96)
                {
                    danger += 35. + (28. - distance).max(0.) * 2.;
                }
            }
            if owner.deaths > 0 && body.feet.distance(owner.body.feet) < 7. {
                danger += 20.;
            }
            for g in &self.frame.objects.flying {
                if g.kind == Kind::Frag && g.pos.distance(body.feet) < 7. {
                    danger += 180.;
                }
            }
            let score = nearest - danger - (9. - nearest).max(0.) * 12.;
            if score > high {
                best = point;
                high = score;
            }
        }
        best
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    use bw_modes::Rules;
    #[test]
    fn caldera_distributes_free_for_all_and_rejects_dead_inputs() {
        let l = Level::load(Path::new("../../assets")).unwrap();
        let mut a = Arena::new(
            &l,
            Rules {
                mode: Mode::Deathmatch,
                ..Default::default()
            },
        );
        assert!(a.deployments.len() >= 42);
        let mut min = f32::INFINITY;
        let mut lines = 0;
        for (i, p) in a.frame.players.iter().enumerate() {
            assert!(
                !l.world
                    .blocked(p.body.feet, bw_movement::RADIUS, p.body.height())
            );
            assert!(
                l.world
                    .clear(p.body.eye(), p.body.eye() + p.look.forward() * 2.5)
            );
            for q in &a.frame.players[..i] {
                min = min.min(p.body.feet.distance(q.body.feet));
                lines += usize::from(l.world.clear(p.body.eye(), q.body.eye()));
            }
        }
        println!(
            "{} candidates, closest {:.2} m, {} clear sightlines / 45 pairs",
            a.deployments.len(),
            min,
            lines
        );
        assert!(min >= 8., "closest {min}");
        assert!(lines <= 5, "open sight lines {lines}");
        assert_eq!(a.frame.status.phase, bw_modes::Phase::Buy);
        for _ in 0..3 * a.rules.hz {
            let mut c = Command::default();
            c.trigger.fire = true;
            a.step(&l, [c; 10], [0; 10]);
            assert!(
                a.frame
                    .players
                    .iter()
                    .all(|p| p.hp == 100 && p.kit.shots == 0)
            );
        }
        assert_eq!(a.frame.status.phase, bw_modes::Phase::Live);
        let p = &mut a.frame.players[0];
        p.hp = 0;
        p.deaths = 1;
        p.dead_time = a.rules.respawn;
        let (body, look) = a.reenter(&l, 0);
        let mut cmds = [Command::default(); PLAYERS];
        cmds[0].look.pitch = 1.1;
        cmds[0].trigger.fire = true;
        a.step(&l, cmds, [0; PLAYERS]);
        let p = &a.frame.players[0];
        assert_eq!(p.body.feet, body.feet);
        assert_eq!(p.look.yaw, look.yaw);
        assert_eq!(p.look.pitch, 0.);
        assert_eq!(p.kit.shots, 0);
    }
}
