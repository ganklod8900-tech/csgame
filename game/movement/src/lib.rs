//! Player motion, shared verbatim between local prediction and authoritative play.
use glam::{Quat, Vec2, Vec3};
use serde::{Deserialize, Serialize};
use tide_core::Look;
use tide_physics::{Surface, World};

pub const RADIUS: f32 = 0.316;
#[derive(Default, Clone, Copy, Debug, Serialize, Deserialize)]
pub struct Motion {
    pub axis: Vec2,
    pub jump: bool,
    pub duck: bool,
    pub walk: bool,
}
impl Motion {
    pub fn valid(self) -> bool {
        self.axis.is_finite() && self.axis.abs().max_element() <= 1.001
    }
}
#[derive(Default, Clone, Copy, Debug, Serialize, Deserialize)]
pub struct Body {
    pub feet: Vec3,
    pub velocity: Vec3,
    pub grounded: bool,
    pub crouched: bool,
    pub surface: Surface,
    pub jump_held: bool,
}
impl Body {
    pub fn at(feet: Vec3) -> Self {
        Self {
            feet,
            grounded: true,
            ..Default::default()
        }
    }
    pub fn eye(self) -> Vec3 {
        self.feet + Vec3::Y * if self.crouched { 1.085 } else { 1.603 }
    }
    pub fn height(self) -> f32 {
        if self.crouched { 1.23 } else { 1.78 }
    }
    pub fn advance(&mut self, world: &World, cmd: Motion, look: Look, max_speed: f32, dt: f32) {
        self.crouched = cmd.duck || self.crouched && world.blocked(self.feet, RADIUS, 1.78);
        let raw = cmd.axis.clamp_length_max(1.);
        let dir = Quat::from_rotation_y(-look.yaw) * Vec3::new(raw.x, 0., -raw.y);
        let limit = max_speed
            * if self.crouched {
                0.42
            } else if cmd.walk {
                0.49
            } else {
                1.
            };
        let mut v = self.velocity.with_y(0.);
        let speed = v.length();
        if self.grounded && speed > 0. {
            let friction = if dir.dot(v) < 0. { 13.5 } else { 8. };
            v *= ((speed - friction * speed.max(2.2) * dt) / speed).max(0.);
        }
        let wish = dir.normalize_or_zero();
        let gain = if self.grounded { 14.5 } else { 3.2 };
        let target = if self.grounded {
            limit * raw.length()
        } else {
            (limit * raw.length()).min(1.35)
        };
        v += wish * (target - v.dot(wish)).clamp(0., gain * limit * dt);
        v = v.clamp_length_max(if self.grounded {
            speed.max(limit)
        } else {
            max_speed * 1.11
        });
        if cmd.jump && !self.jump_held && self.grounded {
            self.velocity.y = 5.36;
            self.grounded = false;
        }
        self.jump_held = cmd.jump;
        v.y = (self.velocity.y - 17.9 * dt).max(-38.);
        let mut step = if self.grounded { 0.235 } else { 0. };
        for l in &world.map.ladders {
            let d = l.center - self.feet;
            if d.with_y(0.).length() < 0.65
                && d.y < 0.05
                && d.y > -l.height - 0.01
                && dir.x < -0.15
                && !cmd.jump
            {
                v.y = 2.65;
                step = 0.12;
            }
        }
        let c = world.sweep(self.feet, RADIUS, self.height(), v * dt, step);
        self.feet = c.feet;
        self.grounded = c.floor.is_some();
        if let Some(s) = c.floor {
            self.surface = s
        }
        if self.grounded || c.ceiling {
            v.y = 0.
        }
        if c.wall[0] {
            v.x = 0.
        }
        if c.wall[1] {
            v.z = 0.
        }
        self.velocity = v;
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    fn map() -> World {
        World::new(tide_physics::Map::load("../../assets/maps/greybox.json").unwrap())
    }
    #[test]
    fn stairs() {
        let w = map();
        for hz in [64, 128] {
            let mut p = Body::at(Vec3::new(-23., 0., 4.));
            for _ in 0..hz {
                p.advance(
                    &w,
                    Motion {
                        axis: Vec2::Y,
                        ..Default::default()
                    },
                    Look::default(),
                    5.,
                    1. / hz as f32,
                )
            }
            assert!((p.feet.y - 1.26).abs() < 0.001, "{p:?}")
        }
    }
    #[test]
    fn strafe_stop_jump() {
        let w = map();
        let mut p = Body::at(Vec3::new(0., 0., 28.));
        for _ in 0..32 {
            p.advance(
                &w,
                Motion {
                    axis: Vec2::X,
                    ..Default::default()
                },
                Look::default(),
                5.,
                1. / 64.,
            )
        }
        assert!(p.velocity.x > 4.9);
        for _ in 0..4 {
            p.advance(
                &w,
                Motion {
                    axis: -Vec2::X,
                    ..Default::default()
                },
                Look::default(),
                5.,
                1. / 64.,
            )
        }
        assert!(p.velocity.x < 0.);
        let mut peak = 0.0f32;
        for _ in 0..100 {
            p.advance(
                &w,
                Motion {
                    jump: true,
                    ..Default::default()
                },
                Look::default(),
                5.,
                1. / 64.,
            );
            peak = peak.max(p.feet.y)
        }
        assert!(peak > 0.7 && p.grounded && p.feet.y.abs() < 0.001)
    }
}
