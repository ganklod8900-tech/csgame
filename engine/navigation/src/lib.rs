//! Walkable quad mesh, rasterized from authored collision volumes. Adjacent cells
//! connect only after swept headroom and diagonal corner rejection.
use anyhow::{Result, ensure};
use glam::Vec3;
use rayon::prelude::*;
use serde::{Deserialize, Serialize};
use std::{cmp::Reverse, collections::BinaryHeap, path::Path};
use tide_physics::World;
pub const SPACING: f32 = 0.5;
const BLOCK: i16 = i16::MIN;
const DIRS: [(i32, i32); 8] = [
    (1, 0),
    (0, 1),
    (-1, 0),
    (0, -1),
    (1, 1),
    (-1, 1),
    (-1, -1),
    (1, -1),
];
#[derive(Serialize, Deserialize, Debug)]
pub struct NavMesh {
    width: usize,
    depth: usize,
    heights: Vec<i16>,
    edges: Vec<u8>,
    signature: u32,
}
fn signature(w: &World) -> u32 {
    serde_json::to_vec(&w.map.solids)
        .unwrap_or_default()
        .iter()
        .fold(0x13a2du32, |h, &b| h.rotate_left(7) ^ b as u32)
}
impl NavMesh {
    pub fn bake(w: &World) -> Self {
        let width = (w.map.bounds[0] * 2. / SPACING) as usize;
        let depth = (w.map.bounds[1] * 2. / SPACING) as usize;
        let mut nav = Self {
            width,
            depth,
            heights: vec![],
            edges: vec![],
            signature: signature(w),
        };
        nav.heights = (0..width * depth)
            .into_par_iter()
            .map(|i| {
                let p = nav.point(i, 0.);
                let Some(h) = w.ray(p.with_y(2.65), -Vec3::Y, 3.) else {
                    return BLOCK;
                };
                if h.normal.y < 0.98 || h.point.y > 1.61 {
                    return BLOCK;
                }
                // Max floor under a footprint. Accounts for stair nosings without
                // connecting to a tall neighbouring wall.
                let mut top = h.point.y;
                for x in [-0.36, 0.36] {
                    for z in [-0.36, 0.36] {
                        if let Some(q) = w.ray(p + Vec3::new(x, 2.65, z), -Vec3::Y, 3.) {
                            top = top.max(q.point.y)
                        }
                    }
                }
                if top - h.point.y > 0.385 || w.blocked(p.with_y(top), 0.37, 1.81) {
                    return BLOCK;
                }
                (top * 100.).round() as i16
            })
            .collect();
        nav.edges = (0..width * depth)
            .into_par_iter()
            .map(|i| {
                let mut mask = 0u8;
                if nav.heights[i] == BLOCK {
                    return mask;
                }
                for d in 0..8 {
                    let Some(j) = nav.adjacent(i, d) else {
                        continue;
                    };
                    if nav.heights[j] == BLOCK || nav.heights[i].abs_diff(nav.heights[j]) > 37 {
                        continue;
                    }
                    if d >= 4
                        && ((mask & (1 << (d - 4))) == 0 || (mask & (1 << ((d - 3) % 4))) == 0)
                    {
                        continue;
                    }
                    let p = (nav.vertex(i) + nav.vertex(j)) * 0.5;
                    if w.blocked(p.with_y(nav.vertex(i).y.max(nav.vertex(j).y)), 0.34, 1.78) {
                        continue;
                    }
                    mask |= 1 << d;
                }
                mask
            })
            .collect();
        nav
    }
    pub fn save(&self, path: impl AsRef<Path>) -> Result<()> {
        tide_core::atomic_write(path.as_ref(), &serde_json::to_vec(self)?)
    }
    pub fn load(path: impl AsRef<Path>, w: &World) -> Result<Self> {
        let n: Self = serde_json::from_slice(&std::fs::read(path)?)?;
        ensure!(
            n.signature == signature(w)
                && n.width > 2
                && n.depth > 2
                && n.width.checked_mul(n.depth) == Some(n.edges.len())
                && n.heights.len() == n.edges.len(),
            "Navigation data stale"
        );
        Ok(n)
    }
    fn adjacent(&self, index: usize, d: usize) -> Option<usize> {
        let x = (index % self.width) as i32 + DIRS[d].0;
        let y = (index / self.width) as i32 + DIRS[d].1;
        (x >= 0 && y >= 0 && x < self.width as i32 && y < self.depth as i32)
            .then(|| y as usize * self.width + x as usize)
    }
    fn point(&self, id: usize, y: f32) -> Vec3 {
        Vec3::new(
            ((id % self.width) as f32 + 0.5 - self.width as f32 * 0.5) * SPACING,
            y,
            ((id / self.width) as f32 + 0.5 - self.depth as f32 * 0.5) * SPACING,
        )
    }
    fn vertex(&self, id: usize) -> Vec3 {
        self.point(id, self.heights[id] as f32 / 100.)
    }
    pub fn cells(&self) -> impl Iterator<Item = Vec3> + '_ {
        self.edges
            .iter()
            .enumerate()
            .filter(|(_, mask)| **mask != 0)
            .map(|(i, _)| self.vertex(i))
    }
    fn closest(&self, p: Vec3) -> Option<usize> {
        let col = (p.x / SPACING + self.width as f32 * 0.5).floor() as i32;
        let row = (p.z / SPACING + self.depth as f32 * 0.5).floor() as i32;
        let mut best = f32::INFINITY;
        let mut found = None;
        for radius in [1i32, 5, 16] {
            for y in (row - radius).max(0)..=(row + radius).min(self.depth as i32 - 1) {
                for x in (col - radius).max(0)..=(col + radius).min(self.width as i32 - 1) {
                    let i = y as usize * self.width + x as usize;
                    if self.edges[i] == 0 {
                        continue;
                    }
                    let dist = self.vertex(i).distance_squared(p);
                    if dist < best {
                        best = dist;
                        found = Some(i)
                    }
                }
            }
            if found.is_some() {
                break;
            }
        }
        found
    }
    pub fn route(&self, from: Vec3, to: Vec3, work: &mut Search) -> Vec<Vec3> {
        let (Some(start), Some(goal)) = (self.closest(from), self.closest(to)) else {
            return vec![];
        };
        work.open.clear();
        work.distance.clear();
        work.distance.resize(self.edges.len(), u32::MAX);
        work.parent.resize(self.edges.len(), 0);
        work.distance[start] = 0;
        work.open.push(Reverse((0u32, 0u32, start)));
        let heuristic = |i: usize| {
            let a = (i % self.width).abs_diff(goal % self.width);
            let b = (i / self.width).abs_diff(goal / self.width);
            (a.max(b) * 10 + a.min(b) * 4) as u32
        };
        while let Some(Reverse((_, cost, id))) = work.open.pop() {
            if id == goal {
                let mut path = vec![];
                let mut i = id;
                let mut last = isize::MAX;
                while i != start {
                    let prev = work.parent[i];
                    let direction = i as isize - prev as isize;
                    if direction != last {
                        path.push(self.vertex(i));
                        last = direction
                    }
                    i = prev;
                }
                if path.is_empty() {
                    path.push(self.vertex(start))
                }
                path.reverse();
                return path;
            }
            if work.distance[id] < cost {
                continue;
            }
            for d in 0..8 {
                if self.edges[id] & (1 << d) == 0 {
                    continue;
                }
                let Some(next) = self.adjacent(id, d) else {
                    continue;
                };
                let new = cost + if d < 4 { 10 } else { 14 };
                if new < work.distance[next] {
                    work.distance[next] = new;
                    work.parent[next] = id;
                    work.open.push(Reverse((new + heuristic(next), new, next)));
                }
            }
        }
        vec![]
    }
}
#[derive(Default)]
pub struct Search {
    distance: Vec<u32>,
    parent: Vec<usize>,
    open: BinaryHeap<Reverse<(u32, u32, usize)>>,
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn all_approaches() {
        let w = World::new(tide_physics::Map::load("../../assets/maps/caldera.json").unwrap());
        let n = NavMesh::bake(&w);
        let mut work = Search::default();
        for s in &w.map.spawns {
            for zone in &w.map.sites {
                let path = n.route(s.center, zone.center + Vec3::Z * 2.5, &mut work);
                assert!(
                    path.last().is_some_and(|p| zone.contains(*p)),
                    "{:?} {:?}",
                    s,
                    zone
                );
            }
        }
    }
}
