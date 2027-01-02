//! Game state independent of rendering, audio, transport and wall clock.
pub mod arena;
pub mod callouts;
pub mod practice;
pub mod replay;
mod spawns;
mod validation;
mod venue;
pub use venue::Venue;
pub mod wire;
use anyhow::{Result, ensure};
use bw_movement::{Body, Motion};
use bw_weapons::{Catalog, Fire, Hitboxes, Kind, Kit, Target, Trigger, Zone};
use glam::Vec3;
use serde::{Deserialize, Serialize};
use std::path::Path;
use tide_core::Look;
use tide_physics::{Map, Surface, World};

pub struct Level {
    pub venue: Venue,
    pub world: World,
    pub catalog: Catalog,
    pub boxes: Hitboxes,
}
impl Level {
    pub fn load(root: &Path) -> Result<Self> {
        Self::load_at(root, Venue::default())
    }
    pub fn load_at(root: &Path, venue: Venue) -> Result<Self> {
        Self::from_data_at(
            venue,
            Map::load(venue.file(root, "json"))?,
            Catalog::load(root)?,
            Hitboxes::load(root)?,
        )
    }
    pub fn from_data(map: Map, catalog: Catalog, boxes: Hitboxes) -> Result<Self> {
        Self::from_data_at(Venue::default(), map, catalog, boxes)
    }
    pub fn from_data_at(venue: Venue, map: Map, catalog: Catalog, boxes: Hitboxes) -> Result<Self> {
        map.validate()?;
        boxes.validate()?;
        ensure!(
            catalog.0.len() == Kind::ALL.len(),
            "Wrong number of weapons"
        );
        for (i, spec) in catalog.0.iter().enumerate() {
            spec.validate()?;
            ensure!(spec.kind.index() == i, "Wrong weapon ID");
        }
        ensure!(
            map.sites.len() == 2
                && (0..2).all(|side| map.spawns.iter().filter(|s| s.side == side).count() >= 5),
            "An arena requires two sites and five spawns per team"
        );
        ensure!(map.props.len() <= 32, "Prop mask overflow");
        Ok(Self {
            venue,
            world: World::new(map),
            catalog,
            boxes,
        })
    }
    pub fn spawn(&self, side: u8, order: usize) -> (Body, Look) {
        let sp = self
            .world
            .map
            .spawns
            .iter()
            .filter(|s| s.side == side)
            .nth(order % 5)
            .unwrap();
        (
            Body::at(
                self.world
                    .sweep(sp.center, bw_movement::RADIUS, 1.78, -Vec3::Y * 0.25, 0.)
                    .feet,
            ),
            Look {
                yaw: sp.yaw,
                pitch: 0.,
            },
        )
    }
}
#[derive(Default, Clone, Copy, Debug, Serialize, Deserialize)]
pub struct Command {
    pub seq: u32,
    pub look: Look,
    pub motion: Motion,
    pub trigger: Trigger,
    pub interact: bool,
}
impl Command {
    pub fn valid(self) -> bool {
        self.look.valid() && self.motion.valid() && self.trigger.select <= 4
    }
    pub fn idle(look: Look) -> Self {
        Self {
            look,
            ..Self::default()
        }
    }
}
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Player {
    pub id: u8,
    pub side: u8,
    pub name: String,
    pub bot: bool,
    pub body: Body,
    pub look: Look,
    pub kit: Kit,
    pub hp: u8,
    pub armor: u8,
    pub credits: u16,
    pub kills: u16,
    pub deaths: u16,
    pub points: u16,
    pub dead_time: f32,
    pub footstep: f32,
    pub hurt: f32,
    pub tool: bool,
}
impl Player {
    pub fn new(level: &Level, id: u8, side: u8, training: bool) -> Self {
        let (body, look) = level.spawn(side, id as usize % 5);
        Self {
            id,
            side,
            name: format!("Operator {id}"),
            bot: false,
            body,
            look,
            kit: Kit::new(&level.catalog, training),
            hp: 100,
            armor: if training { 100 } else { 0 },
            credits: if training { 16000 } else { 900 },
            kills: 0,
            deaths: 0,
            points: 0,
            dead_time: 0.,
            footstep: 0.,
            hurt: 0.,
            tool: false,
        }
    }
    pub fn alive(&self) -> bool {
        self.hp != 0
    }
    pub fn target(&self) -> Target {
        Target {
            id: self.id,
            feet: self.body.feet,
            crouch: self.body.crouched,
        }
    }
    pub fn simulate(&mut self, l: &Level, input: Command, dt: f32, seed: u32) -> Option<Fire> {
        self.simulate_scaled(l, input, dt, seed, 1.)
    }
    pub fn simulate_scaled(
        &mut self,
        l: &Level,
        input: Command,
        dt: f32,
        seed: u32,
        scale: f32,
    ) -> Option<Fire> {
        if !self.alive() || !input.valid() {
            return None;
        }
        self.look = input.look;
        self.hurt = (self.hurt - dt).max(0.);
        self.body.advance(
            &l.world,
            input.motion,
            self.look,
            self.kit.speed(&l.catalog) * scale,
            dt,
        );
        let speed = self.body.velocity.with_y(0.).length();
        if self.body.grounded && !input.motion.walk && !self.body.crouched && speed > 1.45 {
            self.footstep += speed * dt
        }
        self.kit.step(
            &l.catalog,
            input.trigger,
            self.look,
            speed,
            !self.body.grounded,
            self.body.crouched,
            dt,
            seed,
        )
    }
}
#[derive(Clone, Copy, Debug, Serialize, Deserialize)]
pub enum Event {
    Shot {
        source: u8,
        kind: Kind,
        pos: Vec3,
        dir: Vec3,
    },
    Impact {
        source: u8,
        point: Vec3,
        normal: Vec3,
        surface: Surface,
    },
    Hit {
        source: u8,
        victim: u8,
        zone: Zone,
        damage: u16,
        kill: bool,
    },
    Kill {
        source: u8,
        victim: u8,
        kind: Kind,
        head: bool,
    },
    Step {
        source: u8,
        pos: Vec3,
        surface: Surface,
    },
    Reload {
        source: u8,
        pos: Vec3,
    },
    Burst {
        pos: Vec3,
        smoke: bool,
    },
    Break {
        pos: Vec3,
    },
    Plant {
        pos: Vec3,
    },
    Defuse {
        pos: Vec3,
    },
}
#[derive(Clone, Copy, Debug, Serialize, Deserialize)]
pub struct Projectile {
    pub pos: Vec3,
    pub vel: Vec3,
    pub owner: u8,
    pub kind: Kind,
    pub age: f32,
}
impl Projectile {
    pub fn launch(owner: u8, kind: Kind, look: Look, origin: Vec3) -> Self {
        Self {
            pos: origin,
            vel: look.forward() * 15.2 + Vec3::Y * 2.8,
            kind,
            age: 0.,
            owner,
        }
    }
    /// One tick of the in-game object, with no access to player state.
    /// Returns false on the tick when the effect opens.
    pub fn advance(&mut self, w: &World, dt: f32) -> bool {
        self.age += dt;
        self.vel.y -= 13.5 * dt;
        let delta = self.vel * dt;
        if delta.length_squared() > 1e-10 {
            if let Some(h) = w.ray(self.pos, delta.normalize(), delta.length() + 0.055) {
                self.pos = h.point + h.normal * 0.059;
                self.vel = (self.vel - 1.67 * h.normal * self.vel.dot(h.normal)) * 0.69;
            } else {
                self.pos += delta
            }
        }
        self.age < 1.65
    }
}
#[derive(Clone, Copy, Debug, Serialize, Deserialize)]
pub struct Cloud {
    pub pos: Vec3,
    pub age: f32,
}
impl Cloud {
    pub const LIFETIME: f32 = 13.;
    pub const MAX_RADIUS: f32 = 3.54;

