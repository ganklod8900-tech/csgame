//! Offline-only cameras. No spectator transform is ever sent to a live peer.
use glam::Vec3;
use tide_core::{Camera, Look};
use tide_input::{Input, Key};
use tide_physics::World;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, serde::Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Lens {
    #[default]
    Player,
    Follow,
    Free,
    Map,
}

impl std::str::FromStr for Lens {
    type Err = anyhow::Error;
    fn from_str(value: &str) -> Result<Self, Self::Err> {
        Ok(match value {
            "player" => Self::Player,
            "follow" => Self::Follow,
            "free" => Self::Free,
            "map" => Self::Map,
            _ => anyhow::bail!("--camera player|follow|free|map"),
        })
    }
}

#[derive(Clone, Copy)]
pub struct Shot {
    pub camera: Camera,
    pub first: bool,
}

pub struct Director {
    mode: Lens,
    before_map: Lens,
    last: Option<Camera>,
    orbit: Look,
    distance: f32,
    free: Option<Camera>,
}

impl Director {
    pub fn new(mode: Lens) -> Self {
        Self {
            mode,
            before_map: Lens::Player,
            last: None,
            orbit: Look {
                yaw: 0.,
                pitch: -0.22,
            },
            distance: 2.75,
            free: None,
        }
    }
    pub fn place(&mut self, cam: Camera) {
        self.free = Some(cam);
    }
    pub fn mode(&self) -> Lens {
        self.mode
    }
    fn select(&mut self, mode: Lens) {
        let old = self.mode;
        if mode == Lens::Map {
            self.before_map = old;
        } else if mode == Lens::Free && old != Lens::Map {
            self.free = self.last;
        }
        self.mode = mode;
        tracing::info!(?mode, "replay camera");
    }
    pub fn focus(&mut self) {
        // A click on a player's POV or V must have an observable effect.
        if matches!(self.mode, Lens::Free | Lens::Map) {
            self.select(Lens::Player);
        }
        self.orbit = Look {
            yaw: 0.,
            pitch: -0.22,
        };
    }
    pub fn update(&mut self, input: &mut Input, sensitivity: f32, dt: f32) {
        if input.take(Key::KeyM) {
            self.select(if self.mode == Lens::Map {
                self.before_map
            } else {
                Lens::Map
            });
        }
        if input.take(Key::KeyC) {
            self.select(match self.mode {
                Lens::Player => Lens::Follow,
                Lens::Follow => Lens::Free,
                Lens::Free | Lens::Map => Lens::Player,
            });
        }
        match self.mode {
            Lens::Follow => {
                input.adjust(&mut self.orbit, sensitivity);
                self.orbit.pitch = self.orbit.pitch.clamp(-1.25, 0.75);
                self.distance = (self.distance - input.wheel as f32 * 0.25).clamp(1.15, 6.5);
            }
            Lens::Free => {
                if let Some(cam) = self.free.as_mut() {
                    input.adjust(&mut cam.look, sensitivity);
                    let axis = input.axis();
                    let rise = i8::from(input.down(Key::KeyE)) - i8::from(input.down(Key::KeyQ));
                    let speed = if input.down(Key::ShiftLeft) { 17. } else { 5. };
                    *cam = fly(
                        *cam,
                        Vec3::new(axis.x, rise as f32, -axis.y),
                        speed * dt.clamp(0., 0.1),
                        input.wheel,
                    );
                }
            }
            _ => {
                // Consume relative mouse input even when the lens is fixed.
                input.adjust(&mut Look::default(), 0.);
            }
        }
    }
    pub fn shot(&mut self, world: &World, pov: Camera, aspect: f32) -> Shot {
        let shot = match self.mode {
            Lens::Player => Shot {
                camera: pov,
                first: true,
            },
            Lens::Follow => follow(world, pov, self.orbit, self.distance),
            Lens::Free => {
                let camera = *self.free.get_or_insert_with(|| {
                    let mut camera = follow(world, pov, self.orbit, self.distance).camera;
                    camera.eye.y += 1.4;
                    camera.look.pitch = -0.32;
                    camera.fov_y = 62f32.to_radians();
                    camera
                });
                Shot {
                    camera,
                    first: false,
                }
            }
            Lens::Map => Shot {
                camera: overhead(aspect),
                first: false,
            },
        };
        self.last = Some(shot.camera);
        shot
    }
}

