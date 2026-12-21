//! Data-driven equipment definitions, shared by simulation and presentation.
use serde::{Deserialize, Serialize};
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[repr(u8)]
pub enum Kind {
    #[default]
    Rifle,
    Pistol,
    Marksman,
    Smg,
    Shotgun,
    Blade,
    Smoke,
    Frag,
}
impl Kind {
    pub const ALL: [Self; 8] = [
        Self::Rifle,
        Self::Pistol,
        Self::Marksman,
        Self::Smg,
        Self::Shotgun,
        Self::Blade,
        Self::Smoke,
        Self::Frag,
    ];
    pub fn index(self) -> usize {
        self as usize
    }
    pub fn slot(self) -> usize {
        match self {
            Self::Pistol => 1,
            Self::Blade => 2,
            Self::Smoke | Self::Frag => 3,
            _ => 0,
        }
    }
    pub fn grenade(self) -> bool {
        matches!(self, Self::Smoke | Self::Frag)
    }
}
use anyhow::{Context, Result, ensure};
use glam::{Vec2, Vec3};
use std::{ops::Index, path::Path};
use tide_core::Look;
use tide_physics::{Surface, World};
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Spec {
    pub kind: Kind,
    pub name: String,
    pub model: String,
    pub price: u16,
    pub damage: u16,
    pub clip: u8,
    pub reserve: u16,
    pub period: f32,
    pub pellets: u8,
    pub full_auto: bool,
    pub reload_time: f32,
    pub empty_time: f32,
    pub speed: f32,
    pub spread: f32,
    pub move_spread: f32,
    pub range: f32,
    pub penetration: f32,
    pub pattern: Vec<Vec2>,
}
impl Spec {
    pub fn validate(&self) -> Result<()> {
        ensure!(
            !self.name.is_empty()
                && self
                    .model
                    .bytes()
                    .all(|b| b.is_ascii_alphanumeric() || b == b'_')
                && !self.model.is_empty(),
            "Invalid item name"
        );
        ensure!(
            (0.025..=4.).contains(&self.period)
                && (1..=16).contains(&self.pellets)
                && self.clip > 0,
            "Invalid rate"
        );
        ensure!(
            (1.5..=9.).contains(&self.speed)
                && (0.1..=10.).contains(&self.reload_time)
                && (0.1..=10.).contains(&self.empty_time),
            "Invalid timing"
        );
        ensure!(
            (0.1..=256.).contains(&self.range)
                && self.damage <= 250
                && self.spread >= 0.
                && self.move_spread >= 0.,
            "Invalid damage or range"
        );
        ensure!(
            !self.pattern.is_empty()
                && self
                    .pattern
                    .iter()
                    .all(|d| d.is_finite() && d.length() <= 10.),
            "Invalid pattern"
        );
        Ok(())
    }
}
#[derive(Clone, Debug)]
pub struct Catalog(pub Vec<Spec>);
impl Catalog {
    pub const FILES: [&str; 8] = [
        "rift", "aster", "kestrel", "flux", "quarry", "fin", "mist", "pulse",
    ];
    pub fn load(root: &Path) -> Result<Self> {
        let mut all = Vec::new();
        for (id, name) in Self::FILES.iter().enumerate() {
            let p = root.join(format!("config/weapons/{name}.json"));
            let spec: Spec = serde_json::from_slice(
                &std::fs::read(&p).with_context(|| p.display().to_string())?,
            )?;
            spec.validate()?;
            ensure!(id == spec.kind.index(), "Item ID mismatch");
            all.push(spec)
        }
        Ok(Self(all))
    }
}
impl Index<Kind> for Catalog {
    type Output = Spec;
    fn index(&self, i: Kind) -> &Spec {
        &self.0[i.index()]
    }
}
#[derive(Clone, Copy, Debug, Default, Serialize, Deserialize, PartialEq)]
pub struct Gun {
    pub kind: Kind,
    pub ammo: u8,
    pub reserve: u16,
}
impl Gun {
    pub fn full(spec: &Spec) -> Self {
        Self {
            kind: spec.kind,
            ammo: spec.clip,
            reserve: spec.reserve,
        }
    }
}
#[derive(Clone, Copy, Debug, Serialize, Deserialize, PartialEq)]
pub struct Kit {
    pub slots: [Option<Gun>; 4],
    pub slot: u8,
    pub cooldown: f32,
    pub reload: f32,
    pub draw: f32,
    pub recoil: Vec2,
    pub burst: u8,
    pub held: bool,
    pub since_fire: f32,
    pub shots: u16,
    pub zoom: bool,
}
#[derive(Default, Debug, Clone, Copy, Serialize, Deserialize)]
pub struct Trigger {
    pub fire: bool,
    pub reload: bool,
    pub zoom: bool,
    pub select: u8,
}
#[derive(Debug, Clone, Copy)]
pub struct Fire {
    pub look: Look,
    pub kind: Kind,
    pub accuracy: f32,
    pub seed: u32,
}
impl Fire {
    pub fn direction(&self, pellet: u8) -> Vec3 {
        let mut seed = self
            .seed
            .wrapping_add((pellet as u32).wrapping_mul(2246822519));
        let mut rand = || {
            seed ^= seed << 13;
            seed ^= seed >> 17;
            seed ^= seed << 5;
            seed as f32 / u32::MAX as f32
        };
        let angle = rand() * std::f32::consts::TAU;
        let radius = rand().sqrt() * self.accuracy;
        self.look.rotation()
            * Vec3::new(angle.cos() * radius, angle.sin() * radius, -1.).normalize()
    }
}
impl Kit {
    pub fn new(c: &Catalog, training: bool) -> Self {
        let mut kit = Self {
            slots: [None; 4],
            slot: 1,
            cooldown: 0.,
            reload: 0.,
            draw: 0.,
            recoil: Vec2::ZERO,
            burst: 0,
            held: false,
            since_fire: 5.,
            shots: 0,
            zoom: false,
        };
        kit.give(&c[Kind::Pistol]);
        kit.give(&c[Kind::Blade]);
        if training {
            kit.give(&c[Kind::Rifle]);
            kit.give(&c[Kind::Smoke]);
            kit.slot = 0
        }
        kit
    }
    pub fn give(&mut self, spec: &Spec) {
        self.slots[spec.kind.slot()] = Some(Gun::full(spec))
    }
    pub fn gun(self) -> Gun {
        self.slots[self.slot as usize].expect("active equipment")
    }
    pub fn kind(self) -> Kind {
        self.gun().kind
    }
    pub fn switch(&mut self, slot: u8) {
        if self.slot == slot || slot > 3 || self.slots[slot as usize].is_none() {
            return;
        }
        self.slot = slot;
        self.reload = 0.;
        self.recoil = Vec2::ZERO;
        self.zoom = false;
        self.draw = 0.31;
        self.burst = 0;
        self.since_fire = 5.;
    }
    pub fn reload_length(&self, s: &Spec) -> f32 {
        if self.gun().ammo == 0 {
            s.empty_time
        } else {
            s.reload_time
        }
    }
    pub fn speed(&self, c: &Catalog) -> f32 {
        c[self.kind()].speed * if self.zoom { 0.73 } else { 1. }
    }
    pub fn aim(&self, look: Look) -> Look {
        Look {
            pitch: look.pitch + self.recoil.y,
            yaw: look.yaw + self.recoil.x,
        }
    }
    /// Radius on the view plane at z = -1, before sampling the projectile.
    /// The reticle may display this value but cannot choose the shot direction.
    pub fn dispersion(&self, c: &Catalog, speed: f32, air: bool, crouch: bool) -> f32 {
        let kind = self.kind();
        let data = &c[kind];
        let movement = (speed / data.speed).clamp(0., 1.);
        (data.spread
            + movement * data.move_spread
            + if air { 0.095 } else { 0. }
            + 0.00115 * self.burst.min(12) as f32)
            * if crouch { 0.72 } else { 1. }
            * if self.zoom {
                if kind == Kind::Marksman { 0.13 } else { 0.66 }
            } else {
                1.
            }
    }
    #[allow(clippy::too_many_arguments)]
    pub fn step(
        &mut self,
        c: &Catalog,
        input: Trigger,
        look: Look,
        speed: f32,
        air: bool,
        crouch: bool,
        dt: f32,
        seed: u32,
    ) -> Option<Fire> {
        self.cooldown = (self.cooldown - dt).max(0.);
        self.draw = (self.draw - dt).max(0.);
        self.since_fire = (self.since_fire + dt).min(10.);
        if self.since_fire > 0.11 {
            self.recoil *= (-12. * dt).exp()
        }
        if self.since_fire > 0.28 {
            self.burst = 0
        }
        if input.select > 0 {
            self.switch(input.select - 1)
        }
        let gun = self.gun();
        let kind = gun.kind;
        let data = &c[kind];
        self.zoom = input.zoom
            && !kind.grenade()
            && kind != Kind::Blade
            && self.draw <= 0.
            && self.reload <= 0.;
        let rising = input.fire && !self.held;
        self.held = input.fire;
        if self.draw > 0. {
            return None;
        }
        if self.reload > 0. {
            self.reload = (self.reload - dt).max(0.);
            if self.reload == 0. {
                let gun = self.slots[self.slot as usize].as_mut().unwrap();
                let load = gun.reserve.min(data.clip.saturating_sub(gun.ammo) as u16);
                gun.ammo += load as u8;
                gun.reserve -= load;
            }
            return None;
        }
        if gun.ammo == 0 && kind.grenade() && self.cooldown <= 0. {
            self.switch(if self.slots[0].is_some() { 0 } else { 1 });
            self.slots[3] = None;
            return None;
        }
        if (input.reload || gun.ammo == 0)
            && gun.ammo < data.clip
            && gun.reserve > 0
            && self.cooldown <= 0.
        {
            self.reload = self.reload_length(data);
            self.zoom = false;
            self.burst = 0;
            return None;
        }
        if self.cooldown > 0. || gun.ammo == 0 || !(rising || input.fire && data.full_auto) {
            return None;
        }
        let dir = self.aim(look);
        let spread = self.dispersion(c, speed, air, crouch);
        let kick = data.pattern[self.burst as usize % data.pattern.len()];
        self.recoil += kick
            * (std::f32::consts::PI / 180.)
            * if crouch { 0.79 } else { 1. }
            * if self.zoom { 0.78 } else { 1. };
        self.recoil = self.recoil.clamp(Vec2::splat(-0.17), Vec2::splat(0.19));
        self.cooldown = data.period;
        self.since_fire = 0.;
        self.shots = self.shots.wrapping_add(1);
        self.burst = self.burst.saturating_add(1);
        if kind != Kind::Blade {
            self.slots[self.slot as usize].as_mut().unwrap().ammo -= 1;
        }
        Some(Fire {
            kind,
            look: dir,
            accuracy: spread,
            seed: seed ^ ((self.shots as u32).wrapping_mul(2654435761)),
        })
    }
}

