mod document;
mod panels;
mod process;
mod viewport;
use anyhow::{Context, Result};
use breakwater::{
    content::{Actors, Assets},
    fx::Fx,
};
use bw_bots::{Difficulty, Squad};
use bw_modes::Rules;
use bw_session::View;
use bw_shared::{Level, Objects, arena::Arena};
use document::Document;
use glam::Vec3;
use process::Tasks;
use serde::Deserialize;
use std::{
    path::{Path, PathBuf},
    sync::Arc,
    time::Instant,
};
use tide_assets::{Model, Watch};
use tide_core::{Camera, Clock, Look, asset_dir};
use tide_input::{Input, Key};
use tide_nav::NavMesh;
use tide_profiler::Profiler;
use tide_renderer::{Graphics, Scene, Settings};
use tide_scene::Node;
use tide_ui::Console;
use winit::{
    application::ApplicationHandler,
    dpi::PhysicalSize,
    event::{DeviceEvent, DeviceId, MouseButton, WindowEvent},
    event_loop::{ActiveEventLoop, ControlFlow, EventLoop},
    window::{Window, WindowId},
};
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
enum Tool {
    #[default]
    Scene,
    Assets,
    Weapon,
    Hitbox,
    Effects,
}
#[derive(Default)]
struct Args {
    venue: bw_shared::Venue,
    capture: Option<PathBuf>,
    frames: u32,
    asset: Option<String>,
    tool: Tool,
    play: bool,
    nav: bool,
    server: bool,
    width: u32,
    height: u32,
    preset: Option<tide_renderer::Preset>,
}
#[derive(Deserialize, Clone)]
struct Entry {
    file: String,
    triangles: usize,
    clips: Vec<(String, f32)>,
    sphere: [f32; 4],
}
struct Preview {
    file: Watch,
    index: usize,
    model: usize,
    clip: usize,
    clock: f32,
    playing: bool,
    orbit: f32,
    tilt: f32,
    zoom: f32,
    materials: Vec<tide_assets::material::Region>,
}
impl Args {
    fn parse() -> Result<Self> {
        let mut r = Self {
            width: 1440,
            height: 810,
            ..Default::default()
        };
        let mut it = std::env::args().skip(1);
        while let Some(arg) = it.next() {
            let mut val = || it.next().with_context(|| format!("missing argument {arg}"));
            match arg.as_str() {
                "--map" => r.venue = val()?.parse()?,
                "--capture" => r.capture = Some(val()?.into()),
                "--frames" => r.frames = val()?.parse()?,
                "--asset" => {
                    r.asset = Some(val()?);
                    r.tool = Tool::Assets;
                }
                "--weapon" => r.tool = Tool::Weapon,
                "--hitbox" => r.tool = Tool::Hitbox,
                "--fx" => r.tool = Tool::Effects,
                "--play" => r.play = true,
                "--nav" => r.nav = true,
                "--server" => r.server = true,
                "--preset" => {
                    r.preset = Some(
                        tide_renderer::Preset::ALL
                            .into_iter()
                            .find({
                                let name = val()?;
                                move |x| format!("{x:?}").eq_ignore_ascii_case(&name)
                            })
                            .context("unknown preset")?,
                    )
                }
                "--size" => {
                    let s = val()?;
                    let (w, h) = s.split_once('x').context("WIDTHxHEIGHT")?;
                    r.width = w.parse()?;
                    r.height = h.parse()?;
                }
                _ => anyhow::bail!("Unknown argument {arg}"),
            }
        }
        if r.capture.is_some() && r.frames == 0 {
            r.frames = 5;
        }
        Ok(r)
    }
}
impl Preview {
    fn load(
        g: &mut Graphics,
        doc: &Document,
        entry: &mut Entry,
        index: usize,
        handle: Option<usize>,
    ) -> Result<Self> {
        let path = doc.root.join(&entry.file);
        let mut model = Model::load(&path)?;
        doc.data.palette.apply(&mut model);
        let center = (model.min + model.max) * 0.5;
        entry.sphere = center.extend(center.distance(model.max)).to_array();
        entry.clips = model
            .rig
            .clips
            .iter()
            .map(|c| (c.name.clone(), c.duration))
            .collect();
        entry.triangles = model.indices.len() / 3;
        let mut materials = model.regions.clone();
        materials.sort_by_key(|r| r.name.clone());
        materials.dedup_by(|a, b| a.name == b.name);
        let id = if let Some(id) = handle {
            g.replace(id, model);
            id
        } else {
            g.add(model)
        };
        Ok(Self {
            file: Watch::new(path),
            index,
            model: id,
            clock: 0.,
            playing: true,
            clip: 0,
            tilt: 0.05,
            orbit: if entry.file.contains("cinder") || entry.file.contains("sounder") {
                2.7
            } else {
                1.32
            },
            zoom: 1.,
            materials,
        })
    }
}
struct Playtest {
    sim: Arena,
    brain: Squad,
    clock: Clock,
    paused: bool,
}
#[derive(Debug)]
enum Action {
    Play,
    Pause,
    Stop,
    Save,
    Reload,
    Bake,
    View(usize),
    Refresh,
    Focus,
    Undo(bool),
    Host,
    Client,
    Build(bool),
    Emit,
    Command(String),
    Quit,
}
struct Studio {
    doc: Document,
    level: Level,
    nav: NavMesh,
    assets: Assets,
    actors: Actors,
    play: Option<Playtest>,
    effects: Fx,
    entries: Vec<Entry>,
    preview: Preview,
    tasks: Tasks,
    console: Console,
    tool: Tool,
    pick: Node,
    camera: Camera,
    filter: String,
    material: usize,
    weapon: usize,
    overlay: bool,
    navigation: bool,
    show_boxes: bool,
    viewport_hovered: bool,
    follow: Option<usize>,
    action: Option<Action>,
    log_open: bool,
    quit: bool,
    confirm: Option<Action>,
    profiler: Profiler,
    stats: tide_renderer::Stats,
    check: f32,
    elapsed: f32,
}
impl Studio {
    fn new(g: &mut Graphics, root: &Path, args: &Args) -> Result<Self> {
        let doc = Document::load(root, args.venue)?;
        let (level, bake) = doc.data.snapshot()?;
        let assets = Assets::load_at(g, root, &doc.data.weapons, args.venue)?;
        let effects = Fx::new(root, assets.effects)?;
        let mut entries: Vec<Entry> = serde_json::from_slice(
            &std::fs::read(root.join("catalog.json"))
                .context("Run asset-compiler before the editor")?,
        )?;
        let asset = args.asset.as_deref().unwrap_or(match args.tool {
            Tool::Hitbox => "sounder",
            Tool::Weapon => "rift_world",
            _ => "rift",
        });
        let index = entries
            .iter()
            .position(|e| {
                e.file == asset || Path::new(&e.file).file_stem().is_some_and(|x| x == asset)
            })
            .context("preview asset not found")?;
        let preview = Preview::load(g, &doc, &mut entries[index], index, None)?;
        let mut console = Console::default();
        console.log(format!(
            "{}    /    {} моделей    /    {} маршрутов    /    {}",
            level.world.map.name,
            entries.len(),
            bake.routes,
            g.adapter
        ));
        console
            .log("ПКМ + WASD   ·   Q / E высота   ·   F фокус   ·   Ctrl+S сохранить   ·   help");
        let mut s = Self {
            doc,
            level,
            nav: bake.nav,
            assets,
            actors: Default::default(),
            effects,
            entries,
            preview,
            tasks: Tasks::new(args.venue),
            console,
            play: None,
            pick: Node(tide_scene::Kind::Site, 0),
            camera: Camera {
                eye: Vec3::new(-3.4, 27.5, 34.),
                look: Look {
                    yaw: 0.042,
                    pitch: -0.685,
                },
                fov_y: 59_f32.to_radians(),
            },
            filter: String::new(),
            tool: args.tool,
            material: 0,
            weapon: 0,
            overlay: true,
            navigation: args.nav,
            show_boxes: false,
            viewport_hovered: false,
            follow: None,
            action: None,
            log_open: true,
            quit: false,
            confirm: None,
            profiler: Default::default(),
            stats: g.stats,
            check: 0.,
            elapsed: 0.,
        };
        if args.server {
            s.run(g, Action::Host)?;
        }
        if args.play {
            s.run(g, Action::Play)?;
        }
        if args.tool == Tool::Effects {
            s.run(g, Action::Emit)?;
        }
        Ok(s)
    }
    fn status(&mut self, g: &mut Graphics, op: Action) {
        if let Err(e) = self.run(g, op) {
            tracing::warn!(error=%e,"studio operation failed");
            self.console.log(format!("Ошибка  /  {e:#}"));
            self.log_open = true;
        }
    }
    fn run(&mut self, g: &mut Graphics, op: Action) -> Result<()> {
        if !matches!(op, Action::Refresh | Action::Command(_)) {
            tracing::info!(?op, "studio action");
        }
        match op {
            Action::Quit => self.quit = true,
            Action::Undo(redo) => {
                self.doc.undo(redo);
                self.run(g, Action::Refresh)?;
            }
            Action::View(i) => {
                self.preview = Preview::load(
                    g,
                    &self.doc,
                    &mut self.entries[i],
                    i,
                    Some(self.preview.model),
                )?;
                self.material = 0;
            }
            Action::Refresh => {
                let p = &self.preview;
                let mut model = Model::load(&p.file.file)?;
                self.doc.data.palette.apply(&mut model);
                g.replace(p.model, model);
            }
            Action::Reload => {
                let doc = Document::load(&self.doc.root, self.doc.data.venue)?;
                let (level, bake) = doc.data.snapshot()?;
                self.doc = doc;
                self.level = level;
                self.nav = bake.nav;
                self.play = None;
                self.run(g, Action::View(self.preview.index))?;
                self.console.log("Проект перечитан с диска");
            }
            Action::Save | Action::Bake | Action::Play => {
                let (level, bake) = if matches!(op, Action::Save) {
                    self.doc.save()?
                } else {
                    self.doc.data.snapshot()?
                };
                self.level = level;
                self.nav = bake.nav;
                self.play = None;
                self.actors = Default::default();
                self.console.log(format!(
                    "{}    /    {} маршрутов    /    {} ячеек",
                    if matches!(op, Action::Save) {
                        "Изменения записаны"
                    } else {
                        "Данные проверены"
                    },
                    bake.routes,
                    self.nav.cells().count()
                ));
                if matches!(op, Action::Play) {
                    let rules = Rules {
                        buy: 1.5,
                        ..Default::default()
                    };
                    self.play = Some(Playtest {
                        sim: Arena::new(&self.level, rules),
                        brain: Squad::new(Difficulty::Operator),
                        clock: Clock::new(rules.hz),
                        paused: false,
                    });
                    self.tool = Tool::Scene;
                    self.effects.reset();
                }
            }
            Action::Stop => {
                self.play = None;
                self.follow = None;
                self.effects.reset();
            }
            Action::Pause => {
                if let Some(p) = &mut self.play {
                    p.paused = !p.paused;
                } else {
                    self.preview.playing = !self.preview.playing;
                }
            }
            Action::Host => self.console.log(self.tasks.server()?),
            Action::Client => self.tasks.client()?,
            Action::Build(assets) => {
                self.tasks.start_build(assets)?;
                self.console.log("Сборка запущена");
            }
            Action::Focus => {
                if let Some(p) = self.pick.position(&self.doc.data.map) {
                    self.camera.eye = p + Vec3::new(1.5, 3.2, 5.);
                    self.camera.look = Look::aim(p - self.camera.eye);
                }
            }
            Action::Emit => {
                self.effects.tune(self.doc.data.effects.validate()?);
                let p = Vec3::new(1.72, 1.66, 7.05);
                self.camera.eye = p + Vec3::new(0.5, 0.18, 3.18);
                self.camera.look = Look::aim(p - self.camera.eye);
                self.effects.event(
                    self.camera,
                    0,
                    bw_shared::Event::Impact {
                        source: 0,
                        point: p,
                        normal: Vec3::Z,
                        surface: tide_physics::Surface::Metal,
                    },
                );
            }
            Action::Command(s) => {
                let action = match s.as_str() {
                    "play" => Action::Play,
                    "pause" => Action::Pause,
                    "stop" => Action::Stop,
                    "save" => Action::Save,
                    "nav" => Action::Bake,
                    "undo" => Action::Undo(false),
                    "redo" => Action::Undo(true),
                    "build" => Action::Build(false),
                    "assets" => Action::Build(true),
                    "server" => Action::Host,
                    "test" => Action::Client,
                    "focus" => Action::Focus,
                    "stats" => {
                        self.console.log(format!(
                            "{:?} / {:?}",
                            self.stats,
                            self.profiler.summary()
                        ));
                        return Ok(());
                    }
                    _ => {
                        self.console.log("play   pause   stop   test   save   undo   redo   focus   nav   build   assets   server   stats");
                        return Ok(());
                    }
                };
                return self.run(g, action);
            }
        }
        Ok(())
    }
    fn tick(&mut self, g: &mut Graphics, input: &mut Input, dt: f32) {
        self.stats = g.stats;
        if let Some(op) = self.action.take() {
            self.status(g, op)
        }
        self.tasks.poll(&mut self.console);
        self.check -= dt;
        if self.check <= 0. && self.play.is_none() {
            self.check = 0.7;
            if self.doc.external() {
                if self.doc.conflict {
                    self.console
                        .log("На диске есть изменения. F5 для загрузки.")
                } else {
                    self.status(g, Action::Reload);
                }
            }
            if self.preview.file.changed() {
                self.status(g, Action::View(self.preview.index))
            }
        }
        self.assets.refresh(g, dt);
        if !g.gui.wants_keyboard_input() {
            if input.take(Key::F6) {
                self.status(
                    g,
                    if self.play.is_some() {
                        Action::Stop
                    } else {
                        Action::Play
                    },
                )
            }
            if input.take(Key::F5) {
                if self.doc.dirty {
                    self.confirm = Some(Action::Reload)
                } else {
                    self.status(g, Action::Reload)
                }
            }
            if input.take(Key::KeyF) {
                self.status(g, Action::Focus);
            }
        }
        input.end_frame();
        self.elapsed += dt;
        if self.preview.playing {
            self.preview.clock += dt;
        }
        if input.captured {
            input.adjust(&mut self.camera.look, 1.8);
            let axis = input.axis();
            let height = (input.down(Key::KeyE) as i32 - input.down(Key::KeyQ) as i32) as f32;
            let speed = if input.down(Key::ShiftLeft) { 24. } else { 8. };
            self.camera.eye += dt
                * speed
                * (self.camera.look.rotation() * Vec3::new(axis.x, 0., -axis.y) + Vec3::Y * height);
        }
        if self.play.as_ref().is_none_or(|p| !p.paused) {
            self.effects.tick(&self.level, dt);
            if let Some(p) = &mut self.play {
                for _ in 0..p.clock.advance(dt as f64) {
                    let commands = p.brain.update(&self.level, &self.nav, &mut p.sim);
                    p.sim.step(&self.level, commands, [0; 10]);
                    for &e in &p.sim.events {
                        self.effects.event(self.camera, u8::MAX, e);
                    }
                }
            }
        }
    }
    fn inspecting(&self) -> bool {
        matches!(self.tool, Tool::Assets | Tool::Weapon | Tool::Hitbox)
    }
    fn scene<'a>(&mut self, g: &Graphics, clip: &'a str, dt: f32) -> Scene<'a> {
        if self.inspecting() {
            let p = &self.preview;
            let [x, y, z, r] = self.entries[p.index].sphere;
            let focus = Vec3::new(x, y, z);
            let look = Look {
                yaw: p.orbit,
                pitch: p.tilt,
            };
            let dist = r * p.zoom * 3.45;
            let camera = Camera {
                eye: focus - look.forward() * dist,
                look,
                fov_y: 49_f32.to_radians(),
            };
            let mut scene = Scene::new(camera, self.elapsed);
            let sample = tide_animation::Sample::once(clip, p.clock);
            scene
                .draws
                .push(tide_renderer::Draw::new(p.model, glam::Mat4::IDENTITY).animation(sample));
            scene.lights.push(tide_renderer::PointLight {
                center: focus + (camera.eye - focus) * 0.44 + Vec3::Y * r,
                color: Vec3::new(1.17, 1.46, 1.59),
                radius: 4. * r,
            });
            return scene;
        }
        let mut cam = self.camera;
        if let (Some(test), Some(id)) = (&self.play, self.follow) {
            let p = &test.sim.frame.players[id];
            cam.eye = p.body.eye();
            cam.look = p.look;
        }
        let mut s = Scene::new(cam, self.elapsed);
        if let Some(test) = &self.play {
            let view = View {
                waiting_for: 0,
                id: 0,
                frame: test.sim.frame.clone(),
                visible: [true; 10],
                rules: test.sim.rules,
                stats: Default::default(),
                instant: Instant::now(),
            };
            self.assets.world(&mut s, &self.level, &view.frame.objects);
            self.actors.append(
                g,
                &mut s,
                &self.assets,
                &self.level,
                &view,
                if test.paused { 0. } else { dt },
                self.follow,
            );
        } else {
            self.assets.world(&mut s, &self.level, &Objects::default());
            s.lights.clear();
            s.lights.extend(
                self.doc
                    .data
                    .map
                    .lights
                    .iter()
                    .map(|l| tide_renderer::PointLight {
                        center: l.center,
                        color: l.color,
                        radius: l.radius,
                    }),
            );
        }
        self.effects.append(&mut s);
        s
    }
}

