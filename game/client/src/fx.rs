use anyhow::Result;
use bw_shared::{Event, Level};
use glam::{Mat4, Quat, Vec3, Vec4};
use std::path::Path;
use tide_core::Camera;
use tide_particles::{Effects, Flight, Sprite, Tuning};
use tide_physics::Surface;
use tide_renderer::{Draw, PointLight, Scene};
#[derive(Clone, Copy)]
pub struct Models {
    pub mark: usize,
    pub spark: usize,
    pub flare: usize,
    pub shell: usize,
    pub fragment: usize,
    pub puff: usize,
}
impl Models {
    pub fn load(mut add: impl FnMut(&str) -> usize) -> Self {
        Self {
            mark: add("models/fx/mark"),
            spark: add("models/fx/spark"),
            flare: add("models/fx/flare"),
            shell: add("models/fx/shell"),
            fragment: add("models/fx/fragment"),
            puff: add("models/fx/puff"),
        }
    }
}
struct Rng(u32);
impl Rng {
    fn unit(&mut self) -> f32 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 17;
        self.0 ^= self.0 << 5;
        self.0 as f32 / u32::MAX as f32
    }
    fn axis(&mut self) -> Vec3 {
        (Vec3::new(self.unit(), self.unit(), self.unit()) - Vec3::splat(0.5)).normalize_or_zero()
    }
}
pub struct Fx {
    pool: Effects,
    marks: Effects,
    models: Models,
    recipe: Tuning,
    seed: Rng,
    last: [Option<Vec3>; 10],
    lights: Vec<(PointLight, f32)>,
}
impl Fx {
    pub fn new(root: &Path, models: Models) -> Result<Self> {
        let recipe =
            serde_json::from_slice::<Tuning>(&std::fs::read(root.join("config/particles.json"))?)?
                .validate()?;
        Ok(Self {
            pool: Effects::new(640),
            marks: Effects::new(320),
            models,
            recipe,
            seed: Rng(92030),
            last: [None; 10],
            lights: Vec::with_capacity(12),
        })
    }
    pub fn tune(&mut self, recipe: Tuning) {
        self.recipe = recipe;
    }
    pub fn reset(&mut self) {
        self.pool.clear();
        self.marks.clear();
        self.lights.clear();
        self.last = [None; 10];
    }
    fn spray(&mut self, pos: Vec3, normal: Vec3, hot: bool, density: u16) {
        for _ in 0..density {
            let dir = (self.seed.axis() + normal * 1.12).normalize_or_zero();
            let life = self.recipe.lifetime * (0.22 + 0.89 * self.seed.unit());
            let mut s = Sprite::new(self.models.spark, pos, life);
            let width = if hot { 0.01 } else { 0.026 };
            s.scale = Vec3::new(width, width, 0.028);
            s.rotation = Quat::from_rotation_arc(Vec3::NEG_Z, dir);
            s.emissive = hot;
            s.tint = if hot {
                Vec4::new(9.8, 2.65 + self.seed.unit() * 2., 0.49, 0.96)
            } else {
                Vec4::new(0.32, 0.28, 0.24, 0.96)
            };
            s.fade = life * 0.79;
            let velocity = dir * (0.31 + self.seed.unit()) * self.recipe.speed;
            self.pool.emit(
                s,
                Some(Flight {
                    velocity,
                    gravity: self.recipe.gravity,
                    bounce: self.recipe.bounciness,
                    stretch: if hot { 0.016 } else { 0.006 },
                    ..Default::default()
                }),
            );
        }
        for _ in 0..4 {
            let mut p = Sprite::new(self.models.puff, pos, 0.23 + self.seed.unit() * 0.27);
            p.scale = Vec3::splat(0.036);
            p.tint = Vec4::new(0.52, 0.47, 0.42, 0.105);
            p.fade = p.lifetime;
            self.pool.emit(
                p,
                Some(Flight {
                    velocity: self.seed.axis() * 0.52 + normal * 0.67,
                    growth: 0.48,
                    ..Default::default()
                }),
            );
        }
    }
    pub fn tick(&mut self, l: &Level, delta: f32) {
        self.pool.tick(delta, Some(&l.world));
        self.marks.tick(delta, None);
        self.lights.retain_mut(|(_, t)| {
            *t -= delta;
            *t > 0.
        });
    }
    pub fn event(&mut self, cam: Camera, own: u8, event: Event) {
        match event {
            Event::Impact {
                point,
                normal,
                source,
                surface,
            } if normal.length_squared() > 0.7 => {
                let n = normal.normalize();
                let mut mark = Sprite::new(self.models.mark, point + n * 0.004, 38.);
                mark.rotation = Quat::from_rotation_arc(Vec3::Y, n)
                    * Quat::from_rotation_y(self.seed.unit() * std::f32::consts::TAU);
                mark.scale = Vec3::splat(self.recipe.mark * (0.77 + self.seed.unit() * 0.46));
                mark.fade = 1.1;
                self.marks.emit(mark, None);
                self.spray(
                    point + n * 0.018,
                    n,
                    matches!(surface, Surface::Metal | Surface::Glass),
                    self.recipe.sparks,
                );
                if let Some(Some(origin)) = self.last.get(source as usize) {
                    let length = origin.distance(point);
                    if length > 3. {
                        let mut line =
                            Sprite::new(self.models.spark, origin.lerp(point, 0.72), 0.037);
                        line.rotation =
                            Quat::from_rotation_arc(Vec3::NEG_Z, (point - *origin) / length);
                        line.emissive = true;
                        line.scale = Vec3::new(0.012, 0.012, 0.45 * length);
                        line.tint = Vec4::new(4., 2.25, 0.72, 0.38);
                        line.fade = line.lifetime;
                        self.pool.emit(line, None);
                    }
                }
            }
            Event::Shot {
                source,
                kind,
                pos,
                dir,
            } if kind.index() < 5 => {
                // A zero vector is a sound-only shot without a visible source.
                if dir.length_squared() < 0.5 {
                    if let Some(v) = self.last.get_mut(source as usize) {
                        *v = None;
                    }
                    return;
                }
                let loc = if source == own {
                    cam.eye + cam.look.rotation() * Vec3::new(0.175, -0.14, -0.5)
                } else {
                    pos + dir * 0.37 - Vec3::Y * 0.17
                };
                if let Some(v) = self.last.get_mut(source as usize) {
                    *v = Some(loc)
                }
                if source == own || pos.distance(cam.eye) < 12. {
                    let mut shell = Sprite::new(self.models.shell, loc, 1.84);
                    shell.fade = 0.27;
                    self.pool.emit(
                        shell,
                        Some(Flight {
                            velocity: dir.cross(Vec3::Y).normalize_or_zero() * 2.03
                                + Vec3::Y * 1.73
                                + self.seed.axis() * 0.57,
                            spin: self.seed.axis() * 23.,
                            gravity: self.recipe.gravity,
                            bounce: self.recipe.bounciness,
                            ..Default::default()
                        }),
                    );
                }
            }
            Event::Break { pos } => {
                let p = pos + Vec3::Y * 0.46;
                self.spray(p, Vec3::Y, false, self.recipe.sparks);
                for _ in 0..self.recipe.fragments {
                    let axis = self.seed.axis();
                    let mut frag = Sprite::new(self.models.fragment, p + axis * 0.206, 2.75);
                    frag.scale = Vec3::splat(0.073 + 0.209 * self.seed.unit());
                    frag.fade = 0.67;
                    self.pool.emit(
                        frag,
                        Some(Flight {
                            velocity: axis * 3.27 + Vec3::Y * 2.08,
                            spin: axis * 15.3,
                            gravity: self.recipe.gravity,
                            bounce: self.recipe.bounciness,
                            ..Default::default()
                        }),
                    );
                }
            }
            Event::Burst { pos, smoke: false } => {
                self.spray(pos, Vec3::Y * 0.48, true, self.recipe.sparks * 3);
                if self.lights.len() < 12 {
                    self.lights.push((
                        PointLight {
                            center: pos + Vec3::Y * 0.43,
                            color: Vec3::new(9., 3.71, 1.),
                            radius: 9.,
                        },
                        0.24,
                    ))
                }
            }
            _ => {}
        }
    }
    pub fn append(&self, scene: &mut Scene<'_>) {
        scene
            .draws
            .extend(self.pool.visible().chain(self.marks.visible()).map(|i| {
                let mut d = Draw::new(i.model, i.mat).tint(i.tint);
                d.unlit = i.emissive;
                d.casts = false;
                d
            }));
        scene
            .lights
            .extend(self.lights.iter().map(|(l, t)| PointLight {
                color: l.color * t * 4.2,
                ..*l
            }));
    }
}
pub fn flare(id: usize, mat: Mat4, age: f32) -> Draw<'static> {
    let spin = Quat::from_rotation_z(age * 51.);
    Draw::new(
        id,
        mat * Mat4::from_scale_rotation_translation(
            Vec3::splat((1.3 - age * 13.).max(0.1)),
            spin,
            Vec3::ZERO,
        ),
    )
    .emissive()
    .tint(Vec4::new(9., 4.1, 2., (1. - age * 15.).clamp(0., 0.85)))
}
