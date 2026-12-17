//! Bounded transient effects and oriented persistent surface marks.
use glam::{Mat4, Quat, Vec3, Vec4};
use serde::{Deserialize, Serialize};
use tide_ecs::{Entity, Registry};
use tide_physics::World;
#[derive(Clone, Copy, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct Tuning {
    pub sparks: u16,
    pub lifetime: f32,
    pub speed: f32,
    pub gravity: f32,
    pub bounciness: f32,
    pub mark: f32,
    pub fragments: u16,
}
impl Default for Tuning {
    fn default() -> Self {
        Self {
            sparks: 11,
            lifetime: 0.36,
            speed: 6.4,
            gravity: 9.8,
            bounciness: 0.35,
            mark: 0.053,
            fragments: 19,
        }
    }
}
impl Tuning {
    pub fn validate(self) -> anyhow::Result<Self> {
        anyhow::ensure!(
            self.sparks <= 64
                && self.fragments <= 64
                && (0.03..=3.).contains(&self.lifetime)
                && (0.1..=20.).contains(&self.speed)
                && (0.1..=26.).contains(&self.gravity)
                && (0.0..=0.95).contains(&self.bounciness)
                && (0.005..=0.3).contains(&self.mark),
            "Invalid effect parameters"
        );
        Ok(self)
    }
}
#[derive(Debug, Clone, Copy)]
pub struct Item {
    pub model: usize,
    pub mat: Mat4,
    pub tint: Vec4,
    pub emissive: bool,
}
#[derive(Clone, Copy)]
pub struct Sprite {
    pub model: usize,
    pub pos: Vec3,
    pub scale: Vec3,
    pub rotation: Quat,
    pub tint: Vec4,
    pub lifetime: f32,
    pub fade: f32,
    pub emissive: bool,
}
impl Sprite {
    pub fn new(model: usize, pos: Vec3, lifetime: f32) -> Self {
        Self {
            model,
            pos,
            scale: Vec3::ONE,
            rotation: Quat::IDENTITY,
            tint: Vec4::ONE,
            lifetime,
            fade: 0.,
            emissive: false,
        }
    }
}
#[derive(Default, Clone, Copy)]
pub struct Flight {
    pub velocity: Vec3,
    pub spin: Vec3,
    pub gravity: f32,
    pub bounce: f32,
    pub stretch: f32,
    pub growth: f32,
}
#[derive(Clone, Copy)]
struct Age(f32);
pub struct Effects {
    pool: Registry,
    retire: Vec<Entity>,
    max: usize,
}
impl Effects {
    pub fn new(max: usize) -> Self {
        Self {
            pool: Registry::with_capacity(max),
            retire: Vec::with_capacity(max),
            max,
        }
    }
    pub fn count(&self) -> usize {
        self.pool.len()
    }
    pub fn clear(&mut self) {
        self.pool.clear()
    }
    pub fn emit(&mut self, s: Sprite, motion: Option<Flight>) -> bool {
        if self.count() >= self.max || !s.pos.is_finite() || s.lifetime <= 0. {
            return false;
        }
        let id = self.pool.spawn();
        self.pool.add(id, s);
        self.pool.add(id, Age(0.));
        if let Some(v) = motion {
            self.pool.add(id, v);
        }
        true
    }
    pub fn tick(&mut self, dt: f32, world: Option<&World>) {
        let dt = dt.clamp(0., 0.125);
        if dt == 0. {
            return;
        }
        self.pool.update::<Age, Sprite>(|id, age, s| {
            age.0 += dt;
            if age.0 >= s.lifetime {
                self.retire.push(id)
            }
        });
        for id in self.retire.drain(..) {
            self.pool.despawn(id);
        }
        self.pool.update::<Flight, Sprite>(|_, m, s| {
            if m.growth != 0. {
                s.scale += Vec3::splat(m.growth * dt);
            }
            if m.gravity == 0. && m.velocity == Vec3::ZERO {
                return;
            }
            let delta = dt * (m.velocity - Vec3::Y * m.gravity * dt * 0.5);
            m.velocity.y -= m.gravity * dt;
            let hit = if m.bounce > 0. && delta.length_squared() > 1e-9 {
                world.and_then(|w| w.ray(s.pos, delta.normalize(), delta.length()))
            } else {
                None
            };
            if let Some(hit) = hit {
                s.pos = hit.point + hit.normal * 0.006;
                m.velocity = m.velocity.reflect(hit.normal) * m.bounce;
                m.spin *= 0.63;
                if m.velocity.length_squared() < 0.39 {
                    m.velocity = Vec3::ZERO;
                    m.gravity = 0.;
                    m.spin = Vec3::ZERO
                }
            } else {
                s.pos += delta;
            }
            if m.stretch > 0. && m.velocity.length_squared() > 0.0001 {
                s.scale.z = (m.velocity.length() * m.stretch).max(0.009);
                s.rotation = Quat::from_rotation_arc(Vec3::NEG_Z, m.velocity.normalize());
            } else if m.spin != Vec3::ZERO {
                s.rotation = (Quat::from_scaled_axis(m.spin * dt) * s.rotation).normalize();
            }
        });
    }
    pub fn visible(&self) -> impl Iterator<Item = Item> + '_ {
        self.pool.joined::<Sprite, Age>().map(|(_, s, age)| {
            let mut color = s.tint;
            if s.fade > 0. {
                color.w *= ((s.lifetime - age.0) / s.fade).clamp(0., 1.)
            }
            Item {
                model: s.model,
                mat: Mat4::from_scale_rotation_translation(s.scale, s.rotation, s.pos),
                tint: color,
                emissive: s.emissive,
            }
        })
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn bounded_and_fading() {
        let mut fx = Effects::new(1);
        let mut s = Sprite::new(0, Vec3::ZERO, 0.2);
        s.fade = 0.2;
        assert!(fx.emit(
            s,
            Some(Flight {
                velocity: Vec3::X,
                ..Default::default()
            })
        ));
        assert!(!fx.emit(s, None));
        fx.tick(0.1, None);
        let step = fx.visible().next().unwrap();
        assert_eq!(step.tint.w, 0.5);
        assert_eq!(step.mat.w_axis.x, 0.1);
        fx.tick(0.1, None);
        assert!(fx.emit(s, None))
    }
}
