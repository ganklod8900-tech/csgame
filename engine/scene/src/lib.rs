//! Typed scene hierarchy for semantic maps. The visual mesh remains a Blender asset.
use anyhow::{Result, ensure};
use glam::Vec3;
use serde::{Deserialize, Serialize};
use std::path::Path;
use tide_nav::{NavMesh, Search};
use tide_physics::{Ladder, Light, Map, Site, Solid, Spawn, Surface, World};
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Kind {
    Solid,
    #[default]
    Spawn,
    Site,
    Light,
    Ladder,
    Target,
    Cover,
    Prop,
}
pub const KINDS: [Kind; 8] = [
    Kind::Spawn,
    Kind::Site,
    Kind::Solid,
    Kind::Light,
    Kind::Target,
    Kind::Ladder,
    Kind::Cover,
    Kind::Prop,
];
impl Kind {
    pub fn count(self, m: &Map) -> usize {
        match self {
            Self::Solid => m.solids.len(),
            Self::Spawn => m.spawns.len(),
            Self::Site => m.sites.len(),
            Self::Light => m.lights.len(),
            Self::Ladder => m.ladders.len(),
            Self::Target => m.targets.len(),
            Self::Cover => m.cover.len(),
            Self::Prop => m.props.len(),
        }
    }
    pub fn push(self, m: &mut Map, p: Vec3) -> Node {
        let node = Node(self, self.count(m));
        match self {
            Self::Solid => m.solids.push(Solid {
                center: p + Vec3::Y * 0.5,
                size: Vec3::ONE,
                surface: Surface::Stone,
            }),
            Self::Spawn => m.spawns.push(Spawn {
                center: p,
                yaw: 0.,
                side: 0,
            }),
            Self::Site => m.sites.push(Site {
                center: p,
                radius: 3.,
            }),
            Self::Light => m.lights.push(Light {
                center: p + Vec3::Y * 1.8,
                color: Vec3::ONE,
                radius: 4.,
            }),
            Self::Ladder => m.ladders.push(Ladder {
                center: p,
                height: 1.5,
            }),
            Self::Target => m.targets.push(p),
            Self::Cover => m.cover.push(p),
            Self::Prop => m.props.push(p),
        }
        node
    }
}
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct Node(pub Kind, pub usize);
impl Node {
    pub fn all(map: &Map) -> impl Iterator<Item = Self> + '_ {
        KINDS
            .into_iter()
            .flat_map(|kind| (0..kind.count(map)).map(move |i| Node(kind, i)))
    }
    pub fn position(self, map: &Map) -> Option<Vec3> {
        let i = self.1;
        Some(match self.0 {
            Kind::Solid => map.solids.get(i)?.center,
            Kind::Spawn => map.spawns.get(i)?.center,
            Kind::Site => map.sites.get(i)?.center,
            Kind::Light => map.lights.get(i)?.center,
            Kind::Ladder => map.ladders.get(i)?.center,
            Kind::Target => *map.targets.get(i)?,
            Kind::Cover => *map.cover.get(i)?,
            Kind::Prop => *map.props.get(i)?,
        })
    }
    pub fn edit(self, map: &mut Map) -> Option<&mut Vec3> {
        let i = self.1;
        Some(match self.0 {
            Kind::Solid => &mut map.solids.get_mut(i)?.center,
            Kind::Spawn => &mut map.spawns.get_mut(i)?.center,
            Kind::Site => &mut map.sites.get_mut(i)?.center,
            Kind::Light => &mut map.lights.get_mut(i)?.center,
            Kind::Ladder => &mut map.ladders.get_mut(i)?.center,
            Kind::Target => map.targets.get_mut(i)?,
            Kind::Cover => map.cover.get_mut(i)?,
            Kind::Prop => map.props.get_mut(i)?,
        })
    }
    pub fn delete(self, map: &mut Map) -> bool {
        let i = self.1;
        if i >= self.0.count(map) {
            return false;
        }
        match self.0 {
            Kind::Solid => {
                map.solids.remove(i);
            }
            Kind::Spawn => {
                map.spawns.remove(i);
            }
            Kind::Site => {
                map.sites.remove(i);
            }
            Kind::Light => {
                map.lights.remove(i);
            }
            Kind::Ladder => {
                map.ladders.remove(i);
            }
            Kind::Target => {
                map.targets.remove(i);
            }
            Kind::Cover => {
                map.cover.remove(i);
            }
            Kind::Prop => {
                map.props.remove(i);
            }
        }
        true
    }
}

pub struct Bake {
    pub nav: NavMesh,
    pub routes: usize,
}
impl Bake {
    pub fn checked(world: &World) -> Result<Self> {
        world.map.validate()?;
        let nav = NavMesh::bake(world);
        let mut scratch = Search::default();
        let mut routes = 0;
        for s in &world.map.spawns {
            ensure!(
                !world.blocked(s.center, 0.32, 1.78),
                "Spawn intersects geometry: {s:?}"
            );
            for site in &world.map.sites {
                let path = nav.route(
                    s.center,
                    site.center + Vec3::Z * (site.radius * 0.55),
                    &mut scratch,
                );
                ensure!(
                    path.last().is_some_and(|p| site.contains(*p)),
                    "Unreachable site: {s:?} {site:?}"
                );
                routes += 1;
            }
        }
        Ok(Self { nav, routes })
    }
    pub fn save(&self, path: &Path, world: &World) -> Result<()> {
        tide_core::atomic_save(path, &self.nav)?;
        let loaded = NavMesh::load(path, world)?;
        ensure!(
            loaded.cells().count() == self.nav.cells().count(),
            "navigation verification failed"
        );
        Ok(())
    }
}