struct Workspace {
    g: Graphics,
    studio: Studio,
    input: Input,
    frame: u32,
    now: Instant,
}
impl Workspace {
    fn new(ev: &ActiveEventLoop, args: &Args) -> Result<Self> {
        let root = asset_dir();
        let win = Arc::new(
            ev.create_window(
                Window::default_attributes()
                    .with_title("TIDE    /    Breakwater Studio")
                    .with_inner_size(PhysicalSize::new(args.width, args.height))
                    .with_min_inner_size(PhysicalSize::new(960, 540)),
            )?,
        );
        let mut g = Graphics::new(
            win,
            &root,
            Settings::preset(args.preset.unwrap_or(tide_renderer::Preset::Low)),
        )?;
        tide_ui::configure(&g.gui, &root)?;
        let studio = Studio::new(&mut g, &root, args)?;
        if args.capture.is_some() {
            g.prewarm()?;
        }
        Ok(Self {
            g,
            studio,
            input: Input::default(),
            frame: 0,
            now: Instant::now(),
        })
    }
    fn render(&mut self, args: &Args) -> Result<bool> {
        let now = Instant::now();
        let real = now.duration_since(self.now).as_secs_f32();
        self.now = now;
        let dt = real.clamp(0.000001, 0.14);
        let ui = &mut self.studio;
        let g = &mut self.g;
        let size = g.window.inner_size();
        let scale = (size.width as f32 / 1280.)
            .min(size.height as f32 / 730.)
            .clamp(0.62, 1.55)
            / g.window.scale_factor() as f32;
        if (g.gui.zoom_factor() - scale).abs() > 0.01 {
            g.gui.set_zoom_factor(scale)
        }
        ui.tick(g, &mut self.input, dt);
        let mut clip = String::new();
        if let Some((name, duration)) = ui.entries[ui.preview.index].clips.get(ui.preview.clip) {
            clip.clone_from(name);
            if ui.preview.clock > *duration && ui.preview.playing {
                ui.preview.clock %= *duration
            }
        }
        let mut scene = ui.scene(g, &clip, dt);
        let cam = scene.camera;
        let capture = if args.frames == self.frame + 1 {
            args.capture.as_deref()
        } else {
            None
        };
        if g.draw(&mut scene, |context| ui.panels(context, cam), capture)? {
            self.frame += 1;
            ui.profiler
                .record(real, now.elapsed().as_secs_f32() * 1000., g.stats.gpu_ms);
        }
        Ok(ui.quit || (args.frames > 0 && self.frame >= args.frames))
    }
}
struct App {
    args: Args,
    workspace: Option<Workspace>,
    error: Option<anyhow::Error>,
}
impl ApplicationHandler for App {
    fn resumed(&mut self, ev: &ActiveEventLoop) {
        if self.workspace.is_none() {
            match Workspace::new(ev, &self.args) {
                Ok(w) => {
                    w.g.window.request_redraw();
                    self.workspace = Some(w)
                }
                Err(e) => {
                    self.error = Some(e);
                    ev.exit();
                }
            }
        }
    }
    fn device_event(&mut self, _: &ActiveEventLoop, _: DeviceId, event: DeviceEvent) {
        if let Some(w) = &mut self.workspace {
            w.input.device(event)
        }
    }
    fn window_event(&mut self, ev: &ActiveEventLoop, _: WindowId, event: WindowEvent) {
        let Some(w) = &mut self.workspace else { return };
        w.g.event(&event);
        w.input.event(&event);
        match event {
            WindowEvent::CloseRequested => {
                if w.studio.doc.dirty {
                    w.studio.confirm = Some(Action::Quit)
                } else {
                    ev.exit()
                }
            }
            WindowEvent::Focused(false) => w.input.capture(&w.g.window, false),
            WindowEvent::MouseInput {
                button: MouseButton::Right,
                state,
                ..
            } => {
                let grabbing = state.is_pressed()
                    && w.studio.viewport_hovered
                    && !w.studio.inspecting()
                    && w.studio.confirm.is_none();
                if grabbing != w.input.captured {
                    w.input.capture(&w.g.window, grabbing);
                    tracing::info!(grabbing,eye=?w.studio.camera.eye,look=?w.studio.camera.look,"viewport camera");
                }
            }
            // Resolve modifiers on the edge. A low refresh rate may put
            // Ctrl down, S down and both releases into the same frame.
            WindowEvent::KeyboardInput { event, .. }
                if event.state.is_pressed()
                    && !event.repeat
                    && !w.g.gui.wants_keyboard_input()
                    && w.studio.confirm.is_none()
                    && (w.input.down(Key::ControlLeft) || w.input.down(Key::ControlRight)) =>
            {
                if let winit::keyboard::PhysicalKey::Code(key) = event.physical_key {
                    let redo = w.input.down(Key::ShiftLeft) || w.input.down(Key::ShiftRight);
                    match key {
                        Key::KeyS => w.studio.action = Some(Action::Save),
                        Key::KeyZ => w.studio.action = Some(Action::Undo(redo)),
                        Key::KeyY => w.studio.action = Some(Action::Undo(true)),
                        _ => (),
                    }
                }
            }
            WindowEvent::Resized(size) => w.g.resize(size.width, size.height),
            WindowEvent::RedrawRequested => match w.render(&self.args) {
                Ok(true) => ev.exit(),
                Ok(false) => w.g.window.request_redraw(),
                Err(e) => {
                    self.error = Some(e);
                    ev.exit()
                }
            },
            _ => (),
        }
    }
}
fn main() -> Result<()> {
    tracing_subscriber::fmt()
        .with_max_level(tracing::Level::INFO)
        .with_ansi(false)
        .init();
    let mut app = App {
        args: Args::parse()?,
        workspace: None,
        error: None,
    };
    let ev = EventLoop::new()?;
    ev.set_control_flow(ControlFlow::Poll);
    ev.run_app(&mut app)?;
    if let Some(err) = app.error {
        return Err(err);
    }
    Ok(())
}
