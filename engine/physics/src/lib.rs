//! Immutable world collision. Rapier owns the static query tree. The kinematic
//! sweep uses its local candidate set so stair semantics match on both peers.
use anyhow::{Context, Result, ensure};
use glam::Vec3;
use rapier3d::prelude::*;
use serde::{Deserialize, Serialize};
use std::path::Path;

#[derive(Copy, Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum Surface {
    #[default]
    Stone,
    Wood,
    Metal,
    Glass,
}
#[derive(Copy, Clone, Debug, Serialize, Deserialize)]
pub struct Solid {
    pub center: Vec3,
    pub size: Vec3,
    pub surface: Surface,
}
impl Solid {
    pub fn min(self) -> Vec3 {
        self.center - self.size * 0.5
    }
    pub fn max(self) -> Vec3 {
        self.center + self.size * 0.5
    }
    pub fn overlaps(&self, min: Vec3, max: Vec3) -> bool {
        self.max().cmpgt(min).all() && self.min().cmplt(max).all()
    }
}
#[derive(Clone, Copy, Debug, Serialize, Deserialize)]
pub struct Spawn {
    pub center: Vec3,
    pub yaw: f32,
    pub side: u8,
}
#[derive(Clone, Copy, Debug, Serialize, Deserialize)]
pub struct Site {
    pub center: Vec3,
    pub radius: f32,
}
impl Site {
    pub fn contains(&self, p: Vec3) -> bool {
        (self.center.y - p.y).abs() < 1.7
            && self.center.with_y(0.).distance_squared(p.with_y(0.)) <= self.radius * self.radius
    }
}
#[derive(Clone, Copy, Debug, Serialize, Deserialize)]
pub struct Light {
    pub center: Vec3,
    pub color: Vec3,
    pub radius: f32,
}
#[derive(Clone, Copy, Debug, Serialize, Deserialize)]
pub struct Ladder {
    pub center: Vec3,
    pub height: f32,
}
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct Map {
    pub name: String,
    pub bounds: [f32; 2],
    pub solids: Vec<Solid>,
    pub spawns: Vec<Spawn>,
    pub sites: Vec<Site>,
    #[serde(default)]
    pub targets: Vec<Vec3>,
    #[serde(default)]
    pub lights: Vec<Light>,
    #[serde(default)]
    pub ladders: Vec<Ladder>,
    #[serde(default)]
    pub cover: Vec<Vec3>,
    #[serde(default)]
    pub props: Vec<Vec3>,
}
impl Map {
    pub fn load(path: impl AsRef<Path>) -> Result<Self> {
        let p = path.as_ref();
        let map: Self =
            serde_json::from_slice(&std::fs::read(p).with_context(|| p.display().to_string())?)?;
        map.validate()?;
        Ok(map)
    }
    pub fn validate(&self) -> Result<()> {
        ensure!(
            self.bounds
                .iter()
                .all(|b| b.is_finite() && *b >= 2. && *b <= 512.),
            "Invalid world size"
        );
        ensure!(
            !self.solids.is_empty()
                && self.solids.iter().all(|s| s.size.min_element() > 0.
                    && s.size.is_finite()
                    && s.center.is_finite()),
            "Invalid solid"
        );
        ensure!(
            self.spawns
                .iter()
                .all(|s| s.side < 2 && s.center.is_finite() && s.yaw.is_finite()),
            "Invalid spawn"
        );
        ensure!(
            self.targets.len() <= u8::MAX as usize + 1
                && self.targets.iter().all(|p| p.is_finite()),
            "Invalid range targets"
        );
        ensure!(
            self.sites
                .iter()
                .all(|s| s.center.is_finite() && s.radius > 0.),
            "Invalid zone"
        );
        ensure!(
            self.lights
                .iter()
                .all(|s| s.center.is_finite() && s.color.is_finite() && s.radius > 0.),
            "Invalid light"
        );
        Ok(())
    }
}
pub struct World {
    pub map: Map,
    colliders: ColliderSet,
    bodies: RigidBodySet,
    broad: BroadPhaseBvh,
    narrow: NarrowPhase,
}
#[derive(Debug, Copy, Clone)]
pub struct Hit {
    pub point: Vec3,
    pub normal: Vec3,
    pub distance: f32,
    pub solid: usize,
    pub surface: Surface,
}
fn point(p: Vec3) -> Point<f32> {
    Point::new(p.x, p.y, p.z)
}
fn vec(p: Vec3) -> Vector<f32> {
    Vector::new(p.x, p.y, p.z)
}
impl World {
    pub fn new(map: Map) -> Self {
        let mut colliders = ColliderSet::new();
        let bodies = RigidBodySet::new();
        let mut broad = BroadPhaseBvh::new();
        let handles: Vec<_> = map
            .solids
            .iter()
            .enumerate()
            .map(|(id, b)| {
                let d = b.size * 0.5;
                colliders.insert(
                    ColliderBuilder::cuboid(d.x, d.y, d.z)
                        .translation(vec(b.center))
                        .user_data(id as u128),
                )
            })
            .collect();
        broad.update(
            &IntegrationParameters::default(),
            &colliders,
            &bodies,
            &handles,
            &[],
            &mut vec![],
        );
        Self {
            map,
            colliders,
            bodies,
            broad,
            narrow: NarrowPhase::new(),
        }
    }
    fn query(&self) -> QueryPipeline<'_> {
        self.broad.as_query_pipeline(
            self.narrow.query_dispatcher(),
            &self.bodies,
            &self.colliders,
            QueryFilter::default(),
        )
    }
    pub fn ray(&self, p: Vec3, dir: Vec3, range: f32) -> Option<Hit> {
        self.trace(p, dir, range, None)
    }
    /// Clip the path of a sphere against the static world, without sliding.
    /// The returned centre stays on the original segment even in a corner.
    pub fn clip_sphere(&self, from: Vec3, to: Vec3, radius: f32) -> Vec3 {
        use rapier3d::parry::{query::ShapeCastOptions, shape::Ball};
        let offset = to - from;
        if offset.length_squared() < 1e-12 {
            return from;
        }
        let options = ShapeCastOptions {
            max_time_of_impact: 1.,
            compute_impact_geometry_on_penetration: false,
            ..Default::default()
        };
        let hit = self.query().cast_shape(
            &Isometry::translation(from.x, from.y, from.z),
            &vec(offset),
            &Ball::new(radius),
            options,
        );
        hit.map_or(to, |(_, hit)| {
            from + offset * hit.time_of_impact.clamp(0., 1.)
        })
    }
    pub fn trace(&self, p: Vec3, dir: Vec3, range: f32, ignore: Option<usize>) -> Option<Hit> {
        let filter = |_: ColliderHandle, c: &Collider| Some(c.user_data as usize) != ignore;
        let q = self
            .query()
            .with_filter(QueryFilter::default().predicate(&filter));
        let (h, info) = q.cast_ray_and_get_normal(&Ray::new(point(p), vec(dir)), range, true)?;
        let solid = self.colliders[h].user_data as usize;
        let n = info.normal;
        Some(Hit {
            point: p + dir * info.time_of_impact,
            normal: Vec3::new(n.x, n.y, n.z),
            distance: info.time_of_impact,
            solid,
            surface: self.map.solids[solid].surface,
        })
    }
    pub fn clear(&self, from: Vec3, to: Vec3) -> bool {
        self.any_clear(from, [to])
    }

    /// Visibility to any of a group of nearby targets (e.g. head and torso).
    /// A wall that blocked the preceding ray often also blocks the next one.
    /// Test that collider first, falling back to the whole tree on every miss.
    /// No occluder or visibility decision is shared between calls.
    pub fn any_clear<const N: usize>(&self, from: Vec3, points: [Vec3; N]) -> bool {
        let query = self.query();
        let mut last: Option<&Collider> = None;
        let origin = point(from);
        for to in points {
            let delta = to - from;
            if delta.length_squared() < 0.0001 {
                return true;
            }
            let ray = Ray::new(origin, vec(delta.normalize()));
            let range = delta.length() - 0.001;
            // A shape includes a hit exactly at max_toi. Rapier’s world
            // query excludes that endpoint, so let the tree decide ties.
            if let Some(obstacle) = last
                && obstacle
                    .shape()
                    .cast_ray(obstacle.position(), &ray, range, true)
                    .is_some_and(|t| t < range)
            {
                continue;
            }
            let Some((handle, _)) = query.cast_ray(&ray, range, true) else {
                return true;
            };
            last = Some(&self.colliders[handle]);
        }
        false
    }
    pub fn blocked(&self, feet: Vec3, r: f32, h: f32) -> bool {
        let pad = Vec3::new(r, 0., r);
        let min = feet - pad + Vec3::Y * 0.002;
        let max = feet + pad + Vec3::Y * h;
        self.query()
            .intersect_aabb_conservative(Aabb::new(point(min), point(max)))
            .any(|(_, s)| self.map.solids[s.user_data as usize].overlaps(min, max))
    }
    /// Continuous axis sweeps. A step is accepted only with full clearance at the new height.
    pub fn sweep(&self, start: Vec3, radius: f32, height: f32, delta: Vec3, step: f32) -> Contact {
        let pad = Vec3::new(radius, 0., radius);
        let top = pad + Vec3::Y * height;
        let min = start + delta.min(Vec3::ZERO) - pad - Vec3::Y * (step + 0.01);
        let max = start + delta.max(Vec3::ZERO) + top + Vec3::Y * (step + 0.01);
        let q = self.query();
        let bounds = Aabb::new(point(min), point(max));
        let near = || {
            q.intersect_aabb_conservative(bounds)
                .map(|(_, s)| self.map.solids[s.user_data as usize])
        };
        let mut end = start;
        let mut contact = Contact::default();
        for axis in [0, 2] {
            let mut dest = end + Vec3::AXES[axis] * delta[axis];
            let mut raise = end.y;
            for b in near() {
                let mut lo = b.min() - top;
                let mut hi = b.max() + pad;
                lo.y += 0.0001;
                hi.y -= 0.0001;
                let other = 2 - axis;
                if end.y <= lo.y
                    || end.y >= hi.y
                    || end[other] <= lo[other]
                    || end[other] >= hi[other]
                {
                    continue;
                }
                let up = delta[axis] > 0.;
                let hit = if up {
                    end[axis] <= lo[axis] + 0.0001 && dest[axis] > lo[axis]
                } else {
                    end[axis] >= hi[axis] - 0.0001 && dest[axis] < hi[axis]
                };
                if hit {
                    let y = b.max().y;
                    let next = dest.with_y(y);
                    if step > 0.
                        && y <= start.y + step
                        && !near().any(|s| s.overlaps(next - pad + Vec3::Y * 0.001, next + top))
                    {
                        raise = raise.max(y);
                    } else {
                        dest[axis] = if up { lo[axis] } else { hi[axis] };
                        contact.wall[axis / 2] = true;
                    }
                }
            }
            end = dest.with_y(raise);
        }
        let mut y = end.y + delta.y;
        let mut ground = f32::NEG_INFINITY;
        for b in near() {
            let lo = b.min() - top;
            let hi = b.max() + pad;
            if end.x <= lo.x || end.x >= hi.x || end.z <= lo.z || end.z >= hi.z {
                continue;
            }
            if delta.y <= 0. && end.y + 0.0001 >= hi.y && y - step <= hi.y && hi.y > ground {
                ground = hi.y;
                contact.floor = Some(b.surface)
            } else if delta.y > 0. && end.y <= lo.y + 0.0001 && y >= lo.y {
                y = lo.y;
                contact.ceiling = true
            }
        }
        end.y = if contact.floor.is_some() { ground } else { y };
        contact.feet = end;
        contact
    }
}
#[derive(Debug, Default)]
pub struct Contact {
    pub feet: Vec3,
    pub floor: Option<Surface>,
    pub wall: [bool; 2],
    pub ceiling: bool,
}
#[cfg(test)]
mod tests {
    use super::*;
    fn scene() -> World {
        World::new(Map::load("../../assets/maps/greybox.json").unwrap())
    }
    fn reference_clear(world: &World, from: Vec3, to: Vec3) -> bool {
        let d = to - from;
        d.length_squared() < 0.0001 || world.ray(from, d.normalize(), d.length() - 0.001).is_none()
    }
    #[test]
    fn grouped_sight_agrees_with_independent_world_traces() {
        let w = World::new(Map::load("../../assets/maps/caldera.json").unwrap());
        let mut seed = 145903_u32;
        let mut coordinate = || {
            seed = seed.wrapping_mul(1664525).wrapping_add(1013904223);
            (seed >> 8) as f32 / 16777216.
        };
        let mut point = || {
            Vec3::new(
                coordinate() * 52. - 26.,
                coordinate() * 4.,
                coordinate() * 62. - 31.,
            )
        };
        let mut partial = 0;
        for _ in 0..2048 {
            let from = point();
            let to = point();
            let side = (to - from).cross(Vec3::Y).normalize_or_zero() * 0.27;
            let mid = to - Vec3::Y * 0.47;
            let targets = [
                to,
                to - Vec3::Y * 0.58,
                mid + side,
                mid - side,
                to - Vec3::Y * 1.4,
            ];
            let expected = targets.map(|p| reference_clear(&w, from, p));
            assert_eq!(targets.map(|p| w.clear(from, p)), expected);
            assert_eq!(w.any_clear(from, targets), expected.contains(&true));
            if !expected[0] && expected.contains(&true) {
                partial += 1
            }
        }
        assert!(
            partial > 0,
            "Exercise occluder misses and fallback to the full tree"
        );
    }
    #[test]
    fn sight_parallel_to_faces_and_close_to_edges() {
        let world = World::new(Map {
            solids: vec![Solid {
                center: Vec3::ZERO,
                size: Vec3::splat(2.),
                surface: Surface::Stone,
            }],
            ..Default::default()
        });
        for axis in [Vec3::X, Vec3::Y, Vec3::Z] {
            let transverse = Vec3::new(axis.z, axis.x, axis.y);
            for offset in [0., 0.99999, 1., 1.00001, -1., -1.00001] {
                let from = -4. * axis + transverse * offset;
                let blocked = Vec3::ZERO;
                for extent in [0., 0.0099, 0.01, 2.999, 3., 3.001, 3.002, 4., 8.] {
                    let target = from + axis * extent;
                    let expected = reference_clear(&world, from, target);
                    assert_eq!(world.clear(from, target), expected, "{from} -> {target}");
                    assert_eq!(
                        world.any_clear(from, [blocked, target]),
                        expected,
                        "{from} -> {target}"
                    );
                }
            }
        }
        assert!(!world.any_clear(Vec3::ZERO, []));
    }
    #[test]
    fn spawns_clear() {
        let w = scene();
        for s in &w.map.spawns {
            assert!(!w.blocked(s.center, 0.32, 1.78));
            assert!(w.ray(s.center + Vec3::Y, -Vec3::Y, 1.04).is_some())
        }
    }
    #[test]
    fn sphere_path_preserves_clearance_at_walls_and_floor() {
        let w = scene();
        let p = Vec3::new(0., 1., 28.);
        assert_eq!(w.clip_sphere(p, p, 0.14), p);
        assert_eq!(w.clip_sphere(p, p - Vec3::Z, 0.14), p - Vec3::Z);
        let z = w.clip_sphere(p, p - 60. * Vec3::Z, 0.14);
        assert!((z.z - 7.04).abs() < 0.002, "{z:?}");
        let floor = w.clip_sphere(p, p - 3. * Vec3::Y + Vec3::X, 0.17);
        // Parry may conservatively stop a few millimetres above this
        // 61-by-67 metre apron. Penetration and lateral drift are not OK.
        assert!((0.16999..=0.174).contains(&floor.y), "{floor:?}");
        assert!((floor.x * 3. + floor.y - 1.).abs() < 1e-5);
        assert!(w.clip_sphere(p.with_y(0.01), p.with_y(-1.), 0.14).y > 0.);
    }
    #[test]
    fn long_sweep_and_trace() {
        let w = scene();
        let p = Vec3::new(0., 0., 28.);
        let c = w.sweep(p, 0.32, 1.78, Vec3::new(0., -0.01, -60.), 0.2);
        assert!(c.wall[1] && (c.feet.z - 7.22).abs() < 0.002);
        let h = w.ray(p + Vec3::Y, -Vec3::Z, 60.).unwrap();
        assert!((h.distance - 21.1).abs() < 0.001);
        assert!(h.normal.z > 0.99)
    }
}