#[derive(Clone, Copy, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub enum Zone {
    Head,
    Body,
    Legs,
}
#[derive(Clone, Copy, Debug, Serialize, Deserialize)]
pub struct Hitboxes {
    pub head: Vec3,
    pub body: Vec3,
    pub legs: Vec3,
    pub height: [f32; 3],
    pub multipliers: [f32; 3],
}
impl Default for Hitboxes {
    fn default() -> Self {
        serde_json::from_str(include_str!("../../../assets/config/hitboxes.json"))
            .expect("shipped hitboxes")
    }
}
impl Hitboxes {
    pub fn load(root: &Path) -> Result<Self> {
        let boxes: Self =
            serde_json::from_slice(&std::fs::read(root.join("config/hitboxes.json"))?)?;
        boxes.validate()?;
        Ok(boxes)
    }
    pub fn validate(&self) -> Result<()> {
        let boxes = self;
        ensure!(
            [boxes.head, boxes.body, boxes.legs]
                .iter()
                .all(|v| v.min_element() > 0. && v.max_element() < 1.)
                && boxes.height.iter().all(|h| (0.1..2.3).contains(h))
                && boxes.multipliers.iter().all(|m| (0.1..10.).contains(m)),
            "Invalid hitboxes"
        );
        Ok(())
    }
    pub fn volumes(&self, t: Target) -> [(Zone, Vec3, Vec3); 3] {
        let scale = if t.crouch {
            Vec3::new(1., 0.694, 1.)
        } else {
            Vec3::ONE
        };
        let at = |id: usize| t.feet + Vec3::Y * self.height[id] * scale.y;
        [
            (Zone::Head, at(0), self.head * scale),
            (Zone::Body, at(1), self.body * scale),
            (Zone::Legs, at(2), self.legs * scale),
        ]
    }
}
#[derive(Clone, Copy, Debug)]
pub struct Target {
    pub id: u8,
    pub feet: Vec3,
    pub crouch: bool,
}
#[derive(Clone, Copy, Debug)]
pub struct Impact {
    pub subject: Option<(u8, Zone)>,
    pub point: Vec3,
    pub normal: Vec3,
    pub damage: u16,
    pub penetrated: bool,
    pub surface: Surface,
}
/// Interval of a parametric ray inside an axis-aligned box, including parallel rays.
pub fn slab(origin: Vec3, dir: Vec3, center: Vec3, half: Vec3) -> Option<(f32, f32)> {
    let p = origin - center;
    let mut near = 0f32;
    let mut far = f32::INFINITY;
    for axis in 0..3 {
        if dir[axis].abs() < 0.000001 {
            if p[axis].abs() > half[axis] {
                return None;
            }
        } else {
            let a = (-half[axis] - p[axis]) / dir[axis];
            let b = (half[axis] - p[axis]) / dir[axis];
            near = near.max(a.min(b));
            far = far.min(a.max(b));
            if far < near {
                return None;
            }
        }
    }
    Some((near, far))
}
pub fn hit(
    world: &World,
    spec: &Spec,
    boxes: &Hitboxes,
    origin: Vec3,
    dir: Vec3,
    targets: &[Target],
) -> Option<Impact> {
    let mut closest = spec.range;
    let mut subject = None;
    for &target in targets {
        for (z, center, half) in boxes.volumes(target) {
            if let Some((t, _)) = slab(origin, dir, center, half)
                && t < closest
            {
                closest = t;
                subject = Some((target.id, z))
            }
        }
    }
    let mut attenuation = 1.;
    let mut penetrated = false;
    if let Some(h) = world.ray(origin, dir, closest) {
        let s = world.map.solids[h.solid];
        let thickness = slab(origin, dir, s.center, s.size * 0.5)
            .map(|(a, b)| b - a)
            .unwrap_or(f32::INFINITY);
        let resistance = match s.surface {
            Surface::Wood => 0.23,
            Surface::Glass => 0.08,
            Surface::Metal => 1.27,
            Surface::Stone => f32::INFINITY,
        };
        if thickness * resistance <= spec.penetration
            && subject.is_some()
            && world.trace(origin, dir, closest, Some(h.solid)).is_none()
        {
            attenuation = 0.68;
            penetrated = true;
        } else {
            return Some(Impact {
                subject: None,
                point: h.point,
                normal: h.normal,
                damage: 0,
                penetrated: false,
                surface: h.surface,
            });
        }
    }
    let (id, z) = subject?;
    let dropoff = 1. - 0.24 * (closest / spec.range).powi(2);
    let damage =
        (spec.damage as f32 * boxes.multipliers[z as usize] * attenuation * dropoff).round() as u16;
    Some(Impact {
        subject: Some((id, z)),
        point: origin + dir * closest,
        normal: -dir,
        damage,
        penetrated,
        surface: Surface::Metal,
    })
}
#[cfg(test)]
mod tests {
    use super::*;
    fn catalog() -> Catalog {
        Catalog::load(Path::new("../../assets")).unwrap()
    }
    #[test]
    fn projected_pellets_stay_in_the_visible_cone() {
        let c = catalog();
        for speed in [0., 2.4, 7.] {
            for air in [false, true] {
                for crouch in [false, true] {
                    for zoom in [false, true] {
                        let mut kit = Kit::new(&c, true);
                        kit.zoom = zoom;
                        kit.draw = 0.;
                        kit.burst = 5;
                        kit.since_fire = 0.;
                        let radius = kit.dispersion(&c, speed, air, crouch);
                        let round = kit
                            .step(
                                &c,
                                Trigger {
                                    fire: true,
                                    zoom,
                                    ..Default::default()
                                },
                                Look::default(),
                                speed,
                                air,
                                crouch,
                                1. / 128.,
                                147,
                            )
                            .unwrap();
                        assert_eq!(round.accuracy, radius);
                        for pellet in 0..32 {
                            let dir = round.direction(pellet);
                            assert!(dir.z < 0.);
                            assert!(dir.truncate().length() / -dir.z <= radius + 1e-6);
                        }
                    }
                }
            }
        }
    }
    #[test]
    fn rate_and_ammo() {
        let c = catalog();
        let mut k = Kit::new(&c, true);
        for _ in 0..64 {
            k.step(
                &c,
                Trigger {
                    fire: true,
                    ..Default::default()
                },
                Look::default(),
                0.,
                false,
                false,
                1. / 64.,
                37,
            );
        }
        assert!((9..=11).contains(&k.shots));
        assert_eq!(k.gun().ammo + k.shots as u8, 28);
        for _ in 0..130 {
            k.step(
                &c,
                Trigger {
                    reload: true,
                    ..Default::default()
                },
                Look::default(),
                0.,
                false,
                false,
                1. / 64.,
                37,
            );
        }
        assert_eq!(k.gun().ammo, 28);
        assert_eq!(k.gun().reserve + k.shots, 84)
    }
    #[test]
    fn semi_auto() {
        let c = catalog();
        let mut k = Kit::new(&c, false);
        for _ in 0..128 {
            k.step(
                &c,
                Trigger {
                    fire: true,
                    ..Default::default()
                },
                Look::default(),
                0.,
                false,
                false,
                1. / 128.,
                4,
            );
        }
        assert_eq!(k.shots, 1)
    }
    #[test]
    fn body_regions_and_cover() {
        let w = World::new(tide_physics::Map::load("../../assets/maps/caldera.json").unwrap());
        let c = catalog();
        let boxes = Hitboxes::default();
        let mut targets = [Target {
            id: 19,
            feet: Vec3::new(0., 0., 16.),
            crouch: false,
        }];
        let shoot = |targets: &[Target], y| {
            hit(
                &w,
                &c[Kind::Rifle],
                &boxes,
                Vec3::new(0., y, 28.),
                -Vec3::Z,
                targets,
            )
            .unwrap()
        };
        assert_eq!(shoot(&targets, 1.61).subject, Some((19, Zone::Head)));
        assert!(shoot(&targets, 1.1).damage < shoot(&targets, 1.61).damage);
        targets[0].feet.z = 2.;
        assert!(shoot(&targets, 1.61).subject.is_none())
    }
}
