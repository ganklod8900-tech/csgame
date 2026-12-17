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
    pub effects: crate::fx::Models,
    pub target: usize,
    pub drum: usize,
    pub relay: usize,
    pub operators: [[usize; 2]; 2],
    pub weapons: [[usize; 3]; 8],
    watch: Vec<Watch>,
    paint: Watch,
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
        let effects = crate::fx::Models::load(&mut add);
        let target = add("models/target");
        let drum = add("models/drum");
        let relay = add("models/relay");
        let operators = ["sounder", "cinder"]
            .map(|name| ["", "_lod"].map(|suffix| add(&format!("models/{name}{suffix}"))));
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
            effects,
            target,
            drum,
            relay,
            operators,
            weapons,
            watch: files.into_iter().map(Watch::new).collect(),
            paint: Watch::new(root.join("config/materials.json")),
            stream,
            check: 0.,
        })
    }
    pub fn refresh(&mut self, g: &mut Graphics, dt: f32) {
        self.check -= dt;
        if self.check <= 0. {
            self.check = 0.7;
            if self.paint.changed() {
                for src in &mut self.watch {
                    src.last = None;
                }
            }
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
            scene.draws.push(
                crate::fx::flare(
                    assets.effects.flare,
                    matrix * Mat4::from_translation(-Vec3::Z * length),
                    kit.since_fire,
                )
                .first(),
            );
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

#[derive(Default)]
pub struct Actors {
    machines: [Machine; 10],
    mounts: [Option<(usize, tide_animation::Pose, Mat4)>; 10],
}
impl Actors {
    pub fn append(
        &mut self,
        g: &Graphics,
        scene: &mut Scene<'static>,
        assets: &Assets,
        view: &bw_session::View,
        dt: f32,
        spectator: usize,
    ) {
        let f = &view.frame;
        for (i, p) in f.players.iter().enumerate() {
            if i == spectator || !view.visible[i] || p.dead_time > 4. {
                continue;
            }
            let dist = scene.camera.eye.distance(p.body.eye());
            let lod = usize::from(dist > 18.);
            let body = assets.operators[p.side as usize][lod];
            let base =
                Mat4::from_rotation_translation(Quat::from_rotation_y(-p.look.yaw), p.body.feet);
            let sec = f.tick as f32 * view.rules.dt() + i as f32 * 0.23;
            let v = Quat::from_rotation_y(p.look.yaw) * p.body.velocity;
            let clip = if !p.alive() {
                Sample::once("Death", p.dead_time)
            } else if p.body.crouched {
                Sample::repeat("Crouch", sec)
            } else if !p.body.grounded {
                Sample::once("Jump", (5.36 - v.y) / 17.9)
            } else if p.hurt > 0.15 {
                Sample::once("Hurt", 0.36 - p.hurt)
            } else if p.kit.reload > 0. {
                Sample::once("Reload", (1.7 - p.kit.reload).max(0.))
            } else if p.kit.since_fire < 0.19 {
                Sample::once("Fire", p.kit.since_fire)
            } else if p.kit.draw > 0. {
                Sample::once("Switch", 0.31 - p.kit.draw)
            } else if v.x.abs() > v.z.abs() && v.x.abs() > 1. {
                Sample::repeat(if v.x > 0. { "Strafe.R" } else { "Strafe.L" }, sec)
            } else if v.length() > 0.5 {
                Sample::repeat(if v.length() > 3.1 { "Run" } else { "Walk" }, sec)
            } else {
                Sample::repeat("Idle", sec)
            };
            let blend = self.machines[i].set(clip, dt, 0.11);
            let hue = match i % 5 {
                1 => Vec4::new(0.82, 0.93, 0.84, 1.),
                2 => Vec4::new(1., 0.87, 0.78, 1.),
                3 => Vec4::new(0.79, 0.91, 1., 1.),
                4 => Vec4::new(0.84, 0.8, 0.8, 1.),
                _ => Vec4::ONE,
            };
            scene
                .draws
                .push(Draw::new(body, base).animation(blend).tint(hue));
            if p.dead_time > 0.85 {
                continue;
            }
            let kind = p.kit.kind();
            let rig = g.rig(body);
            let mut weapon = base;
            if let Some(socket) = rig.node("Weapon") {
                if self.mounts[i]
                    .as_ref()
                    .is_none_or(|(m, pose, _)| *m != body || pose.world.len() != rig.nodes.len())
                {
                    let pose = rig.rest_pose();
                    let inverse = pose.world[socket].inverse();
                    self.mounts[i] = Some((body, pose, inverse))
                }
                if let Some((_, pose, inverse)) = &mut self.mounts[i] {
                    pose.evaluate(rig, blend, base);
                    weapon = pose.world[socket] * *inverse;
                }
            }
            weapon *= Mat4::from_rotation_translation(
                Quat::from_rotation_x(p.look.pitch.clamp(-0.65, 0.65)),
                Vec3::new(0.117, 1.341, -0.289),
            );
            scene
                .draws
                .push(Draw::new(assets.weapons[kind.index()][1 + lod], weapon));
            if p.kit.since_fire < 0.08 && kind.index() < 5 {
                let length = [0.603, 0.184, 0.812, 0.427, 0.715][kind.index()];
                let flare = weapon * Mat4::from_translation(Vec3::NEG_Z * length);
                scene.draws.push(crate::fx::flare(
                    assets.effects.flare,
                    flare,
                    p.kit.since_fire,
                ));
                scene.lights.push(PointLight {
                    center: flare.transform_point3(Vec3::ZERO),
                    color: Vec3::new(6., 3., 0.6),
                    radius: 3.6,
                })
            }
        }
        if let Some(pos) = f.status.device {
            scene
                .draws
                .push(Draw::new(assets.relay, Mat4::from_translation(pos)));
            let blink = (f.status.remaining * 7.).sin().max(0.);
            scene.lights.push(PointLight {
                center: pos + Vec3::Y * 0.42,
                color: Vec3::new(3., 0.28, 0.04) * blink,
                radius: 2.6,
            });
        }
    }
}
