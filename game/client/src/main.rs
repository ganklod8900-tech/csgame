#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]
mod content;
mod ui;
use anyhow::{Context, Result};
use bw_movement::Motion;
use bw_shared::{Command, Level, Range};
use bw_weapons::Trigger;
use content::{Assets, Feedback, Hands};
use serde::{Deserialize, Serialize};
use std::{path::PathBuf, sync::Arc, time::Instant};
use tide_core::{Clock, Look, asset_dir};
use tide_input::{Input, Key};
use tide_profiler::Profiler;
use tide_renderer::{Graphics, Scene, Settings};
use winit::{
    application::ApplicationHandler,
    dpi::PhysicalSize,
    event::{DeviceEvent, DeviceId, WindowEvent},
    event_loop::{ActiveEventLoop, ControlFlow, EventLoop},
    window::{Window, WindowId},
};

#[derive(Clone, Serialize, Deserialize)]
#[serde(default)]
struct Prefs {
    graphics: Settings,
    sensitivity: f32,
    fov: f32,
    volume: f32,
    profile: bool,
}
impl Default for Prefs {
    fn default() -> Self {
        Self {
            graphics: Settings::default(),
            sensitivity: 1.85,
            fov: 71.,
            volume: 0.7,
            profile: false,
        }
    }
}
#[derive(Default, PartialEq, Clone, Copy)]
enum Page {
    #[default]
    Play,
    Pause,
    Settings,
    Arsenal,
}
#[derive(Default)]
struct Args {
    capture: Option<PathBuf>,
    frames: u32,
    size: (u32, u32),
    script: bool,
    settings: bool,
    preset: Option<tide_renderer::Preset>,
}
impl Args {
    fn parse() -> Result<Self> {
        let mut args = std::env::args().skip(1);
        let mut out = Self {
            size: (1280, 720),
            ..Default::default()
        };
        while let Some(arg) = args.next() {
            let mut val = || {
                args.next()
                    .with_context(|| format!("Missing value for {arg}"))
            };
            match arg.as_str() {
                "--capture" => out.capture = Some(val()?.into()),
                "--frames" => out.frames = val()?.parse()?,
                "--size" => {
                    let v = val()?;
                    let (w, h) = v.split_once('x').context("--size WIDTHxHEIGHT")?;
                    out.size = (w.parse()?, h.parse()?);
                    anyhow::ensure!(
                        out.size.0 >= 640 && out.size.1 >= 360,
                        "Minimum resolution is 640x360"
                    );
                }
                "--test-play" => out.script = true,
                "--settings" => out.settings = true,
                "--range" => {}
                "--preset" => {
                    let v = val()?;
                    out.preset = Some(
                        tide_renderer::Preset::ALL
                            .into_iter()
                            .find(|p| format!("{p:?}").eq_ignore_ascii_case(&v))
                            .context("Unknown preset")?,
                    )
                }
                _ => anyhow::bail!("Unrecognized argument {arg}"),
            }
        }
        if out.capture.is_some() && out.frames == 0 {
            out.frames = 8;
        }
        Ok(out)
    }
}
struct Game {
    g: Graphics,
    assets: Assets,
    level: Level,
    range: Range,
    hands: Hands,
    feedback: Feedback,
    input: Input,
    look: Look,
    clock: Clock,
    profiler: Profiler,
    prefs: Prefs,
    now: Instant,
    elapsed: f32,
    frame: u32,
    seq: u32,
    page: Page,
    quit: bool,
}
impl Game {
    fn new(ev: &ActiveEventLoop, args: &Args) -> Result<Self> {
        let root = asset_dir();
        let mut prefs = std::fs::read("user/preferences.json")
            .ok()
            .and_then(|d| serde_json::from_slice::<Prefs>(&d).ok())
            .unwrap_or_default();
        if let Some(p) = args.preset {
            prefs.graphics = Settings::preset(p)
        }
        let window = Arc::new(
            ev.create_window(
                Window::default_attributes()
                    .with_title("BREAKWATER   /   Tide Engine")
                    .with_inner_size(PhysicalSize::new(args.size.0, args.size.1))
                    .with_min_inner_size(PhysicalSize::new(640, 360)),
            )?,
        );
        let mut g = Graphics::new(window, &root, prefs.graphics)?;
        ui::configure(&g.gui, &root)?;
        let level = Level::load(&root)?;
        let assets = Assets::load(&mut g, &root, &level.catalog)?;
        let range = Range::new(&level);
        let mut input = Input::default();
        input.capture(&g.window, !args.settings);
        let look = range.player.look;
        Ok(Self {
            g,
            level,
            assets,
            range,
            input,
            look,
            hands: Default::default(),
            feedback: Default::default(),
            clock: Clock::new(128),
            profiler: Default::default(),
            prefs,
            now: Instant::now(),
            elapsed: 0.,
            frame: 0,
            seq: 0,
            page: if args.settings {
                Page::Settings
            } else {
                Page::Play
            },
            quit: false,
        })
    }
    fn open(&mut self, page: Page) {
        self.page = page;
        self.input.capture(&self.g.window, page == Page::Play);
    }
    fn read_command(&mut self) -> Command {
        self.seq = self.seq.wrapping_add(1);
        let input = &mut self.input;
        let mut select = 0;
        for (i, key) in [Key::Digit1, Key::Digit2, Key::Digit3, Key::Digit4]
            .into_iter()
            .enumerate()
        {
            if input.take(key) {
                select = i as u8 + 1
            }
        }
        if input.wheel != 0 {
            let mut slot = self.range.player.kit.slot as i32;
            for _ in 0..4 {
                slot = (slot - input.wheel.signum()).rem_euclid(4);
                if self.range.player.kit.slots[slot as usize].is_some() {
                    select = slot as u8 + 1;
                    break;
                }
            }
            input.wheel = 0;
        }
        let motion = Motion {
            axis: input.axis(),
            jump: input.down(Key::Space),
            duck: input.down(Key::ControlLeft) || input.down(Key::KeyC),
            walk: input.down(Key::ShiftLeft),
        };
        let trigger = Trigger {
            fire: input.fired(),
            zoom: input.aim,
            reload: input.take(Key::KeyR),
            select,
        };
        Command {
            seq: self.seq,
            look: self.look,
            motion,
            trigger,
            interact: input.down(Key::KeyE),
        }
    }
    fn render(&mut self, args: &Args) -> Result<bool> {
        let start = Instant::now();
        let real = start.duration_since(self.now).as_secs_f32().max(0.000001);
        self.now = start;
        let dt = if args.script { 1. / 60. } else { real.min(0.1) };
        self.elapsed += dt;
        if self.input.take(Key::Escape) {
            self.open(if self.page == Page::Play {
                Page::Pause
            } else {
                Page::Play
            });
        }
        if self.input.take(Key::KeyB) {
            self.open(if self.page == Page::Arsenal {
                Page::Play
            } else {
                Page::Arsenal
            });
        }
        if self.input.take(Key::F3) {
            self.prefs.profile = !self.prefs.profile
        }
        if self.input.take(Key::F2) {
            self.open(Page::Settings)
        }
        if self.input.take(Key::KeyF) {
            self.hands.inspect = 2.34
        }
        self.assets.refresh(&mut self.g, dt);
        self.feedback.update(dt);
        if self.page == Page::Play {
            self.hands.sway = (self.hands.sway
                + self.input.motion * glam::Vec2::new(-0.00013, 0.00008))
            .clamp(glam::Vec2::splat(-0.017), glam::Vec2::splat(0.017));
            self.input.adjust(
                &mut self.look,
                self.prefs.sensitivity * (1. - 0.42 * self.hands.zoom),
            );
            for _ in 0..self.clock.advance(dt as f64) {
                let mut cmd = self.read_command();
                if args.script {
                    cmd.trigger.fire = self.seq == 10;
                    cmd.trigger.reload = self.seq == 43;
                    if self.seq > 65 {
                        cmd.motion.axis.y = 1.;
                    }
                }
                self.range.step(&self.level, cmd, self.clock.dt as f32);
                for event in self.range.events.drain(..) {
                    self.feedback.event(0, &event)
                }
            }
        }
        let p = &self.range.player;
        let camera = self.hands.camera(p, self.prefs.fov, dt);
        let mut scene = Scene::new(camera, self.elapsed);
        self.assets
            .world(&mut scene, &self.level, &self.range.objects);
        content::targets(&mut scene, &self.assets, &self.level, &self.range.targets);
        self.hands.weapon(
            &mut scene,
            p,
            &self.level.catalog,
            &self.assets,
            if self.page == Page::Play { dt } else { 0. },
        );
        let capture = if self.frame + 1 == args.frames {
            args.capture.as_deref()
        } else {
            None
        };
        let stats = self.g.stats;
        let mut menu = self.page;
        let mut equip = None;
        self.g.settings = self.prefs.graphics;
        let done = self.g.draw(
            &mut scene,
            |ctx| {
                ui::hud(
                    ctx,
                    p,
                    &self.level,
                    &self.feedback,
                    self.profiler.report,
                    stats,
                    self.prefs.profile,
                    &[],
                );
                ui::range(ctx, &self.range, &self.level);
                ui::menu(
                    ctx,
                    &mut menu,
                    &mut self.prefs,
                    &mut self.quit,
                    &self.level,
                    &mut equip,
                );
            },
            capture,
        )?;
        if let Some(kind) = equip {
            self.range.equip(&self.level, kind)
        }
        if self.page != menu {
            self.open(menu);
            let _ =
                tide_core::atomic_save(std::path::Path::new("user/preferences.json"), &self.prefs);
        }
        let cpu = start.elapsed().as_secs_f32() * 1000.;
        if done {
            self.frame += 1;
            if self.frame > 2 {
                self.profiler.record(real, cpu, self.g.stats.gpu_ms)
            }
        }
        if args.frames > 0 && self.frame >= args.frames {
            tracing::info!(shots=self.range.shots,kills=self.range.kills,feet=?self.range.player.body.feet,ammo=self.range.player.kit.gun().ammo,frames=self.frame,calls=stats.calls,profile=?self.profiler.summary(),"run complete");
            if args.script && self.frame >= 8 {
                anyhow::ensure!(self.range.kills >= 1, "scripted hit missing");
            }
            return Ok(true);
        }
        Ok(self.quit)
    }
}
struct App {
    args: Args,
    game: Option<Game>,
    error: Option<anyhow::Error>,
}
impl ApplicationHandler for App {
    fn resumed(&mut self, e: &ActiveEventLoop) {
        if self.game.is_none() {
            match Game::new(e, &self.args) {
                Ok(g) => {
                    g.g.window.request_redraw();
                    self.game = Some(g)
                }
                Err(err) => {
                    self.error = Some(err);
                    e.exit()
                }
            }
        }
    }
    fn device_event(&mut self, _: &ActiveEventLoop, _: DeviceId, event: DeviceEvent) {
        if let Some(g) = &mut self.game {
            g.input.device(event)
        }
    }
    fn window_event(&mut self, e: &ActiveEventLoop, _: WindowId, event: WindowEvent) {
        let Some(g) = &mut self.game else { return };
        g.g.event(&event);
        g.input.event(&event);
        match event {
            WindowEvent::CloseRequested => e.exit(),
            WindowEvent::Focused(false) if self.args.frames == 0 && g.page == Page::Play => {
                g.open(Page::Pause)
            }
            WindowEvent::Resized(size) => g.g.resize(size.width, size.height),
            WindowEvent::RedrawRequested => match g.render(&self.args) {
                Ok(true) => e.exit(),
                Ok(false) => g.g.window.request_redraw(),
                Err(err) => {
                    self.error = Some(err);
                    e.exit()
                }
            },
            _ => (),
        }
    }
}
fn main() -> Result<()> {
    tracing_subscriber::fmt()
        .with_max_level(tracing::Level::INFO)
        .init();
    let args = Args::parse()?;
    let events = EventLoop::new()?;
    events.set_control_flow(ControlFlow::Poll);
    let mut app = App {
        args,
        game: None,
        error: None,
    };
    events.run_app(&mut app)?;
    if let Some(e) = app.error {
        return Err(e);
    }
    Ok(())
}