    pub fn open(landing: Vec3) -> Self {
        Self {
            pos: landing + Vec3::Y,
            age: 0.,
        }
    }

    pub fn radius(self) -> f32 {
        Self::MAX_RADIUS
            * (self.age * 2.15).min(1.)
            * ((Self::LIFETIME - self.age) * 0.56).clamp(0., 1.)
    }
    pub fn blocks(self, a: Vec3, b: Vec3) -> bool {
        let d = b - a;
        let t = ((self.pos - a).dot(d) / d.length_squared().max(0.001)).clamp(0., 1.);
        (a + d * t).distance(self.pos) < self.radius() * 0.91
    }
}
#[derive(Clone, Default, Debug, Serialize, Deserialize)]
pub struct Objects {
    pub broken: u32,
    pub flying: Vec<Projectile>,
    pub smoke: Vec<Cloud>,
}
impl Objects {
    pub fn throw(&mut self, owner: u8, fire: Fire, origin: Vec3) {
        self.flying
            .push(Projectile::launch(owner, fire.kind, fire.look, origin));
    }
    pub fn step(
        &mut self,
        w: &World,
        dt: f32,
        events: &mut Vec<Event>,
        mut explosion: impl FnMut(Projectile),
    ) {
        self.smoke.retain_mut(|c| {
            c.age += dt;
            c.age < Cloud::LIFETIME
        });
        self.flying.retain_mut(|g| {
            if g.advance(w, dt) {
                return true;
            }
            let smoke = g.kind == Kind::Smoke;
            events.push(Event::Burst { pos: g.pos, smoke });
            if smoke {
                if self.smoke.len() == 8 {
                    self.smoke.remove(0);
                }
                self.smoke.push(Cloud::open(g.pos));
            } else {
                explosion(*g)
            }
            false
        });
    }
    #[allow(clippy::too_many_arguments)] // Range and match use different damage sinks.
    pub fn shoot(
        &mut self,
        l: &Level,
        source: u8,
        fire: Fire,
        origin: Vec3,
        targets: &[Target],
        events: &mut Vec<Event>,
        mut damage: impl FnMut(u8, Zone, u16),
    ) {
        let spec = &l.catalog[fire.kind];
        events.push(Event::Shot {
            source,
            kind: fire.kind,
            pos: origin,
            dir: fire.look.forward(),
        });
        if fire.kind.grenade() {
            self.throw(source, fire, origin);
            return;
        }
        for pellet in 0..spec.pellets {
            let dir = fire.direction(pellet);
            let hit = bw_weapons::hit(&l.world, spec, &l.boxes, origin, dir, targets);
            let max = hit.map_or(spec.range, |h| h.point.distance(origin));
            let prop = l
                .world
                .map
                .props
                .iter()
                .enumerate()
                .filter(|(i, _)| self.broken & (1 << i) == 0)
                .filter_map(|(i, &p)| {
                    let (t, _) = bw_weapons::slab(
                        origin,
                        dir,
                        p + Vec3::Y * 0.46,
                        Vec3::new(0.29, 0.46, 0.29),
                    )?;
                    (t < max).then_some((i, p, t))
                })
                .min_by(|a, b| a.2.total_cmp(&b.2));
            if let Some((i, pos, _)) = prop {
                self.broken |= 1 << i;
                events.push(Event::Break { pos });
                continue;
            }
            let Some(h) = hit else { continue };
            if let Some((id, zone)) = h.subject {
                damage(id, zone, h.damage)
            } else {
                events.push(Event::Impact {
                    source,
                    point: h.point,
                    normal: h.normal,
                    surface: h.surface,
                })
            }
        }
    }
}
pub struct Range {
    pub player: Player,
    pub targets: Vec<(u16, f32)>,
    stands: Vec<Vec3>,
    firing_line: Vec3,
    pub objects: Objects,
    pub events: Vec<Event>,
    pub shots: u32,
    pub hits: u32,
    pub kills: u32,
    active: Vec<Target>,
    injuries: Vec<(u8, Zone, u16)>,
}
impl Range {
    pub fn new(l: &Level) -> Self {
        Self {
            player: Player::new(l, 0, 0, true),
            targets: vec![(100, 0.); l.world.map.targets.len()],
            stands: Self::place_stands(&l.world),
            firing_line: l.spawn(0, 0).0.feet,
            objects: Default::default(),
            events: vec![],
            shots: 0,
            hits: 0,
            kills: 0,
            active: Vec::with_capacity(l.world.map.targets.len()),
            injuries: Vec::with_capacity(16),
        }
    }
    // Keep the serialized map and the content IDs of recordings intact.
    // A legacy marker can be embedded in a corner. Relocate only blocked
    // stands on the same floor, once when starting the range.
    fn place_stands(world: &World) -> Vec<Vec3> {
        let mut stands = world.map.targets.clone();
        for (i, &marker) in world.map.targets.iter().enumerate() {
            if !world.blocked(marker, 0.36, 1.8) {
                continue;
            }
            'search: for step in 1..=8 {
                for (dx, dz) in [
                    (1, 0),
                    (-1, 0),
                    (0, 1),
                    (0, -1),
                    (1, 1),
                    (1, -1),
                    (-1, 1),
                    (-1, -1),
                ] {
                    let p = marker + Vec3::new(dx as f32, 0., dz as f32) * (step as f32 * 0.25);
                    if world.blocked(p, 0.36, 1.8)
                        || stands
                            .iter()
                            .enumerate()
                            .any(|(j, t)| i != j && t.distance(p) <= 0.8)
                        || world.map.props.iter().any(|t| t.distance(p) <= 0.8)
                    {
                        continue;
                    }
                    if let Some(hit) = world.ray(p + Vec3::Y * 0.10, Vec3::NEG_Y, 0.11)
                        && (hit.point.y - marker.y).abs() < 0.01
                        && !world.blocked(hit.point, 0.36, 1.8)
                    {
                        stands[i] = hit.point;
                        break 'search;
                    }
                }
            }
        }
        stands
    }
    pub fn stand(&self, index: usize) -> Vec3 {
        self.stands[index]
    }
    /// Face the firing line, not the moving player. Target geometry is +Z forward.
    pub fn stand_yaw(&self, index: usize) -> f32 {
        let v = self.firing_line - self.stands[index];
        v.x.atan2(v.z)
    }
    pub fn equip(&mut self, l: &Level, kind: Kind) {
        self.player.kit.give(&l.catalog[kind]);
        self.player.kit.switch(kind.slot() as u8);
        self.player.kit.reload = 0.;
        self.player.kit.draw = 0.31;
        self.player.kit.since_fire = 10.;
    }
    pub fn step(&mut self, l: &Level, input: Command, dt: f32) {
        self.active.clear();
        self.active.extend(
            self.targets
                .iter_mut()
                .enumerate()
                .filter_map(|(i, (hp, timer))| {
                    if *hp == 0 {
                        *timer -= dt;
                        if *timer <= 0. { *hp = 100 } else { return None }
                    }
                    Some(Target {
                        id: i as u8,
                        feet: self.stands[i],
                        crouch: false,
                    })
                }),
        );
        self.simulate(l, input, dt);
    }
    fn simulate(&mut self, l: &Level, input: Command, dt: f32) {
        let active = self.active.as_slice();
        let injuries = &mut self.injuries;
        injuries.clear();
        let before = self.player.kit;
        let shot = self.player.simulate(l, input, dt, input.seq);
        if let Some(fire) = shot {
            self.shots += 1;
            self.objects.shoot(
                l,
                0,
                fire,
                self.player.body.eye(),
                active,
                &mut self.events,
                |id, z, d| injuries.push((id, z, d)),
            );
        }
        if self.player.kit.reload > before.reload {
            self.events.push(Event::Reload {
                source: 0,
                pos: self.player.body.eye(),
            })
        }
        if self.player.footstep > 1.83 {
            self.player.footstep -= 1.83;
            self.events.push(Event::Step {
                source: 0,
                pos: self.player.body.feet,
                surface: self.player.body.surface,
            })
        }
        self.objects.step(&l.world, dt, &mut self.events, |g| {
            for t in active {
                let pos = t.feet + Vec3::Y;
                if g.pos.distance(pos) < 5. && l.world.clear(g.pos, pos) {
                    injuries.push((t.id, Zone::Body, 100))
                }
            }
        });
        for &(id, zone, amount) in injuries.iter() {
            let (hp, timer) = &mut self.targets[id as usize];
            if *hp == 0 {
                continue;
            }
            *hp = hp.saturating_sub(amount);
            self.hits += 1;
            if *hp == 0 {
                self.kills += 1;
                *timer = 2.
            }
            self.events.push(Event::Hit {
                source: 0,
                victim: id,
                zone,
                damage: amount,
                kill: *hp == 0,
            });
        }
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn legacy_range_stand_keeps_collision_and_drawing_in_sync() {
        let l = Level::load(Path::new("../../assets")).unwrap();
        let id = wire::content_id(&l);
        let mut r = Range::new(&l);
        r.step(&l, Command::default(), 1. / 64.);
        assert_eq!(wire::content_id(&l), id);
        assert_eq!(&r.stands[..8], &l.world.map.targets[..8]);
        assert!(r.stand(8).distance(Vec3::new(-11., 0., -4.)) < 0.001);
        assert_eq!(r.active.len(), r.targets.len());
        for t in &r.active {
            assert_eq!(t.feet, r.stand(t.id as usize));
            assert!(!l.world.blocked(t.feet, 0.36, 1.8));
            assert!(
                l.world
                    .ray(t.feet + Vec3::Y * 0.1, Vec3::NEG_Y, 0.11)
                    .is_some()
            );
        }
        r.player.body = Body::at(Vec3::new(-11., 0., -7.));
        let mut shot = Command::idle(Look {
            yaw: std::f32::consts::PI,
            pitch: 0.,
        });
        shot.trigger.fire = true;
        r.step(&l, shot, 1. / 64.);
        assert_eq!(r.targets[8].0, 0);
        assert_eq!(r.kills, 1);
    }

    #[test]
    fn range_cycle() {
        let l = Level::load(Path::new("../../assets")).unwrap();
        let mut r = Range::new(&l);
        r.step(
            &l,
            Command {
                trigger: Trigger {
                    fire: true,
                    ..Default::default()
                },
                ..Default::default()
            },
            1. / 64.,
        );
        assert_eq!((r.kills, r.shots, r.player.kit.gun().ammo), (1, 1, 27));
        for _ in 0..130 {
            r.step(&l, Command::default(), 1. / 64.)
        }
        assert_eq!(r.targets[0].0, 100)
    }
}