fn follow(world: &World, pov: Camera, orbit: Look, distance: f32) -> Shot {
    let mut look = Look {
        yaw: pov.look.yaw + orbit.yaw,
        pitch: orbit.pitch,
    };
    look.clamp();
    let pivot = pov.eye - Vec3::Y * 0.22;
    let target = pivot + look.rotation() * Vec3::X * 0.52 - look.forward() * distance;
    let eye = world.clip_sphere(pivot, target, 0.145);
    // A wall immediately behind the player leaves no room for the near
    // plane and helmet together. Return to the eyes until clearance returns.
    if pivot.distance_squared(eye) < 0.48_f32.powi(2) {
        Shot {
            camera: pov,
            first: true,
        }
    } else {
        Shot {
            camera: Camera {
                eye,
                look,
                fov_y: 63f32.to_radians(),
            },
            first: false,
        }
    }
}

fn fly(mut cam: Camera, axis: Vec3, step: f32, wheel: i32) -> Camera {
    let v = cam.look.rotation() * axis.with_y(0.) + axis.y * Vec3::Y;
    cam.eye = (cam.eye + v.normalize_or_zero() * step)
        .clamp(Vec3::new(-70., 0.16, -70.), Vec3::new(70., 55., 70.));
    cam.fov_y = (cam.fov_y.to_degrees() - wheel as f32 * 3.)
        .clamp(20., 92.)
        .to_radians();
    cam
}

fn overhead(aspect: f32) -> Camera {
    let fov_y = 48f32.to_radians();
    // Leave room for score and transport, including on a narrow display.
    let extent = 48_f32.max(35. / aspect.max(0.25));
    Camera {
        eye: Vec3::Y * (extent / (fov_y * 0.5).tan() + 3.),
        look: Look {
            yaw: 0.,
            pitch: -std::f32::consts::FRAC_PI_2,
        },
        fov_y,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use tide_physics::Map;

    #[test]
    fn chase_boom_retracts_before_the_outer_wall() {
        let w = World::new(Map::load("../../assets/maps/caldera.json").unwrap());
        let pov = Camera {
            eye: Vec3::new(0., 1.62, 28.),
            look: Look::default(),
            fov_y: 1.2,
        };
        let full = follow(&w, pov, Look::default(), 2.75);
        assert!(!full.first && (full.camera.eye.z - 30.75).abs() < 0.001);
        let near = |z| {
            follow(
                &w,
                Camera {
                    eye: pov.eye.with_z(z),
                    ..pov
                },
                Look::default(),
                2.75,
            )
        };
        let clipped = near(31.8);
        assert!(!clipped.first && (32.83..32.86).contains(&clipped.camera.eye.z));
        let fallback = near(32.65);
        assert!(fallback.first && fallback.camera.eye.z == 32.65);
    }

    #[test]
    fn overhead_contains_playable_bounds_and_preserves_north() {
        for aspect in [4. / 3., 16. / 9., 21. / 9., 0.68] {
            let camera = overhead(aspect);
            let corner = camera.vp(aspect).project_point3(Vec3::new(30., 3., -33.));
            assert!(corner.is_finite() && corner.x > 0. && corner.x < 1.);
            assert!(corner.y > 0. && corner.y < 0.72 && (0.0..1.).contains(&corner.z));
        }
    }

    #[test]
    fn flight_uses_real_motion_and_restores_after_overview() {
        let start = Camera {
            eye: Vec3::Y,
            look: Look::default(),
            fov_y: 1.1,
        };
        let moved = fly(start, Vec3::new(1., 1., -1.), 2., 99);
        assert!((moved.eye.distance(start.eye) - 2.).abs() < 1e-5);
        assert_eq!(moved.fov_y, 20f32.to_radians());
        let mut director = Director::new(Lens::Follow);
        director.last = Some(moved);
        director.select(Lens::Free);
        director.select(Lens::Map);
        director.last = Some(overhead(1.7));
        director.select(director.before_map);
        assert_eq!(director.free.unwrap().eye, moved.eye);
        director.focus();
        assert_eq!(director.mode(), Lens::Player);
    }
}
