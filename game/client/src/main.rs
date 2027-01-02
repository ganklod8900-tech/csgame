#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]
use breakwater::{content, fx, sound};
mod callouts;
mod console;
mod controls;
use controls::Action;
mod film;
mod front;
mod performance;
mod profile;
mod radio;
mod reload;
mod sights;
mod tour;
mod training;
use front::{Choice, Front, Tab};
mod match_ui;
mod scoreboard;
mod supply;
use bw_bots::Difficulty;
use bw_modes::{Mode, Phase, Rules};
use bw_session::{HeldButtons, Live, MatchKind, View};
use bw_shared::wire::Notice;
mod playback;
use content::Actors;
use playback::{Lens, Playback};
mod ui;
use anyhow::{Context, Result};
use bw_movement::Motion;
use bw_shared::{Command, Level, Range, Venue};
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
    venue: Venue,
    graphics: Settings,
    reticle: sights::Reticle,
    controls: controls::Controls,
    #[serde(skip)]
    settings_tab: ui::SettingsTab,
    #[serde(skip)]
    temporary: Option<&'static str>,
    sensitivity: f32,
    fov: f32,
    audio: tide_audio::Levels,
    microphone: bool,
    endpoint: String,
    rules: Rules,
    difficulty: Difficulty,
    profile: bool,
    fullscreen: bool,
    name: String,
}
impl Default for Prefs {
    fn default() -> Self {
        Self {
            venue: Venue::default(),
            graphics: Settings::default(),
            reticle: Default::default(),
            controls: Default::default(),
            settings_tab: Default::default(),
            temporary: None,
            sensitivity: 1.85,
            fov: 71.,
            audio: Default::default(),
            microphone: false,
            endpoint: "127.0.0.1:29370".into(),
            rules: Rules::default(),
            difficulty: Difficulty::Operator,
            profile: false,
            fullscreen: false,
            name: "Pilot".into(),
        }
    }
}
#[derive(Default, PartialEq, Clone, Copy, Debug)]
enum Page {
    #[default]
    Play,
    Home,
    Chat,
    Console,
    Score,
    Review,
    Results,
    Pause,
    Settings,
    Arsenal,
}
#[derive(Default)]
struct Args {
    venue: Option<Venue>,
    capture: Option<PathBuf>,
    frames: u32,
    size: (u32, u32),
    script: bool,
    clean: bool,
    trace_input: bool,
    profile: bool,
    weapon: Option<String>,
    aim: bool,
    tour: Option<u32>,
    warmup: u32,
    culling: Option<bool>,
    shadow_cache: Option<bool>,
    benchmark: Option<PathBuf>,
    range: bool,
    drill: Option<bw_shared::practice::Course>,
    tab: Tab,
    address: Option<std::net::SocketAddr>,
    bots: bool,
    team: usize,
    rules: Rules,
    replay: Option<PathBuf>,
    lens: Option<Lens>,
    seek: Option<f32>,
    pov: Option<usize>,
    movie: Option<PathBuf>,
    fps: Option<u32>,
    sequence: Option<playback::Sequence>,
    pose: Option<playback::Pose>,
    to_pose: Option<playback::Pose>,
    score: bool,
    shop: bool,
    settings: bool,
    safe_mode: bool,
    events: bool,
    preset: Option<tide_renderer::Preset>,
}
impl Args {
    fn parse() -> Result<Self> {
        let mut args = std::env::args().skip(1);
        let mut out = Self {
            size: (1280, 720),
            warmup: 2,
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
                "--safe-mode" => out.safe_mode = true,
                "--events" => out.events = true,
                "--tour" => {
                    out.tour = Some(val()?.parse()?);
                    out.clean = true;
                    out.range = true;
                }
                "--warmup" => out.warmup = val()?.parse()?,
                "--trace-input" => out.trace_input = true,
                "--profile" => out.profile = true,
                "--clean" => out.clean = true,
                "--no-cull" => out.culling = Some(false),
                "--no-shadow-cache" => out.shadow_cache = Some(false),
                "--shadow-cache" => out.shadow_cache = Some(true),
                "--gpu-cull" => out.culling = Some(true),
                "--benchmark" => out.benchmark = Some(val()?.into()),
                "--weapon" => {
                    out.weapon = Some(val()?);
                    out.range = true;
                }
                "--aim" => {
                    out.aim = true;
                    out.range = true;
                }
                "--map" => out.venue = Some(val()?.parse()?),
                "--range" => out.range = true,
                "--drills" => out.tab = Tab::Drills,
                "--drill" => {
                    out.drill = Some(bw_shared::practice::Course::parse(&val()?)?);
                    out.range = true;
                }
                "--inventory" => out.tab = Tab::Collection,
                "--servers" => out.tab = Tab::Servers,
                "--custom" => out.tab = Tab::Match,
                "--connect" => out.address = Some(val()?.parse()?),
                "--bots" => out.bots = true,
                "--team" => {
                    out.team = match val()?.to_ascii_lowercase().as_str() {
                        "sounder" => 0,
                        "cinder" => 1,
                        _ => anyhow::bail!("--team sounder|cinder"),
                    }
                }
                "--replay" => out.replay = Some(val()?.into()),
                "--camera" => out.lens = Some(val()?.parse()?),
                "--seek" => out.seek = Some(val()?.parse()?),
                "--movie" => out.movie = Some(val()?.into()),
                "--fps" => out.fps = Some(val()?.parse()?),
                "--sequence" => {
                    out.sequence = Some(playback::Sequence::load(std::path::Path::new(&val()?))?)
                }
                "--pov" => out.pov = Some(val()?.parse()?),
                "--pose" => out.pose = Some(val()?.parse()?),
                "--to-pose" => out.to_pose = Some(val()?.parse()?),
                "--mode" => out.rules.mode = val()?.parse()?,
                "--buy" => out.rules.buy = val()?.parse()?,
                "--tickrate" => out.rules.hz = val()?.parse()?,
                "--score" => out.score = true,
                "--shop" => out.shop = true,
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
        if out.drill.is_some() {
            anyhow::ensure!(
                !out.bots
                    && out.address.is_none()
                    && out.replay.is_none()
                    && out.tour.is_none()
                    && !out.script
                    && !out.shop,
                "--drill requires a standalone practice session"
            );
        }
        if out.weapon.is_some() || out.aim {
            anyhow::ensure!(
                !out.bots
                    && out.address.is_none()
                    && out.replay.is_none()
                    && out.tour.is_none()
                    && !out.script,
                "--weapon / --aim only available on the local range"
            );
        }
        anyhow::ensure!(
            !out.events || out.replay.is_some(),
            "--events requires --replay"
        );
        anyhow::ensure!(
            (out.lens.is_none() && out.seek.is_none() && out.pov.is_none()) || out.replay.is_some(),
            "--camera, --seek and --pov require --replay"
        );
        anyhow::ensure!(
            out.pov.is_none_or(|i| (1..=10).contains(&i)),
            "--pov requires a player slot from 1 to 10"
        );
        anyhow::ensure!(
            out.pose.is_none() || out.lens == Some(Lens::Free),
            "--pose requires --camera free"
        );
        anyhow::ensure!(
            out.to_pose.is_none() || (out.pose.is_some() && out.movie.is_some() && out.frames >= 2),
            "--to-pose requires --pose, --movie and at least two frames"
        );
        if let Some(sequence) = &out.sequence {
            anyhow::ensure!(out.movie.is_some(), "--sequence requires --movie");
            anyhow::ensure!(
                out.lens.is_none()
                    && out.pov.is_none()
                    && out.frames == 0
                    && out.seek.is_none()
                    && out.pose.is_none(),
                "Use the shot list to set frame counts, POVs, cameras and start times"
            );
            out.frames = sequence.frames;
        }
        if let Some(path) = &out.movie {
            anyhow::ensure!(out.replay.is_some(), "--movie requires --replay");
            anyhow::ensure!(
                !out.settings
                    && !out.events
                    && out.benchmark.is_none()
                    && out.capture.is_none()
                    && !out.profile
                    && !out.score,
                "Movie export cannot be combined with menus, screenshots or profiling"
            );
            film::validate(path, out.size, out.rate(), out.frames)?;
        } else {
            anyhow::ensure!(out.fps.is_none(), "--fps requires --movie");
        }
        anyhow::ensure!(
            out.seek.is_none_or(|t| t.is_finite() && t >= 0.),
            "--seek requires a finite, non-negative number of seconds"
        );
        anyhow::ensure!(
            out.replay.is_none()
                || !(out.bots || out.address.is_some() || out.range || out.script || out.shop),
            "Choose one session: --replay, --connect, --bots or --range"
        );
        if out.tour.is_some() {
            anyhow::ensure!(
                !out.bots
                    && out.address.is_none()
                    && out.replay.is_none()
                    && !out.script
                    && !out.settings
                    && !out.shop,
                "Camera tour requires a standalone map"
            );
        }
        if out.benchmark.is_some() {
            if out.frames == 0 {
                out.frames = out.warmup.saturating_add(1440);
            }
            anyhow::ensure!(out.frames > out.warmup, "No frames after warmup");
            out.range = true;
        }
        if out.capture.is_some() && out.frames == 0 {
            out.frames = 8;
        }
        Ok(out)
    }
    fn rate(&self) -> u32 {
        self.fps.unwrap_or(30)
    }
}
struct Game {
    movie: Option<film::Film>,
    g: Graphics,
    front: Front,
    sound: Option<sound::Sound>,
    mic: tide_audio::Microphone,
    assets: Assets,
    supply: supply::Supply,
    effects: fx::Fx,
    changes: reload::Changes,
    console: tide_ui::Console,
    level: Level,
    live: Option<Live>,
    view: Option<View>,
    actors: Actors,
    log: match_ui::Log,
    replay: Option<Playback>,
    notes: Vec<Notice>,
    range: Range,
    drill: Option<training::Session>,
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
    had_focus: bool,
}
impl Game {
    fn new(ev: &ActiveEventLoop, args: &Args) -> Result<Self> {
        let root = asset_dir();
        let mut prefs = Prefs::load(std::path::Path::new(profile::FILE), args.safe_mode);
        if args.safe_mode {
            tracing::info!("safe mode started: fullscreen off, microphone off, settings read-only");
        }
        prefs.profile |= args.profile;
        if let Some(p) = args.preset {
            prefs.graphics = Settings::preset(p)
        }
        if let Some(enable) = args.culling {
            prefs.graphics.gpu_culling = enable;
        }
        if let Some(enable) = args.shadow_cache {
            prefs.graphics.cache_shadows = enable;
        }
        let window = Arc::new(
            ev.create_window(
                Window::default_attributes()
                    .with_title("BREAKWATER   /   Tide Engine")
                    .with_resizable(args.movie.is_none())
                    .with_inner_size(PhysicalSize::new(args.size.0, args.size.1))
                    .with_min_inner_size(PhysicalSize::new(640, 360)),
            )?,
        );
        let mut g = Graphics::new(window, &root, prefs.graphics)?;
        ui::configure(&g.gui, &root)?;
        let supply = supply::Supply::load(&g.gui, &root)?;
        let venue = if let Some(explicit) = args.venue {
            explicit
        } else if let Some(path) = &args.replay {
            bw_shared::replay::Reader::venue(path, &root)?
        } else if let Some(addr) = args.address {
            front::venue_at(addr).unwrap_or(prefs.venue)
        } else {
            prefs.venue
        };
        let mut level = Level::load_at(&root, venue)?;
        tracing::info!(map = venue.key(), "loaded arena");
        let (sound, sink) = if args.movie.is_some() {
            prefs.profile = false;
            let (sound, sink) = sound::Sound::offline(&root, prefs.audio)?;
            (Some(sound), Some(sink))
        } else {
            (
                sound::Sound::load(&root, prefs.audio)
                    .map_err(|e| tracing::warn!("audio disabled: {e:#}"))
                    .ok(),
                None,
            )
        };
        let mut assets = Assets::load_at(&mut g, &root, &level.catalog, venue)?;
        if args.capture.is_some() || args.benchmark.is_some() || args.movie.is_some() {
            g.prewarm()?;
        }
        let effects = fx::Fx::new(&root, assets.effects)?;
        let mut range = Range::new(&level);
        if let Some(name) = &args.weapon {
            let spec = level
                .catalog
                .0
                .iter()
                .find(|s| s.model.eq_ignore_ascii_case(name))
                .context("Unknown range weapon")?;
            range.equip(&level, spec.kind);
        }
        let mut input = Input::default();
        let mut front = Front::default();
        front.tab = args.tab;
        front.faction = args.team;
        let drill = if let Some(course) = args.drill {
            front.drills.course = course;
            front.drills.gun = range.player.kit.kind();
            assets.load_slipway(&mut g, &root)?;
            Some(training::Session::enter(
                &mut level,
                &mut range,
                &front.drills,
            )?)
        } else {
            None
        };
        let page = if args.events {
            Page::Review
        } else if args.settings {
            Page::Settings
        } else if args.shop {
            Page::Arsenal
        } else if !(args.range
            || args.script
            || args.bots
            || args.replay.is_some()
            || args.address.is_some())
        {
            Page::Home
        } else {
            Page::Play
        };
        input.capture(&g.window, page == Page::Play && args.movie.is_none());
        let game = if let Some(addr) = args.address {
            Some(MatchKind::Remote(addr))
        } else if args.bots && args.rules.mode != Mode::Training {
            Some(MatchKind::Local(
                args.rules.validate()?,
                Difficulty::Operator,
                args.team,
            ))
        } else {
            None
        };
        let live = game
            .map(|game| {
                Live::launch_at(
                    venue,
                    game,
                    prefs.name.clone(),
                    sound.as_ref().map(sound::Sound::radio),
                )
            })
            .transpose()?;
        let replay = args
            .replay
            .as_deref()
            .map(|p| Playback::new(p, &level)?.start(args))
            .transpose()?;
        let movie = match (args.movie.as_deref(), sink) {
            (Some(path), Some(sink)) => {
                Some(film::Film::begin(path, args.size, args.rate(), sink)?)
            }
            _ => None,
        };
        let look = range.player.look;
        Ok(Self {
            movie,
            g,
            level,
            front,
            sound,
            mic: Default::default(),
            live,
            view: None,
            replay,
            log: Default::default(),
            actors: Default::default(),
            notes: vec![],
            assets,
            supply,
            effects,
            changes: reload::Changes::new(&root, venue),
            console: Default::default(),
            range,
            drill,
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
            page,
            quit: false,
            had_focus: false,
        })
    }
    fn open(&mut self, page: Page) {
        self.prefs.controls.cancel();
        if self.page == Page::Settings && page != Page::Settings {
            self.save();
        }
        self.mic.release();
        if self.page == Page::Play
            && page != Page::Play
            && let Some(live) = &self.live
        {
            live.send(
                Command::idle(self.look),
                None,
                matches!(page, Page::Pause | Page::Settings),
                self.view.as_ref(),
            );
        }
        tracing::info!(?page, "screen");
        if page == Page::Home {
            if let Some(d) = self.drill.take() {
                self.level.world = d.normal;
            }
            self.live = None;
            self.view = None;
            self.replay = None;
            self.hands = Hands::default();
            self.actors = Default::default();
            self.notes.clear();
            self.log = Default::default();
            self.feedback = Default::default();
            self.clock = Clock::new(128);
            self.effects.reset();
            if let Some(sound) = self.sound.as_mut() {
                sound.reset()
            }
            self.front.back();
            self.range = Range::new(&self.level);
            self.look = self.range.player.look;
        }
        self.page = page;
        self.input.capture(&self.g.window, page == Page::Play);
    }
    fn save(&self) {
        if let Err(e) = self.prefs.store(std::path::Path::new(profile::FILE)) {
            tracing::warn!("preferences: {e:#}")
        }
    }
    fn select_venue(&mut self, venue: Venue) -> Result<()> {
        if self.level.venue == venue {
            return Ok(());
        }
        let root = asset_dir();
        let level = Level::load_at(&root, venue)?;
        let range = Range::new(&level);
        let changes = reload::Changes::new(&root, venue);
        let effects = fx::Fx::new(&root, self.assets.effects)?;
        self.assets.switch(&mut self.g, &root, venue)?;
        self.level = level;
        self.range = range;
        self.look = self.range.player.look;
        self.effects = effects;
        self.changes = changes;
        self.actors = Default::default();
        self.feedback = Default::default();
        self.hands = Default::default();
        self.front.message.clear();
        self.now = Instant::now();
        tracing::info!(map = venue.key(), "switched arena");
        Ok(())
    }
    fn enter(&mut self, choice: Choice) -> Result<()> {
        self.prefs.name = bw_shared::wire::clean(&self.prefs.name, 18);
        if self.prefs.name.is_empty() {
            self.prefs.name = "Pilot".into()
        }
        self.save();
        match choice {
            Choice::Select(venue) => {
                self.select_venue(venue)?;
                self.prefs.venue = venue;
                self.save();
                return Ok(());
            }
            Choice::Quit => {
                self.quit = true;
                return Ok(());
            }
            Choice::Range(k) => self.range.equip(&self.level, k),
            Choice::Practice => {
                self.assets.load_slipway(&mut self.g, &asset_dir())?;
                self.drill = Some(training::Session::enter(
                    &mut self.level,
                    &mut self.range,
                    &self.front.drills,
                )?);
                self.look = self.range.player.look;
                self.clock = Clock::new(128);
                self.now = Instant::now();
            }
            Choice::Record(file) => {
                self.select_venue(bw_shared::replay::Reader::venue(&file, &asset_dir())?)?;
                self.replay = Some(Playback::new(&file, &self.level)?);
            }
            Choice::Join(kind, venue) => {
                self.select_venue(venue)?;
                self.live = Some(Live::launch_at(
                    self.level.venue,
                    kind,
                    self.prefs.name.clone(),
                    self.sound.as_ref().map(sound::Sound::radio),
                )?)
            }
        }
        self.front.back();
        self.open(Page::Play);
        Ok(())
    }
    fn result_action(&mut self, action: training::ResultAction) -> Result<()> {
        match action {
            training::ResultAction::Retry => {
                let Some(d) = self.drill.as_mut() else {
                    return Ok(());
                };
                d.retry(&self.level, &mut self.range)?;
                self.look = self.range.player.look;
                self.effects.reset();
                self.clock = Clock::new(128);
                self.hands = Hands::default();
                self.feedback = Feedback::default();
                self.notes.clear();
                if let Some(s) = self.sound.as_mut() {
                    s.reset()
                }
                self.open(Page::Play);
            }
            training::ResultAction::Back => {
                self.open(Page::Home);
                self.front.tab = Tab::Drills;
            }
        }
        Ok(())
    }
    fn read_command(&mut self) -> Command {
        self.seq = self.seq.wrapping_add(1);
        let input = &mut self.input;
        let controls = &self.prefs.controls;
        let mut select = 0;
        for (i, key) in [
            Action::Primary,
            Action::Pistol,
            Action::Knife,
            Action::Grenade,
        ]
        .into_iter()
        .enumerate()
        {
            if controls.take(input, key) {
                select = i as u8 + 1
            }
        }
        let wheel = controls.wheel(input);
        if wheel != 0 {
            let kit = self
                .view
                .as_ref()
                .map_or(self.range.player.kit, |v| v.frame.players[v.id].kit);
            let mut slot = kit.slot as i32;
            for _ in 0..4 {
                slot = (slot - wheel).rem_euclid(4);
                if kit.slots[slot as usize].is_some() {
                    select = slot as u8 + 1;
                    break;
                }
            }
        }
        let motion = Motion {
            axis: controls.axis(input),
            jump: controls.active(input, Action::Jump),
            duck: controls.down(input, Action::Crouch),
            walk: controls.down(input, Action::Walk),
        };
        let trigger = Trigger {
            fire: controls.active(input, Action::Fire),
            zoom: controls.down(input, Action::Aim),
            reload: controls.take(input, Action::Reload),
            select,
        };
        Command {
            seq: self.seq,
            look: self.look,
            motion,
            trigger,
            interact: controls.down(input, Action::Use),
        }
    }
    fn render(&mut self, args: &Args) -> Result<bool> {
        let start = Instant::now();
        let thread_start = if self.prefs.profile || args.benchmark.is_some() {
            tide_profiler::thread_cpu_time()
        } else {
            None
        };
        let real = if args.movie.is_some() {
            1. / args.rate() as f32
        } else {
            start.duration_since(self.now).as_secs_f32().max(0.000001)
        };
        self.now = start;
        let dt = if args.script || args.tour.is_some() {
            1. / 60.
        } else {
            real.min(0.1)
        };
        self.elapsed += dt;
        self.log.timer = (self.log.timer - dt).max(0.);
        if self.live.is_none() && self.replay.is_none() {
            self.assets.refresh(&mut self.g, dt);
            if self.input.take(Key::F5) {
                self.changes.force();
            }
            if self.drill.is_none()
                && let Some(change) = self.changes.check(dt, self.assets.effects)
            {
                match change {
                    Ok((level, effects)) => {
                        let item = self.range.player.kit.kind();
                        self.level = level;
                        self.effects = effects;
                        self.range = Range::new(&self.level);
                        self.range.equip(&self.level, item);
                        self.look = self.range.player.look;
                        self.hands = Default::default();
                        self.actors = Default::default();
                        self.feedback = Default::default();
                        tracing::info!("reloaded map, equipment, hitboxes and effects");
                    }
                    Err(e) => tracing::error!("asset update rejected: {e:#}"),
                }
            }
        }
        if self.input.take(Key::F11) {
            self.prefs.fullscreen = !self.prefs.fullscreen;
            self.save();
        }
        if args.frames == 0 && self.g.window.fullscreen().is_some() != self.prefs.fullscreen {
            self.g.window.set_fullscreen(
                self.prefs
                    .fullscreen
                    .then_some(winit::window::Fullscreen::Borderless(None)),
            );
        }
        self.g.fit_interface(1030., 645., 0.5);
        if self.page == Page::Home {
            if self.input.take(Key::Escape) {
                self.front.back();
                self.save();
            }
            if self.input.take(Key::F2) {
                self.front.tab = Tab::Options;
            }
            self.g.settings = self.prefs.graphics;
            let mut scene = self
                .front
                .scene(&self.g, &self.assets, &self.level, self.elapsed, dt);
            let capture = if self.frame + 1 == args.frames {
                args.capture.as_deref()
            } else {
                None
            };
            if let Some(sound) = self.sound.as_mut() {
                sound.ears(scene.camera, self.prefs.audio, self.level.venue, false);
            }
            let tab = self.front.tab;
            let mut choice = None;
            if self.g.draw(
                &mut scene,
                |ctx| {
                    if let Some(action) = self.front.panel(ctx, &mut self.prefs, &self.level) {
                        choice = Some(action);
                    }
                },
                capture,
            )? {
                self.frame += 1;
            }
            if let Some(action) = choice
                && let Err(e) = self.enter(action)
            {
                self.front.message = format!("{e:#}");
            }
            if tab != self.front.tab {
                self.prefs.controls.cancel();
                self.save()
            }
            if args.frames > 0 && self.frame >= args.frames {
                anyhow::ensure!(
                    args.address.is_none(),
                    "No connection: {}",
                    self.front.message
                );
                return Ok(true);
            }
            return Ok(self.quit);
        }
        if self.page == Page::Results {
            if self.input.take(Key::Enter) {
                self.result_action(training::ResultAction::Retry)?;
                return Ok(false);
            }
            if self.input.take(Key::Escape) {
                self.result_action(training::ResultAction::Back)?;
                return Ok(false);
            }
        }
        if self.input.take(Key::F1) && !matches!(self.page, Page::Chat | Page::Results) {
            self.open(if self.page == Page::Console {
                Page::Play
            } else {
                Page::Console
            });
        }
        let text_input = matches!(self.page, Page::Chat | Page::Console);
        if self.input.take(Key::Escape) {
            self.open(if self.page == Page::Play {
                Page::Pause
            } else {
                Page::Play
            });
        }
        if !text_input && self.page != Page::Results {
            if self.input.take(Key::KeyB) && self.replay.is_none() && self.drill.is_none() {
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
            if self.replay.is_some() && self.input.take(Key::KeyT) {
                self.open(if self.page == Page::Review {
                    Page::Play
                } else {
                    Page::Review
                })
            }
            if self.input.take(Key::F4) && self.view.is_some() {
                self.open(Page::Score)
            }
            if self.page == Page::Play
                && self.replay.is_none()
                && self.prefs.controls.take(&mut self.input, Action::Inspect)
            {
                self.hands.inspect = 2.34
            }
            if self.page != Page::Arsenal && self.input.take(Key::Enter) && self.live.is_some() {
                self.open(Page::Chat)
            }
        }
        self.feedback.update(dt);
        if self.page == Page::Play && self.replay.is_none() {
            self.hands.sway = (self.hands.sway
                + self.input.motion * glam::Vec2::new(-0.00013, 0.00008))
            .clamp(glam::Vec2::splat(-0.017), glam::Vec2::splat(0.017));
            self.input.adjust(
                &mut self.look,
                self.prefs.sensitivity * self.prefs.reticle.sensitivity(self.hands.zoom),
            );
        }
        let incoming = if let Some(live) = &self.live {
            match live.read(&mut self.notes) {
                Ok(v) => v,
                Err(e) => {
                    self.open(Page::Home);
                    self.front.tab = Tab::Servers;
                    self.front.message = format!("{e:#}");
                    return Ok(false);
                }
            }
        } else if let Some(r) = self.replay.as_mut() {
            if self.page == Page::Play {
                r.director
                    .update(&mut self.input, self.prefs.sensitivity, real);
            }
            let (view, jumped) = r.read(&mut self.input, real, self.page, &mut self.notes)?;
            self.input.end_frame();
            if jumped {
                self.actors = Default::default();
                self.hands = Default::default();
                self.feedback = Default::default();
                self.log = Default::default();
                self.effects.reset();
                if let Some(s) = &mut self.sound {
                    s.reset();
                }
            }
            Some(view)
        } else {
            None
        };
        if let Some(v) = incoming {
            // The host repeats active pins in each snapshot. Play a cue only
            // on a new marker, and skip stale notifications after a reconnect.
            if self.live.is_some()
                && let Some(mark) = callouts::newest(self.view.as_ref(), &v)
            {
                if args.trace_input {
                    tracing::info!(source=mark.source, kind=?mark.intent, tick=mark.tick,
                        area=self.assets.places.at(mark.point), "squad callout");
                }
                if mark.age(v.frame.tick, v.rules.hz) < 1.0
                    && let Some(sound) = &self.sound
                {
                    sound.callout(mark.intent);
                }
            }
            if self.page == Page::Arsenal
                && v.rules.mode == Mode::Relay
                && v.frame.status.phase == Phase::Live
                && self
                    .view
                    .as_ref()
                    .is_some_and(|prev| prev.frame.status.phase == Phase::Buy)
            {
                self.open(Page::Play);
            }
            if self.view.as_ref().is_some_and(|prior| prior.id != v.id) {
                self.mic.release();
            }
            if self.view.as_ref().is_none_or(|prev| {
                prev.id != v.id
                    || prev.frame.status.round != v.frame.status.round
                    || !prev.frame.players[v.id].alive() && v.frame.players[v.id].alive()
            }) {
                self.look = v.frame.players[v.id].look;
                self.hands = Default::default();
            }
            if self.replay.is_none()
                && v.frame.status.phase == Phase::Final
                && self
                    .view
                    .as_ref()
                    .is_none_or(|prev| prev.frame.status.phase != Phase::Final)
            {
                self.open(Page::Score)
            }
            self.view = Some(v);
        }
        // Receiving the final snapshot can open the scoreboard in this frame.
        // Keep the idle command published by open() when the page has changed.
        if self.live.is_some() {
            let playing = self.page == Page::Play;
            let cmd = if playing {
                self.read_command()
            } else {
                Command::idle(self.look)
            };
            let held = playing.then(|| HeldButtons {
                fire: self.prefs.controls.down(&self.input, Action::Fire),
                jump: self.prefs.controls.down(&self.input, Action::Jump),
            });
            let live = self.live.as_ref().unwrap();
            if playing && let Some(view) = &self.view {
                callouts::input(
                    &mut self.input,
                    &self.prefs.controls,
                    view,
                    &self.level,
                    live,
                    &mut self.log,
                );
            }
            live.send(
                cmd,
                held,
                matches!(self.page, Page::Pause | Page::Settings),
                self.view.as_ref(),
            );
        } else if self.replay.is_none() && self.page == Page::Play && args.tour.is_none() {
            for _ in 0..self.clock.advance(dt as f64) {
                let mut cmd = self.read_command();
                cmd.trigger.zoom |= args.aim;
                if args.script {
                    cmd.trigger.fire = self.seq == 10;
                    cmd.trigger.reload = self.seq == 43;
                    if self.seq > 65 {
                        cmd.motion.axis.y = 1.;
                    }
                }
                let finished = if let Some(d) = &mut self.drill {
                    d.advance(
                        &self.level,
                        &mut self.range,
                        cmd,
                        &mut self.front.drills,
                        args.trace_input,
                    )
                } else {
                    self.range.step(&self.level, cmd, self.clock.dt as f32);
                    false
                };
                self.notes
                    .extend(self.range.events.drain(..).map(Notice::Event));
                if finished {
                    self.open(Page::Results);
                    break;
                }
            }
        }
        let playing = self.page == Page::Play;
        let dt = self.replay.as_ref().map_or(dt, |r| r.step);
        let id = self.view.as_ref().map_or(0, |v| v.id);
        let mut spectator = id;
        let mut allies = vec![];
        let mut player = if let Some(view) = &self.view {
            let own = &view.frame.players[view.id];
            if self.replay.is_none() {
                spectator = view.frame.camera(view.rules.mode, id)
            }
            for other in &view.frame.players {
                if other.id as usize != spectator
                    && other.side == own.side
                    && other.alive()
                    && view.rules.mode != Mode::Deathmatch
                {
                    allies.push((other.body.feet, ui::MINT));
                }
            }
            let mut p = view.frame.players[spectator].clone();
            if spectator == id && self.replay.is_none() {
                p.look = self.look
            }
            p
        } else {
            self.range.player.clone()
        };
        if !player.alive() {
            player.body.crouched = true
        }
        let p = &player;
        let camera = match args.tour {
            Some(first) => tour::sample(self.level.venue, first.wrapping_add(self.frame)),
            None => self.hands.camera(p, self.prefs.fov, dt),
        };
        let (camera, first) = if let Some(replay) = self.replay.as_mut() {
            let shot = replay
                .director
                .shot(&self.level.world, camera, self.g.aspect());
            if args.trace_input {
                let cam = shot.camera;
                tracing::info!(
                    mode=?replay.director.mode(), t=replay.time(), slot=id,
                    first=shot.first, x=cam.eye.x, y=cam.eye.y, z=cam.eye.z,
                    yaw=cam.look.yaw, pitch=cam.look.pitch, fov=cam.fov_y.to_degrees(),
                    "recorded view"
                );
            }
            (shot.camera, shot.first)
        } else {
            (camera, args.tour.is_none())
        };
        let own = if first { spectator as u8 } else { u8::MAX };
        let overview = self.replay.as_ref().is_some_and(Playback::map);
        if let Some(sound) = &mut self.sound {
            sound.ears(
                camera,
                self.prefs.audio,
                self.level.venue,
                self.drill.is_some(),
            );
            let status = self
                .view
                .as_ref()
                .map_or_else(Default::default, |v| v.frame.status);
            sound.device(
                &self.level,
                status.device,
                status.remaining,
                p.kit.kind().index(),
            );
        }
        let active = playing
            || self
                .live
                .as_ref()
                .is_some_and(|l| matches!(l.kind, MatchKind::Remote(_)))
            || (self.live.is_some() && !matches!(self.page, Page::Pause | Page::Settings));
        if active && self.replay.as_ref().is_none_or(|r| !r.paused) {
            self.effects.tick(&self.level, dt);
        }
        for note in self.notes.drain(..) {
            if let Some(view) = &self.view {
                if args.trace_input
                    && let Notice::Purchase { ok } = &note
                {
                    let player = &view.frame.players[view.id];
                    tracing::info!(
                        ok,
                        credits = player.credits,
                        armor = player.armor,
                        tool = player.tool,
                        "supply receipt"
                    );
                }
                self.log.add(&note, view, self.elapsed, &self.level)
            }
            if let Notice::Event(event) = note {
                self.feedback.event(id as u8, &event);
                self.effects.event(camera, own, event);
                if let Some(sound) = &mut self.sound {
                    sound.event(&self.level, own, event);
                }
            }
        }
        let mut scene = Scene::new(
            camera,
            self.replay.as_ref().map_or(self.elapsed, |r| r.time()),
        );
        if overview {
            scene.haze = 0.;
        }
        if let Some(view) = &self.view {
            self.assets
                .world(&mut scene, &self.level, &view.frame.objects);
            self.actors.append(
                &self.g,
                &mut scene,
                &self.assets,
                &self.level,
                view,
                dt,
                first.then_some(spectator),
            );
        } else if let Some(d) = &self.drill {
            self.assets.training(&mut scene, &self.level, &d.trial);
        } else {
            self.assets
                .world(&mut scene, &self.level, &self.range.objects);
            if self.live.is_none() && args.tour.is_none() {
                content::targets(&mut scene, &self.assets, &self.range)
            }
        }
        let link = self
            .view
            .as_ref()
            .and_then(|v| breakwater::link::Link::active(v.frame.status, p.id));
        if p.alive()
            && first
            && let Some(console) = link
        {
            self.hands.use_link(&mut scene, &self.assets, console);
        } else if p.alive() && first {
            self.hands.weapon(
                &self.g,
                &mut scene,
                p,
                &self.level.catalog,
                &self.assets,
                if playing || self.live.is_some() {
                    dt
                } else {
                    0.
                },
            );
        }
        self.effects.append(&mut scene);
        let capture = if let Some(movie) = &mut self.movie {
            Some(movie.target())
        } else if self.frame + 1 == args.frames {
            args.capture.as_deref().map(tide_renderer::Readback::Image)
        } else {
            None
        };
        let stats = self.g.stats;
        let mut menu = self.page;
        let mut equip = None;
        let mut buy = None;
        let confirm = if menu == Page::Arsenal && self.live.is_some() {
            self.supply.keyboard(&mut self.input)
        } else {
            None
        };
        let mut result_action = None;
        let mut command = None;
        self.g.settings = self.prefs.graphics;
        let done = self.g.draw_to(
            &mut scene,
            |ctx| {
                if args.clean || self.replay.as_ref().is_some_and(|r| r.clean) {
                    return;
                }
                if !overview {
                    ui::hud(
                        ctx,
                        p,
                        &self.level,
                        first.then_some(&self.feedback),
                        link.is_some(),
                        args.movie.is_none().then_some(self.profiler.report),
                        stats,
                        &self.prefs,
                        camera.fov_y,
                        &allies,
                    );
                    if first
                        && self.drill.is_none()
                        && let Some(area) = self.assets.places.at(p.body.feet)
                    {
                        ui::place(ctx, area, self.view.is_some());
                    }
                }
                if let Some(v) = &self.view {
                    let board = self.input.down(Key::Tab) || args.score;
                    if menu == Page::Play && !board && self.live.is_some() {
                        callouts::draw(ctx, camera, v, &self.assets.places);
                    }
                    if overview && let Some(r) = &self.replay {
                        r.map_layer(ctx, v, &self.level, camera);
                    }
                    if !overview || board || menu == Page::Score {
                        match_ui::overlay(
                            ctx,
                            v,
                            &self.level,
                            &mut self.log,
                            self.elapsed,
                            board,
                            &self.prefs,
                            self.live.as_ref(),
                            &mut menu,
                        );
                    }
                    if menu == Page::Play
                        && let Some(live) = &self.live
                    {
                        radio::indicators(ctx, live, v, &self.mic);
                    }
                    if menu == Page::Arsenal && self.live.is_some() && !board {
                        let (item, close) =
                            self.supply
                                .show(ctx, v, &self.level.catalog, confirm, &self.log);
                        buy = item;
                        if close {
                            menu = Page::Play;
                        }
                    }
                    if args.movie.is_none()
                        && let Some(r) = &mut self.replay
                    {
                        r.overlay(ctx, &p.name, &self.level, &mut menu);
                    }
                } else if self.live.is_some() {
                    egui::CentralPanel::default().show(ctx, |ui| {
                        ui.vertical_centered(|ui| {
                            ui.add_space(ui.available_height() * 0.41);
                            ui.heading("Подключение к матчу…");
                            if ui.button("Отмена").clicked() {
                                menu = Page::Home;
                            }
                        });
                    });
                } else if let Some(d) = &self.drill {
                    if menu == Page::Results {
                        result_action = d.result(ctx, &self.level);
                    } else {
                        d.overlay(ctx);
                    }
                } else {
                    ui::range(ctx, &self.range, &self.level);
                }
                if menu == Page::Console {
                    egui::Window::new("TIDE    /    F1   ·   help")
                        .default_size([650., 298.])
                        .show(ctx, |ui| {
                            if let Some(cmd) = self.console.show(ui, true) {
                                command = Some(cmd);
                            }
                        });
                }
                if matches!(menu, Page::Settings | Page::Pause)
                    || (menu == Page::Arsenal && self.live.is_none())
                {
                    ui::menu(
                        ctx,
                        &mut menu,
                        &mut self.prefs,
                        &mut self.quit,
                        &self.level,
                        &mut equip,
                        if self.replay.is_some() {
                            ui::MenuKind::Replay
                        } else if self.drill.is_some() {
                            ui::MenuKind::Trial
                        } else {
                            ui::MenuKind::Game
                        },
                    );
                }
            },
            capture,
        )?;
        if let Some(movie) = self.movie.as_mut() {
            anyhow::ensure!(done, "Renderer skipped a frame during export");
            movie.submit()?;
            self.frame += 1;
            if self.frame == args.frames {
                self.movie.take().unwrap().finish(args.frames)?;
                return Ok(true);
            }
            return Ok(false);
        }
        if let (Some(item), Some(live)) = (buy, &self.live) {
            if args.trace_input {
                tracing::info!(?item, "supply request");
            }
            live.action(bw_shared::wire::Action::Buy(item));
        }
        if let Some(kind) = equip {
            self.range.equip(&self.level, kind)
        }
        if self.page != menu {
            let leaving_settings = self.page == Page::Settings;
            self.open(menu);
            if !leaving_settings {
                self.save();
            }
        }
        if let Some(action) = result_action {
            self.result_action(action)?;
        }
        if let Some(cmd) = command {
            self.command(&cmd);
        }
        let cpu = start.elapsed().as_secs_f32() * 1000.;
        if done {
            self.frame += 1;
            if self.frame > args.warmup {
                let thread_ms = thread_start
                    .and_then(|before| tide_profiler::thread_cpu_time()?.checked_sub(before))
                    .map(|elapsed| elapsed.as_secs_f32() * 1000.);
                self.profiler
                    .record_measured(real, cpu, self.g.stats.gpu_ms, thread_ms);
            }
        }
        if args.frames > 0 && self.frame >= args.frames {
            if let Some(v) = &self.view {
                tracing::info!(tick=v.frame.tick,id=v.id,phase=?v.frame.status.phase,visible=?v.visible,ping=v.stats.ping_ms,"match state")
            }
            if args.address.is_some() {
                anyhow::ensure!(self.view.is_some(), "no snapshots received");
            }
            if self.view.is_none() {
                tracing::info!(
                    shots = self.range.shots,
                    kills = self.range.kills,
                    "training"
                );
            }
            let profile = self.profiler.summary();
            tracing::info!(feet=?p.body.feet,look=?p.look,ammo=p.kit.gun().ammo,frames=self.frame,calls=stats.calls,cells=?stats.cells,?profile,"run complete");
            if let Some(path) = &args.benchmark {
                let size = self.g.window.inner_size();
                let result = serde_json::json!({
                    "version":env!("CARGO_PKG_VERSION"),"arch":std::env::consts::ARCH,
                    "rendered_frames":self.frame,
                    "first_sample":self.frame.saturating_sub(profile.frames as u32),
                    "adapter":self.g.adapter, "os":std::env::consts::OS,
                    "size":[size.width,size.height],"settings":self.g.settings,
                    "cells":stats.cells,"cached_cascades":stats.cached_cascades,"draw_calls":stats.calls,
                    "textures":[stats.textures.loaded,stats.textures.total],"texture_errors":stats.textures.errors,
                    "mesh_bytes":stats.mesh_bytes,"report":profile,
                    "vram_bytes":stats.local_bytes,"wgpu_bytes":stats.allocated_bytes,
                    "samples_ms":self.profiler.samples().collect::<Vec<_>>(),
                    "clean":args.clean,"fixed_step":args.script || args.tour.is_some(),
                    "map":self.level.venue.key(), "tour_start":args.tour,"warmup_frames":args.warmup,
                    "processors":std::thread::available_parallelism().ok().map(|n|n.get()),
                });
                tide_core::atomic_write(path, &serde_json::to_vec_pretty(&result)?)?;
            }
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
        if self.args.movie.is_some() {
            return;
        }
        if let Some(g) = &mut self.game {
            if self.args.trace_input
                && let DeviceEvent::MouseMotion { delta } = &event
            {
                tracing::info!(frame = g.frame, ?delta, "raw mouse")
            }
            if !self.args.script && self.args.tour.is_none() {
                g.input.device(event)
            }
        }
    }
    fn window_event(&mut self, e: &ActiveEventLoop, _: WindowId, event: WindowEvent) {
        let Some(g) = &mut self.game else { return };
        if self.args.movie.is_none() {
            if (g.page == Page::Settings || (g.page == Page::Home && g.front.tab == Tab::Options))
                && g.prefs.settings_tab == ui::SettingsTab::Keys
                && g.prefs.controls.intercept(&event)
            {
                return;
            }
            g.g.event(&event);
            g.input.event(&event);
            match &event {
                WindowEvent::KeyboardInput {
                    event,
                    is_synthetic,
                    ..
                } if event.physical_key == winit::keyboard::PhysicalKey::Code(Key::KeyK)
                    && !event.repeat =>
                {
                    if !*is_synthetic || !event.state.is_pressed() {
                        g.push_to_talk(event.state.is_pressed());
                    }
                }
                WindowEvent::Focused(false) | WindowEvent::CloseRequested => g.mic.release(),
                _ => {}
            }
        }
        match event {
            WindowEvent::CloseRequested => {
                if g.movie.is_some() {
                    self.error = Some(anyhow::anyhow!("Movie export cancelled"));
                } else {
                    g.save();
                }
                e.exit()
            }
            WindowEvent::Focused(true) => g.had_focus = true,
            WindowEvent::Focused(false)
                if g.had_focus && self.args.frames == 0 && g.page == Page::Play =>
            {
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
    let result = run();
    if let Err(error) = &result {
        profile::report(error);
    }
    result
}

fn run() -> Result<()> {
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
