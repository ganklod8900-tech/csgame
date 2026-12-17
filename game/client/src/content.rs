use anyhow::Result;
use bw_shared::{Event, Level, Objects, Player};
use bw_weapons::{Catalog, Kind};
use glam::{Mat4, Quat, Vec3, Vec4};
use std::path::{Path, PathBuf};
use tide_animation::{Blend, Machine, Sample};
use tide_assets::{Model, Stream, Watch};
use tide_core::Camera;
use tide_renderer::{Draw, Graphics, PointLight, Scene};

pub struct Assets {
    pub map: usize,
    pub target: usize,
    pub drum: usize,
    pub relay: usize,
    pub weapons: [[usize; 3]; 8],
    watch: Vec<Watch>,
    stream: Stream<Model>,
    check: f32,
}
impl Assets {
    pub fn load(g: &mut Graphics, root: &Path, c: &Catalog) -> Result<Self> {
        let mut files = Vec::<PathBuf>::new();
        let mut add = |name: &str| {
            files.push(root.join(format!("{name}.glb")));
            files.len() - 1
        };
        let map = add("maps/caldera");
        let target = add("models/target");
        let drum = add("models/drum");
        let relay = add("models/relay");
        let weapons = std::array::from_fn(|i| {
            ["", "_world", "_lod"].map(|suffix| add(&format!("models/{}{suffix}", c.0[i].model)))
        });
        let models = tide_assets::load_many(&files)?;
        for (i, m) in models.into_iter().enumerate() {
            assert_eq!(g.add(m), i)
        }
        let stream = Stream::new(files.len());
        Ok(Self {
            map,
            target,
            drum,
            relay,
            weapons,
            watch: files.into_iter().map(Watch::new).collect(),
            stream,
            check: 0.,
        })
    }
    pub fn refresh(&mut self, g: &mut Graphics, dt: f32) {
        self.check -= dt;
        if self.check <= 0. {
            self.check = 0.7;
            for (id, w) in self.watch.iter_mut().enumerate() {
                let last = w.last;
                if w.changed() {
                    let path = w.file.clone();
                    if !self.stream.request(id, move || Model::load(path)) {
                        w.last = last;
                    }
                }
            }
        }
        while let Some((id, result)) = self.stream.poll() {
            match result {
                Ok(m) => {
                    g.replace(id, m);
                    tracing::info!(id, "updated mesh")
                }
                Err(e) => tracing::error!("reloading asset {id}: {e:#}"),
            }
        }
    }
    pub fn world(&self, scene: &mut Scene<'_>, l: &Level, o: &Objects) {
        scene.draws.push(Draw::new(self.map, Mat4::IDENTITY));
        for p in &l.world.map.lights {
            scene.lights.push(PointLight {
                center: p.center,
                color: p.color,
                radius: p.radius,
            })
        }
        for (i, &pos) in l.world.map.props.iter().enumerate() {
            if o.broken & (1 << i) == 0 {
                scene
                    .draws
                    .push(Draw::new(self.drum, Mat4::from_translation(pos)))
            }
        }
        for projectile in &o.flying {
            scene.draws.push(Draw::new(
                self.weapons[projectile.kind.index()][2],
                Mat4::from_rotation_translation(
                    Quat::from_rotation_x(projectile.age * 8.),
                    projectile.pos,
                ),
            ))
        }
        for smoke in &o.smoke {
            scene.smoke.push(smoke.pos.extend(smoke.radius()))
        }
    }
}
#[derive(Default)]
pub struct Hands {
    pub machine: Machine,
    pub inspect: f32,
    pub zoom: f32,
    pub sway: glam::Vec2,
    pub height: f32,
    pub clock: f32,
}
impl Hands {
    pub fn camera(&mut self, player: &Player, fov: f32, dt: f32) -> Camera {
        let kit = player.kit;
        let damp = 1. - (-19. * dt).exp();
        self.zoom += ((kit.zoom as u32) as f32 - self.zoom) * damp;
        let eye = player.body.eye();
        if (self.height - eye.y).abs() > 0.65 || self.height == 0. {
            self.height = eye.y
        }
        self.height += (eye.y - self.height) * damp;
        let scoped = kit.kind() == Kind::Marksman;
        let fov_y = (fov + (if scoped { 18. } else { 48. } - fov) * self.zoom).to_radians();
        Camera {
            eye: eye.with_y(self.height),
            look: kit.aim(player.look),
            fov_y,
        }
    }
    pub fn weapon(
        &mut self,
        scene: &mut Scene<'static>,
        p: &Player,
        c: &Catalog,
        assets: &Assets,
        dt: f32,
    ) {
        let kit = p.kit;
        let kind = kit.kind();
        let speed = p.body.velocity.with_y(0.).length();
        let s = &c[kind];
        self.clock += dt;
        self.inspect = (self.inspect - dt).max(0.);
        if kit.since_fire < 0.23 || kit.draw > 0. || kit.reload > 0. {
            self.inspect = 0.
        }
        let clip = if kit.draw > 0. {
            Sample::once("Switch", 0.31 - kit.draw)
        } else if kit.reload > 0. {
            let empty = kit.gun().ammo == 0;
            let total = kit.reload_length(s);
            let t = (1. - kit.reload / total) * if empty { 1.94 } else { 1.55 };
            Sample::once(if empty { "Empty Reload" } else { "Reload" }, t)
        } else if kit.since_fire
            < if kind == Kind::Blade {
                0.5
            } else if kind.grenade() {
                0.59
            } else {
                0.19
            }
        {
            Sample::once("Fire", kit.since_fire)
        } else if self.inspect > 0. {
            Sample::once("Inspect", 2.34 - self.inspect)
        } else if p.body.grounded && speed > 0.6 {
            Sample::repeat(if speed < 3.3 { "Walk" } else { "Run" }, self.clock)
        } else {
            Sample::repeat("Idle", self.clock)
        };
        let blend: Blend<'static> = self.machine.set(
            clip,
            dt,
            if clip.name == "Fire" || clip.name == "Switch" {
                0.014
            } else {
                0.125
            },
        );
        let aim = scene.camera.look.rotation();
        let (pos, yaw) = match kind {
            Kind::Pistol => (Vec3::new(0.128, -0.157, -0.34), 0.146),
            Kind::Blade => (Vec3::new(0.195, -0.205, -0.38), 0.33),
            Kind::Smoke | Kind::Frag => (Vec3::new(0.162, -0.158, -0.362), 0.25),
            _ => (Vec3::new(0.16, -0.226, -0.345), 0.125),
        };
        let sight = match kind {
            Kind::Pistol => 0.048,
            Kind::Shotgun => 0.089,
            _ => 0.116,
        };
        let zoom = self.zoom;
        self.sway *= (-11. * dt).exp();
        let offset =
            pos.lerp(Vec3::new(0., -sight, -0.36), zoom) + Vec3::new(self.sway.x, self.sway.y, 0.);
        let rot =
            Quat::from_rotation_y(yaw * (1. - zoom)) * Quat::from_rotation_x(0.072 * (1. - zoom));
        let matrix = Mat4::from_rotation_translation(aim * rot, scene.camera.eye + aim * offset);
        if kind != Kind::Marksman || zoom < 0.92 {
            scene.draws.push(
                Draw::new(assets.weapons[kind.index()][0], matrix)
                    .animation(blend)
                    .first(),
            );
        }
        if kit.since_fire < 0.067 && kind.index() < 5 {
            let length = [0.60, 0.18, 0.81, 0.43, 0.715][kind.index()];
            let muzzle = matrix.transform_point3(-Vec3::Z * length);
            scene.lights.push(PointLight {
                center: muzzle + Vec3::Y * 0.07,
                color: Vec3::new(4., 2.1, 0.5),
                radius: 2.85,
            });
        }
    }
}
#[derive(Default)]
pub struct Feedback {
    pub hit: f32,
    pub killed: bool,
    pub damage: u16,
    pub last_zone: Option<bw_weapons::Zone>,
    pub flash: f32,
}
impl Feedback {
    pub fn event(&mut self, id: u8, event: &Event) {
        match *event {
            Event::Hit {
                source,
                zone,
                damage,
                kill,
                ..
            } if id == source => {
                self.hit = 0.34;
                self.killed = kill;
                self.last_zone = Some(zone);
                self.damage = damage
            }
            Event::Shot { source, kind, .. } if id == source && kind.index() < 5 => {
                self.flash = 0.075
            }
            _ => {}
        }
    }
    pub fn update(&mut self, dt: f32) {
        self.hit = (self.hit - dt).max(0.);
        self.flash = (self.flash - dt).max(0.)
    }
}
pub fn targets(scene: &mut Scene<'_>, assets: &Assets, l: &Level, targets: &[(u16, f32)]) {
    for (i, &(hp, t)) in targets.iter().enumerate() {
        let scale = if hp == 0 {
            ((t - 1.74) * 3.84).clamp(0., 1.)
        } else {
            1.
        };
        if scale > 0.01 {
            let pos = l.world.map.targets[i];
            scene.draws.push(
                Draw::new(
                    assets.target,
                    Mat4::from_scale_rotation_translation(
                        Vec3::new(1., scale, 1.),
                        Quat::IDENTITY,
                        pos,
                    ),
                )
                .tint(if hp < 100 {
                    Vec4::new(1., 0.56, 0.56, 1.)
                } else {
                    Vec4::ONE
                }),
            );
        }
    }
}
