use anyhow::Result;
use bw_shared::{Event, Level, Objects, Player, Range, Venue};
use bw_weapons::{Catalog, Kind};
use glam::{Mat4, Quat, Vec3, Vec4};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use tide_animation::{Blend, Goal, Machine, Pose, Rig, Sample};
use tide_assets::{Model, Stream, Watch, places::Places};
use tide_core::Camera;
use tide_renderer::{Draw, Graphics, PointLight, Scene};

pub struct Assets {
    pub map: usize,
    pub places: Places,
    place_file: Watch,
    machinery: usize,
    slipway: Option<[usize; 3]>,
    pub effects: crate::fx::Models,
    pub target: usize,
    pub drum: usize,
    pub relay: usize,
    pub link: [usize; 2],
    pub operators: [[usize; 2]; 2],
    pub weapons: [[usize; 3]; 8],
    watch: Vec<Watch>,
    paint: Watch,
    stream: Stream<Model>,
    check: f32,
}
impl Assets {
    fn load_places(root: &Path, venue: Venue) -> (Places, Watch) {
        let file = Watch::new(venue.file(root, "places.json"));
        let places = Places::load(&file.file).unwrap_or_else(|e| {
            tracing::warn!("Map labels unavailable: {e:#}");
            Places::default()
        });
        (places, file)
    }
    pub fn load(g: &mut Graphics, root: &Path, c: &Catalog) -> Result<Self> {
        Self::load_at(g, root, c, Venue::default())
    }
    pub fn load_at(g: &mut Graphics, root: &Path, c: &Catalog, venue: Venue) -> Result<Self> {
        let mut files = Vec::<PathBuf>::new();
        let mut add = |name: &str| {
            files.push(root.join(format!("{name}.glb")));
            files.len() - 1
        };
        let map = add(&format!("maps/{}", venue.key()));
        let machinery = add(&format!("models/{}_drive", venue.key()));
        let effects = crate::fx::Models::load(&mut add);
        let target = add("models/target");
        let drum = add("models/drum");
        let relay = add("models/relay");
        let link = [add("models/link"), add("models/link_world")];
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
        let (places, place_file) = Self::load_places(root, venue);
        Ok(Self {
            map,
            places,
            place_file,
            machinery,
            slipway: None,
            effects,
            target,
            drum,
            relay,
            link,
            operators,
            weapons,
            watch: files.into_iter().map(Watch::new).collect(),
            paint: Watch::new(root.join("config/materials.json")),
            stream,
            check: 0.,
        })
    }
    /// Decode both files before replacing either GPU mesh. The menu can stay
    /// on the current arena if a build or hot export is incomplete.
    pub fn switch(&mut self, g: &mut Graphics, root: &Path, venue: Venue) -> Result<()> {
        let files = [
            venue.file(root, "glb"),
            root.join(format!("models/{}_drive.glb", venue.key())),
        ];
        let models = tide_assets::load_many(&files)?;
        for ((id, path), model) in [self.map, self.machinery]
            .into_iter()
            .zip(files)
            .zip(models)
        {
            self.stream.invalidate(id);
            g.replace(id, model);
            self.watch[id] = Watch::new(path);
        }
        (self.places, self.place_file) = Self::load_places(root, venue);
        Ok(())
    }
    /// Keep the optional practice map out of the competitive working set.
    pub fn load_slipway(&mut self, g: &mut Graphics, root: &Path) -> Result<()> {
        if self.slipway.is_some() {
            return Ok(());
        }
        let paths = [
            "maps/slipway.glb",
            "models/slipway_mark.glb",
            "models/slipway_guard.glb",
        ]
        .map(|name| root.join(name));
        let models = tide_assets::load_many(&paths)?;
        let mut ids = [0; 3];
        for ((slot, path), model) in ids.iter_mut().zip(paths).zip(models) {
            *slot = g.add(model);
            assert_eq!(*slot, self.watch.len());
            assert_eq!(self.stream.register(), *slot);
            self.watch.push(Watch::new(path));
        }
        self.slipway = Some(ids);
        Ok(())
    }
    pub fn training(&self, scene: &mut Scene<'_>, l: &Level, t: &bw_shared::practice::Trial) {
        let [map, mark, guard] = self.slipway.expect("loaded on entry");
        scene.draws.push(Draw::new(map, Mat4::IDENTITY));
        for p in &l.world.map.lights {
            scene.lights.push(PointLight {
                center: p.center,
                color: p.color,
                radius: p.radius,
            })
        }
        for i in 0..bw_shared::practice::LANES {
            let pose = t.pose(l, i);
            let id = if pose.shield { guard } else { mark };
            scene.draws.push(
                Draw::new(id, Mat4::from_translation(pose.feet))
                    .animation(Sample::once("Stand", pose.stand)),
            );
        }
    }
    pub fn refresh(&mut self, g: &mut Graphics, dt: f32) {
        self.check -= dt;
        if self.check <= 0. {
            self.check = 0.7;
            if self.place_file.changed() {
                match Places::load(&self.place_file.file) {
                    Ok(places) => {
                        self.places = places;
                        tracing::info!(count = self.places.count(), "updated map labels");
                    }
                    Err(e) => tracing::warn!("Retaining last valid map labels: {e:#}"),
                }
            }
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
        // Limit mesh replacement and visibility partition work per frame.
        if let Some((id, result)) = self.stream.poll() {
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
        match l.venue {
            Venue::Caldera => scene.lightmap = Some(0),
            Venue::Fjell => {
                scene.lightmap = Some(1);
                scene.sun = Vec3::new(-0.41, 0.71, -0.56).normalize();
                scene.haze = 0.83;
            }
        }
        scene.draws.push(Draw::new(self.map, Mat4::IDENTITY));
        scene.draws.push(
            Draw::new(self.machinery, Mat4::IDENTITY)
                .animation(Sample::repeat("Current", scene.time)),
        );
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
    pose: Option<Arc<Pose>>,
    selected: Option<Kind>,
    previous: Option<Kind>,
    displayed: Option<Kind>,
    pub machine: Machine,
    pub inspect: f32,
    pub zoom: f32,
    pub sway: glam::Vec2,
    pub height: f32,
    pub clock: f32,
    recover: f32,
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
    pub fn use_link(
        &mut self,
        scene: &mut Scene<'static>,
        assets: &Assets,
        link: crate::link::Link,
    ) {
        self.inspect = 0.;
        self.sway = glam::Vec2::ZERO;
        self.recover = 0.17;
        self.machine = Machine::default();
        link.first(scene, assets);
    }
    pub fn weapon(
        &mut self,
        g: &Graphics,
        scene: &mut Scene<'static>,
        p: &Player,
        c: &Catalog,
        assets: &Assets,
        dt: f32,
    ) {
        let kit = p.kit;
        let incoming = kit.kind();
        if self.selected != Some(incoming) {
            self.previous = self
                .displayed
                .filter(|k| !k.grenade() || kit.slots[3].is_some());
            self.selected = Some(incoming);
        }
        let outgoing = self.previous.filter(|&k| k != incoming && kit.draw > 0.21);
        let kind = outgoing.unwrap_or(incoming);
        if self.displayed != Some(kind) {
            self.displayed = Some(kind);
            self.machine = Machine::default();
        }
        let speed = p.body.velocity.with_y(0.).length();
        let s = &c[kind];
        self.clock += dt;
        self.inspect = (self.inspect - dt).max(0.);
        if kit.since_fire < 0.23 || kit.draw > 0. || kit.reload > 0. {
            self.inspect = 0.
        }
        self.recover = if kit.draw > 0. || kit.reload > 0. || kit.since_fire < 0.19 || kit.zoom {
            0.
        } else {
            (self.recover - dt).max(0.)
        };
        let clip = if self.recover > 0. {
            Sample::once("Equip", 0.37 * (1. - self.recover / 0.17))
        } else if outgoing.is_some() {
            Sample::once("Holster", ((0.31 - kit.draw) * 3.7).clamp(0., 0.37))
        } else if kit.draw > 0. {
            let span = if self.previous.is_some() { 0.21 } else { 0.31 };
            let t = (1. - kit.draw / span).clamp(0., 1.);
            if self.previous.is_none_or(|v| v.slot() == kind.slot()) {
                Sample::once("Equip", t * 0.37)
            } else if kind.slot() == 0 {
                Sample::once("Switch", t * 0.3)
            } else {
                Sample::once("Draw", t * 0.37)
            }
        } else if kit.reload > 0. {
            let empty = kit.gun().ammo == 0;
            let total = kit.reload_length(s);
            reload_sample(empty, 1. - kit.reload / total)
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
            if matches!(clip.name, "Fire" | "Switch" | "Equip" | "Draw" | "Holster") {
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
        let id = assets.weapons[kind.index()][0];
        let rig = g.rig(id);
        let sight = rig.socket("Socket.Optic").map_or(0.116, |m| m.w_axis.y);
        let zoom = self.zoom;
        self.sway *= (-11. * dt).exp();
        let offset = pos.lerp(Vec3::new(0., -sight, -0.36), zoom)
            + Vec3::new(self.sway.x, self.sway.y, 0.) * (1. - zoom);
        let rot =
            Quat::from_rotation_y(yaw * (1. - zoom)) * Quat::from_rotation_x(0.072 * (1. - zoom));
        let matrix = Mat4::from_rotation_translation(aim * rot, scene.camera.eye + aim * offset);
        let pose = animated(&mut self.pose, rig, blend, matrix);
        let show = kind != Kind::Marksman || zoom < 0.92;
        if show {
            scene.draws.push(Draw::new(id, matrix).posed(pose).first());
        }
        if kit.since_fire < 0.067
            && kind.index() < 5
            && let Some(slot) = rig.node("Socket.Muzzle")
        {
            let transform = pose.world[slot];
            let muzzle = transform.w_axis.truncate();
            if show {
                scene.draws.push(
                    crate::fx::flare(assets.effects.flare, transform, kit.since_fire).first(),
                );
            }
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
pub fn targets(scene: &mut Scene<'_>, assets: &Assets, range: &Range) {
    for (i, &(hp, t)) in range.targets.iter().enumerate() {
        let scale = if hp == 0 {
            ((t - 1.74) * 3.84).clamp(0., 1.)
        } else {
            1.
        };
        if scale > 0.01 {
            let pos = range.stand(i);
            scene.draws.push(
                Draw::new(
                    assets.target,
                    Mat4::from_scale_rotation_translation(
                        Vec3::new(1., scale, 1.),
                        Quat::from_rotation_y(range.stand_yaw(i)),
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

/// Pose buffers are reused once the preceding frame no longer holds a reference.
pub fn animated<'a>(
    slot: &'a mut Option<Arc<Pose>>,
    rig: &Rig,
    blend: Blend<'_>,
    root: Mat4,
) -> &'a mut Arc<Pose> {
    if slot
        .as_ref()
        .is_some_and(|p| p.world.len() != rig.nodes.len())
    {
        *slot = None;
    }
    let pose = slot.get_or_insert_with(|| Arc::new(rig.rest_pose()));
    Arc::make_mut(pose).evaluate(rig, blend, root);
    pose
}
/// Map game time to the two authored NLA clips. The operator, magazine,
/// first-person arms and arsenal use the same fraction of the configured time.
pub fn reload_sample(empty: bool, fraction: f32) -> Sample<'static> {
    let (name, span) = if empty {
        ("Empty Reload", 1.94)
    } else {
        ("Reload", 1.55)
    };
    Sample::once(name, span * fraction.clamp(0., 1.))
}

/// Anchor the weapon to the right hand before any left-arm IK. The contact
/// target can then follow a moving magazine without creating a feedback loop.
fn held_root(pose: &mut Pose, body: &Rig, base: Mat4, pitch: f32) -> Option<Mat4> {
    let slot = body.node("Weapon")?;
    let hand = body.node("Hand.R")?;
    let bind = body.socket("Weapon")?;
    let pitch = Quat::from_axis_angle(base.x_axis.truncate().normalize(), pitch.clamp(-1.25, 1.25));
    pose.turn(body, base, hand, pitch);
    Some(pose.world[slot] * bind.inverse() * Mat4::from_translation(bind.w_axis.truncate()))
}

/// If the magazine or slide would cross the carrier, let the right shoulder
/// open first. Translate the whole weapon by the achieved wrist displacement.
/// The chest rotates independently during a reload, a flinch and a crouch.
fn support_arm(pose: &mut Pose, body: &Rig, base: Mat4, marker: Mat4, weight: f32) -> Option<Vec3> {
    let chain = body.chain("Hand.L")?;
    let frame = pose.world[body.node("Chest")?] * body.socket("Chest")?.inverse();
    let position = marker.w_axis.truncate();
    let depth = -frame.inverse().transform_point3(position).z;
    // Smooth the first 4 cm of engagement to avoid a kink in the trajectory.
    let overlap = (0.38 - depth).max(0.);
    let advance = if overlap < 0.04 {
        overlap * overlap / 0.08
    } else {
        overlap - 0.02
    };
    let mut shift = Vec3::ZERO;
    if advance > 0.00001
        && let Some(right) = body.chain("Hand.R")
    {
        let [a, b, c] =
            [right.upper, right.middle, right.end].map(|i| pose.world[i].w_axis.truncate());
        let goal = Goal {
            position: c - frame.z_axis.truncate() * advance,
            pole: b - a,
            orientation: None,
            weight,
        };
        pose.solve(body, base, right, goal)?;
        shift = pose.world[right.end].w_axis.truncate() - c;
    }
    // Blender empties use weapon axes. Convert to the left wrist's bind basis
    // so the fingers rotate with the attachment during extraction and cycling.
    let orientation = (marker * body.socket("Hand.L")?)
        .to_scale_rotation_translation()
        .1
        .normalize();
    let goal = Goal {
        position: position + shift,
        pole: frame.transform_vector3(Vec3::new(-1., -0.93, -1.03)),
        orientation: Some(orientation),
        weight,
    };
    pose.solve(body, base, chain, goal)?;
    Some(shift)
}

pub fn mount(
    pose: &mut Pose,
    body: &Rig,
    base: Mat4,
    gun: &Rig,
    pitch: f32,
    contact: f32,
) -> Option<Mat4> {
    let mut matrix = held_root(pose, body, base, pitch)?;
    if contact > 0.
        && let Some(left) = gun.socket("Socket.Left")
        && let Some(shift) = support_arm(pose, body, base, matrix * left, contact)
    {
        matrix.w_axis += shift.extend(0.);
    }
    Some(matrix)
}

/// Evaluate the actual world weapon once. Rendering and the IK solver use the
/// same sample, including when seeking a replay or crossing a LOD boundary.
pub fn mount_reload(
    pose: &mut Pose,
    body: &Rig,
    base: Mat4,
    gun: &Rig,
    pitch: f32,
    action: Sample<'_>,
    buffer: &mut Option<Arc<Pose>>,
) -> Option<Mat4> {
    // Bring the weapon toward chest level during the exchange. Ease in and
    // out before/after contact so the ends match the normal aiming pose.
    let duration = if action.name == "Empty Reload" {
        1.94
    } else {
        1.55
    };
    let edge = (action.seconds.min(duration - action.seconds) / 0.25).clamp(0., 1.);
    let tilt = pitch * (1. - 0.9 * edge * edge * (3. - 2. * edge));
    let mut matrix = held_root(pose, body, base, tilt)?;
    let weapon = animated(buffer, gun, action.into(), matrix);
    if let Some(slot) = gun.node("Socket.Left")
        && let Some(shift) = support_arm(pose, body, base, weapon.world[slot], 1.)
        && shift != Vec3::ZERO
    {
        matrix.w_axis += shift.extend(0.);
        for node in &mut Arc::make_mut(weapon).world {
            node.w_axis += shift.extend(0.);
        }
    }
    Some(matrix)
}

/// Preserve the authored swing height on stairs. The contact ray starts
/// above a walkable step and rejects walls, railings and deep drops.
/// Only the two leg chains are adjusted, so head and weapon stay aligned.
fn step_contacts(pose: &mut Pose, rig: &Rig, base: Mat4, world: &tide_physics::World) {
    let floor = base.w_axis.y;
    for (foot, side) in [("Foot.L", -1.), ("Foot.R", 1.)] {
        let Some(chain) = rig.chain(foot) else {
            continue;
        };
        let ankle = pose.world[chain.end].w_axis.truncate();
        let probe = Vec3::new(ankle.x, floor + 0.32, ankle.z);
        let Some(hit) = world.ray(probe, Vec3::NEG_Y, 0.6) else {
            continue;
        };
        let step = hit.point.y - floor;
        if hit.normal.y < 0.7 || step.abs() < 0.003 || step.abs() > 0.27 {
            continue;
        }
        let goal = Goal {
            position: ankle + Vec3::Y * step,
            pole: base.transform_vector3(Vec3::new(side * 0.28, 0., -1.)),
            orientation: None,
            weight: 1.,
        };
        pose.solve(rig, base, chain, goal);
    }
}
#[derive(Default)]
pub struct Actors {
    machines: [Machine; 10],
    actions: [Machine; 10],
    phase: [f32; 10],
    mounts: [Option<Arc<Pose>>; 10],
    held: [Option<Arc<Pose>>; 10],
    console: Option<Arc<Pose>>,
}
impl Actors {
    #[allow(clippy::too_many_arguments)]
    pub fn append(
        &mut self,
        g: &Graphics,
        scene: &mut Scene<'static>,
        assets: &Assets,
        level: &Level,
        view: &bw_session::View,
        dt: f32,
        spectator: Option<usize>,
    ) {
        let catalog = &level.catalog;
        let f = &view.frame;
        for (i, p) in f.players.iter().enumerate() {
            if Some(i) == spectator || !view.visible[i] || p.name.is_empty() || p.dead_time > 4. {
                continue;
            }
            let dist = scene.camera.eye.distance(p.body.eye());
            let lod = usize::from(dist > 18.);
            let body = assets.operators[p.side as usize][lod];
            let base =
                Mat4::from_rotation_translation(Quat::from_rotation_y(-p.look.yaw), p.body.feet);
            let sec = f.tick as f32 * view.rules.dt() + i as f32 * 0.23;
            let v = Quat::from_rotation_y(p.look.yaw) * p.body.velocity;
            let kind = p.kit.kind();
            let reload = (1. - p.kit.reload / p.kit.reload_length(&catalog[kind])).clamp(0., 1.);
            let rig = g.rig(body);
            let speed = v.x.hypot(v.z);
            let lateral = v.x.abs() > v.z.abs();
            let clip = if !p.alive() {
                Sample::once("Death", p.dead_time)
            } else if !p.body.grounded {
                Sample::once("Jump", (5.36 - v.y) / 17.9)
            } else if speed > 0.32 {
                // Base the stride phase on travel, not the user's frame rate.
                let (name, metres) = if p.body.crouched {
                    if lateral {
                        (if v.x > 0. { "Crouch.R" } else { "Crouch.L" }, 0.48)
                    } else {
                        ("Crouch.Walk", 0.8)
                    }
                } else if lateral {
                    (if v.x > 0. { "Strafe.R" } else { "Strafe.L" }, 0.55)
                } else if speed > 3.1 {
                    ("Run", 1.78)
                } else {
                    ("Walk", 1.)
                };
                let sign = if !lateral && v.z > 0. { -1. } else { 1. };
                self.phase[i] = (self.phase[i] + sign * speed * dt / metres).rem_euclid(1.);
                let duration = rig.clip(name).map_or(1., |c| c.duration);
                Sample::repeat(name, self.phase[i] * duration)
            } else if p.body.crouched {
                Sample::repeat("Crouch", sec)
            } else {
                Sample::repeat("Idle", sec)
            };
            let link = crate::link::Link::active(f.status, p.id).filter(|_| p.alive());
            let action = if !p.alive() || link.is_some() {
                Sample::default()
            } else if p.kit.reload > 0. {
                reload_sample(false, reload)
            } else if p.kit.draw > 0. {
                Sample::once("Switch", 0.36 - p.kit.draw)
            } else if p.kit.since_fire < 0.19 {
                Sample::once("Fire", p.kit.since_fire)
            } else {
                Sample::default()
            };
            let blend = self.machines[i].set(clip, dt, 0.095);
            let upper = self.actions[i].set(action, dt, 0.047);
            let hue = match i % 5 {
                1 => Vec4::new(0.82, 0.93, 0.84, 1.),
                2 => Vec4::new(1., 0.87, 0.78, 1.),
                3 => Vec4::new(0.79, 0.91, 1., 1.),
                4 => Vec4::new(0.84, 0.8, 0.8, 1.),
                _ => Vec4::ONE,
            };
            let posed = animated(&mut self.mounts[i], rig, blend, base);
            if p.alive()
                && let Some(chest) = rig.node("Chest")
            {
                let pose = Arc::make_mut(posed);
                pose.overlay(rig, base, chest, upper, 1.);
                if p.hurt > 0.06 {
                    pose.overlay(
                        rig,
                        base,
                        chest,
                        Sample::once("Hurt", 0.36 - p.hurt).into(),
                        0.66,
                    );
                }
            }
            if lod == 0 && p.alive() && p.body.grounded {
                step_contacts(Arc::make_mut(posed), rig, base, &level.world);
            }
            if let Some(link) = link {
                let id = assets.link[1];
                let (transform, panel) = link.place(
                    g.rig(id),
                    &mut self.console,
                    rig,
                    Arc::make_mut(posed),
                    base,
                );
                scene
                    .draws
                    .push(Draw::new(body, base).posed(posed).tint(hue));
                scene.draws.push(Draw::new(id, transform).posed(panel));
                continue;
            }
            let wid = assets.weapons[kind.index()][1 + lod];
            let gun = g.rig(wid);
            let reloading = p.alive() && p.kit.reload > 0.;
            let pitch = if p.alive() { p.look.pitch } else { 0. };
            let weapon = if reloading {
                let empty = p.kit.gun().ammo == 0;
                let action = reload_sample(empty, reload);
                mount_reload(
                    Arc::make_mut(posed),
                    rig,
                    base,
                    gun,
                    pitch,
                    action,
                    &mut self.held[i],
                )
            } else {
                mount(
                    Arc::make_mut(posed),
                    rig,
                    base,
                    gun,
                    pitch,
                    if p.alive() { 1. } else { 0. },
                )
            };
            scene
                .draws
                .push(Draw::new(body, base).posed(posed).tint(hue));
            let Some(weapon) = weapon.filter(|_| p.dead_time <= 0.85) else {
                continue;
            };
            let draw = Draw::new(wid, weapon);
            scene
                .draws
                .push(if reloading && let Some(pose) = &self.held[i] {
                    draw.posed(pose)
                } else if p.kit.since_fire < 0.21 {
                    draw.animation(Sample::once("Fire", p.kit.since_fire))
                } else {
                    draw
                });
            if p.kit.since_fire < 0.08
                && kind.index() < 5
                && let Some(muzzle) = gun.socket("Socket.Muzzle")
            {
                let flare = weapon * muzzle;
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

#[cfg(test)]
mod tests {
    use super::*;
    fn model(name: &str) -> Rig {
        Model::load(format!("../../assets/models/{name}.glb"))
            .unwrap()
            .rig
    }
    #[test]
    fn machine_rotors_share_a_seamless_cycle_without_pivot_drift() {
        let rig = model("caldera_drive");
        let duration = rig.clip("Current").unwrap().duration;
        assert!((duration - 6.).abs() < 0.001);
        let mut pose = rig.rest_pose();
        let initial = pose.world.clone();
        pose.evaluate(&rig, Sample::once("Current", 0.375).into(), Mat4::IDENTITY);
        let mut rotating = 0;
        let launch = rig.node("Sounding_14").unwrap();
        for (index, (p, q)) in initial.iter().zip(&pose.world).enumerate() {
            if index == launch {
                let rest = p.w_axis.truncate();
                assert!(rest.abs_diff_eq(Vec3::new(-42.34, -2.45, 8.), 0.0001));
                assert!((q.w_axis.y - rest.y) > 0.045);
                assert!((q.x_axis.y.abs()) > 0.012);
                continue;
            }
            assert!(p.w_axis.abs_diff_eq(q.w_axis, 1e-4));
            rotating += usize::from(!p.abs_diff_eq(*q, 0.1));
        }
        assert_eq!(rotating, 12);
        pose.evaluate(
            &rig,
            Sample::once("Current", duration).into(),
            Mat4::IDENTITY,
        );
        assert!(
            initial
                .iter()
                .zip(pose.world)
                .all(|(rest, end)| rest.abs_diff_eq(end, 0.001))
        );
    }
    #[test]
    fn imported_fire_track_moves_muzzle_with_barrel() {
        for gun in ["rift", "quarry", "aster", "flux", "kestrel"] {
            let rig = model(gun);
            let mut pose = rig.rest_pose();
            let id = rig.node("Socket.Muzzle").unwrap();
            let bind = rig.socket("Socket.Muzzle").unwrap();
            assert!(bind.abs_diff_eq(pose.world[id], 1e-5));
            pose.evaluate(&rig, Sample::once("Fire", 0.034).into(), Mat4::IDENTITY);
            assert!(pose.world[id].w_axis.distance(bind.w_axis) > 0.02);
            assert!(rig.socket("Socket.Optic").unwrap().w_axis.y > 0.);
        }
    }
    #[test]
    fn baked_reloads_preserve_support_grip_and_wrist_seams() {
        // Half-key samples also exercise shortest-arc rotation interpolation
        // between the Blender keys. +Y of the sleeve bone points to the elbow.
        for gun in ["rift", "aster", "kestrel", "flux", "quarry"] {
            let rig = model(gun);
            let mut pose = rig.rest_pose();
            let [grip, marker] = ["Grip.L", "Socket.Load"].map(|s| rig.node(s).unwrap());
            let wrists = ["L", "R"].map(|side| {
                ["Palm", "Sleeve"].map(|part| rig.node(&format!("{part}.{side}")).unwrap())
            });
            for clip in ["Reload", "Empty Reload"] {
                let first = if gun == "quarry" { 0 } else { 18 };
                let last = if gun == "quarry" { 74 } else { 68 };
                let duration = rig.clip(clip).unwrap().duration;
                for k in 0..=(duration * 60.).round() as i32 {
                    let t = k as f32 / 60.;
                    pose.evaluate(&rig, Sample::once(clip, t).into(), Mat4::IDENTITY);
                    if (first..=last).contains(&k) {
                        let actual = pose.world[grip];
                        let desired = pose.world[marker];
                        let gap = actual.w_axis.distance(desired.w_axis);
                        assert!(gap < 0.0006, "{gun} {clip} {t}: hand gap {gap}");
                        assert!(
                            actual.abs_diff_eq(desired, 0.002),
                            "{gun} {clip} {t}: hand twist"
                        );
                    }
                    for [palm, sleeve] in wrists {
                        let arm = pose.world[sleeve];
                        let joint = pose.world[palm].w_axis.distance(arm.w_axis);
                        assert!(joint < 0.00005, "{gun} {clip} {t}: wrist gap {joint}");
                        let axis = arm.y_axis.truncate();
                        assert!(
                            axis.z > 0.05 && axis.y < -0.02,
                            "{gun} {clip} {t}: elbow {axis}"
                        );
                    }
                }
            }
        }
    }

    #[test]
    fn imported_rigs_share_weapon_and_glove_contacts() {
        for suit in ["cinder", "sounder", "cinder_lod", "sounder_lod"] {
            let rig = model(suit);
            let mut pose = rig.rest_pose();
            let chain = rig.chain("Hand.L").unwrap();
            let base = Mat4::from_rotation_translation(
                Quat::from_rotation_y(1.73),
                Vec3::new(24., 1.26, -3.),
            );
            for gun in ["rift_world", "aster_world", "quarry_lod", "flux_lod"] {
                let weapon = model(gun);
                for angle in [-0.6, 0., 0.6] {
                    pose.evaluate(&rig, Sample::repeat("Idle", 0.38).into(), base);
                    let before = pose.world[chain.middle]
                        .w_axis
                        .distance(pose.world[chain.end].w_axis);
                    let w = mount(&mut pose, &rig, base, &weapon, angle, 1.).unwrap();
                    let after = pose.world[chain.middle]
                        .w_axis
                        .distance(pose.world[chain.end].w_axis);
                    let contact = (w * weapon.socket("Socket.Left").unwrap()).w_axis;
                    let gap = contact.distance(pose.world[chain.end].w_axis);
                    assert!(gap < 0.002, "{suit}/{gun} pitch {angle}: {gap}");
                    assert!((after - before).abs() < 1e-5);
                }
            }
        }
    }

    // Rest-space boxes follow the three front pockets, radio pouch, upper
    // plate and torso in blender/scripts/fieldkit.py. Use a tapered sleeve
    // from the padded elbow to the cuff, sampled along the forearm.
    fn sleeve_clearance(elbow: Vec3, hand: Vec3) -> f32 {
        let carrier = [
            ([-0.152, 1.051, -0.221], [0.152, 1.21, -0.13]),
            ([-0.222, 1.05, -0.158], [-0.144, 1.24, -0.05]),
            ([-0.184, 1.195, -0.202], [0.184, 1.38, -0.11]),
            ([-0.2, 1.18, -0.136], [0.2, 1.39, 0.075]),
        ];
        let mut gap = f32::INFINITY;
        for i in 0..=16 {
            let t = i as f32 / 16.;
            let pos = elbow.lerp(hand, t);
            let radius = 0.074 - 0.028 * t;
            for (low, high) in carrier {
                gap = gap.min(pos.distance(pos.clamp(low.into(), high.into())) - radius);
            }
        }
        gap
    }

    #[test]
    fn operator_wrist_tracks_moving_parts_without_stretching_either_link() {
        let base =
            Mat4::from_rotation_translation(Quat::from_rotation_y(1.73), Vec3::new(24., 1.26, -3.));
        let mut worst = [0.0f32; 4];
        let mut min_gap = f32::INFINITY;
        for suit in ["cinder", "sounder", "cinder_lod", "sounder_lod"] {
            let rig = model(suit);
            let mut pose = rig.rest_pose();
            let chest = rig.node("Chest").unwrap();
            let arm = rig.chain("Hand.L").unwrap();
            let segments = |pose: &Pose| {
                let [a, b, c] = [arm.upper, arm.middle, arm.end].map(|i| pose.world[i].w_axis);
                [a.distance(b), b.distance(c)]
            };
            let rest = segments(&pose);
            let chest_bind = rig.socket("Chest").unwrap();
            let grip = rig.node("Weapon").unwrap();
            let quality = if suit.ends_with("_lod") {
                "lod"
            } else {
                "world"
            };
            let mut held = None;
            for name in ["rift", "aster", "kestrel", "flux", "quarry"] {
                let gun = model(&format!("{name}_{quality}"));
                let left = gun.node("Socket.Left").unwrap();
                let load = gun.node("Socket.Load").unwrap();
                let pump = name == "quarry";
                for (clip, duration) in [("Reload", 1.55), ("Empty Reload", 1.94)] {
                    for pitch in [-1.54, -0.9, -0.6, 0., 0.6, 0.9, 1.54] {
                        let mut last_elbow: Option<Vec3> = None;
                        for n in 0..=(duration * 60.0f32).ceil() as u32 {
                            let t = (n as f32 / 60.).min(duration);
                            pose.evaluate(&rig, Sample::repeat("Idle", 0.38).into(), base);
                            pose.overlay(
                                &rig,
                                base,
                                chest,
                                Sample::once("Reload", 1.55 * t / duration).into(),
                                1.,
                            );
                            let mounted = mount_reload(
                                &mut pose,
                                &rig,
                                base,
                                &gun,
                                pitch,
                                Sample::once(clip, t),
                                &mut held,
                            )
                            .unwrap();
                            for (length, expected) in segments(&pose).into_iter().zip(rest) {
                                assert!((length - expected).abs() < 1e-5);
                            }
                            let weapon = &held.as_ref().unwrap().world;
                            let hand = pose.world[arm.end];
                            let target = weapon[left];
                            assert!(mounted.w_axis.distance(pose.world[grip].w_axis) < 0.00002);
                            let chest_space = chest_bind * pose.world[chest].inverse();
                            let elbow = (chest_space * pose.world[arm.middle]).w_axis.truncate();
                            let wrist = (chest_space * hand).w_axis.truncate();
                            let clearance = sleeve_clearance(elbow, wrist);
                            assert!(
                                clearance > 0.005,
                                "{suit}/{name} {clip} pitch {pitch} frame {n}: sleeve clearance {clearance}"
                            );
                            min_gap = min_gap.min(clearance);
                            if let Some(prev) = last_elbow {
                                assert!(
                                    prev.distance(elbow) < 0.04,
                                    "elbow discontinuity {name} {clip} {n}"
                                );
                            }
                            last_elbow = Some(elbow);
                            let gap = target.w_axis.distance(hand.w_axis);
                            if gap > worst[0] {
                                worst[0] = gap;
                                if gap > 0.002 {
                                    println!(
                                        "Max wrist error {suit}/{name} {clip} {pitch} frame {n} {gap:.5}"
                                    );
                                }
                            }
                            let orientation =
                                |mat: Mat4| mat.to_scale_rotation_translation().1.normalize();
                            let wrist = orientation(target * rig.socket("Hand.L").unwrap());
                            worst[1] = worst[1].max(wrist.angle_between(orientation(hand)).abs());
                            let part = if (pump && n <= 74) || (!pump && (18..=68).contains(&n)) {
                                load
                            } else if !pump && clip == "Empty Reload" && (88..=102).contains(&n) {
                                gun.node("Socket.Cycle").unwrap()
                            } else {
                                continue;
                            };
                            let marker = weapon[part];
                            worst[2] = worst[2].max(marker.w_axis.distance(target.w_axis));
                            worst[3] = worst[3]
                                .max(orientation(marker).angle_between(orientation(target)).abs());
                        }
                    }
                }
            }
        }
        println!(
            "Maximum wrist and marker errors (m/rad): {worst:?}, minimum sleeve gap {min_gap} m"
        );
        assert!(worst[0] < 0.002 && worst[1] < 0.002 && worst[2] < 0.002 && worst[3] < 0.003);
    }

    #[test]
    fn stride_cycles_keep_stance_and_support_independent_actions() {
        for suit in ["cinder", "sounder", "cinder_lod", "sounder_lod"] {
            let rig = model(suit);
            let mut pose = rig.rest_pose();
            let [left, right, hips, chest, weapon] =
                ["Foot.L", "Foot.R", "Pelvis", "Chest", "Weapon"].map(|x| rig.node(x).unwrap());
            let floor = pose.world[left].w_axis.y;
            for clip in [
                "Walk",
                "Run",
                "Strafe.L",
                "Strafe.R",
                "Crouch",
                "Crouch.Walk",
                "Crouch.L",
                "Crouch.R",
            ] {
                let duration = rig.clip(clip).unwrap().duration;
                let ticks = (30. * duration).round() as usize;
                let mut aerial = 0;
                for i in 0..=ticks {
                    pose.evaluate(
                        &rig,
                        Sample::once(clip, duration * (i as f32 / ticks as f32)).into(),
                        Mat4::IDENTITY,
                    );
                    let planted = pose.world[left].w_axis.y.min(pose.world[right].w_axis.y) - floor;
                    let limit = if clip == "Run" { 0.055 } else { 0.006 };
                    assert!(
                        (-0.006..limit).contains(&planted),
                        "{suit}/{clip} frame {i} contact {planted}"
                    );
                    aerial += usize::from(planted > 0.012);
                    let low = [left, right, hips].map(|j| pose.world[j]);
                    let grip = pose.world[weapon].w_axis;
                    pose.overlay(
                        &rig,
                        Mat4::IDENTITY,
                        chest,
                        Sample::once("Reload", 0.775).into(),
                        1.,
                    );
                    assert_eq!(low, [left, right, hips].map(|j| pose.world[j]));
                    assert!(pose.world[weapon].w_axis.distance(grip) > 0.05);
                }
                assert_eq!(clip == "Run", aerial > 0);
            }
        }
    }
    #[test]
    fn stair_contact_keeps_the_other_foot_and_upper_body_still() {
        use tide_physics::{Map, Solid, Surface, World};
        let world = World::new(Map {
            solids: vec![
                Solid {
                    center: Vec3::new(0., -0.2, 0.),
                    size: Vec3::new(4., 0.4, 4.),
                    surface: Surface::Stone,
                },
                Solid {
                    center: Vec3::new(0.5, 0.09, 0.),
                    size: Vec3::new(1., 0.18, 1.),
                    surface: Surface::Metal,
                },
            ],
            ..Default::default()
        });
        let rig = model("sounder");
        let mut pose = rig.rest_pose();
        let [left, right, head] = ["Foot.L", "Foot.R", "Head"].map(|x| rig.node(x).unwrap());
        let bind = pose.world.clone();
        step_contacts(&mut pose, &rig, Mat4::IDENTITY, &world);
        assert!(
            pose.world[right]
                .abs_diff_eq(Mat4::from_translation(Vec3::Y * 0.18) * bind[right], 0.0001)
        );
        assert_eq!(pose.world[left], bind[left]);
        assert_eq!(pose.world[head], bind[head]);
    }
}
