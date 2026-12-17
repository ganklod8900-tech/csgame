//! Independent client transport. The owning thread polls at simulation rate,
//! so network IO and authority updates do not depend on the GPU frame rate.
pub mod connection;
use anyhow::Result;
use bw_bots::{Difficulty, Squad};
use bw_modes::{Phase, Rules};
use bw_shared::{
    Command, Level,
    arena::{Arena, Frame},
    wire::{Action, Notice},
};
use connection::Connection;
use std::{
    net::SocketAddr,
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, Ordering},
    },
    thread::{self, JoinHandle},
    time::{Duration, Instant},
};
use tide_core::asset_dir;
use tide_nav::NavMesh;
use tide_net::NetworkStats;

#[derive(Clone, Copy, Debug)]
pub enum MatchKind {
    Local(Rules, Difficulty),
    Remote(SocketAddr),
}
#[derive(Clone)]
pub struct View {
    pub id: usize,
    pub frame: Frame,
    pub visible: [bool; 10],
    pub rules: Rules,
    pub stats: NetworkStats,
    pub instant: Instant,
}
#[derive(Default)]
struct Exchange {
    command: Command,
    updated: bool,
    actions: Vec<Action>,
    notices: Vec<Notice>,
    latest: Option<View>,
    error: Option<String>,
    paused: bool,
}
pub struct Live {
    stop: Arc<AtomicBool>,
    state: Arc<Mutex<Exchange>>,
    worker: Option<JoinHandle<()>>,
    pub kind: MatchKind,
}
impl Live {
    pub fn launch(kind: MatchKind, name: String) -> Result<Self> {
        let state = Arc::new(Mutex::new(Exchange::default()));
        let stop = Arc::new(AtomicBool::new(false));
        let status = state.clone();
        let end = stop.clone();
        let worker = thread::Builder::new().name("match".into()).spawn(move || {
            if let Err(e) = run(kind, name, &status, &end) {
                status.lock().unwrap().error = Some(format!("{e:#}"))
            }
        })?;
        Ok(Self {
            stop,
            state,
            worker: Some(worker),
            kind,
        })
    }
    pub fn send(&self, mut cmd: Command, paused: bool) {
        let mut state = self.state.lock().unwrap();
        // Preserve edges from frames shorter than a network step.
        if state.updated {
            cmd.trigger.reload |= state.command.trigger.reload;
            cmd.trigger.fire |= state.command.trigger.fire;
            cmd.motion.jump |= state.command.motion.jump;
            if cmd.trigger.select == 0 {
                cmd.trigger.select = state.command.trigger.select
            }
        }
        state.command = cmd;
        state.updated = true;
        state.paused = paused;
    }
    pub fn action(&self, a: Action) {
        let mut state = self.state.lock().unwrap();
        if state.actions.len() < 48 && a.valid() {
            state.actions.push(a)
        }
    }
    pub fn read(&self, notices: &mut Vec<Notice>) -> Result<Option<View>> {
        let mut state = self.state.lock().unwrap();
        if let Some(error) = state.error.take() {
            anyhow::bail!(error)
        }
        notices.append(&mut state.notices);
        Ok(state.latest.take())
    }
}
impl Drop for Live {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Release);
        if let Some(handle) = self.worker.take() {
            handle.thread().unpark();
            let _ = handle.join();
        }
    }
}
fn run(kind: MatchKind, name: String, state: &Mutex<Exchange>, stop: &AtomicBool) -> Result<()> {
    let root = asset_dir();
    let level = Level::load(&root)?;
    let mut remote = None;
    let mut local = None;
    match kind {
        MatchKind::Remote(addr) => remote = Some(Connection::connect(addr, &name, &level)?),
        MatchKind::Local(rules, difficulty) => {
            let nav = NavMesh::load(root.join("maps/caldera.nav"), &level.world)
                .unwrap_or_else(|_| NavMesh::bake(&level.world));
            let mut arena = Arena::new(&level, rules.validate()?);
            arena.frame.players[0].bot = false;
            arena.frame.players[0].name = name.clone();
            local = Some((arena, nav, Squad::new(difficulty)));
        }
    }
    let mut due = Instant::now();
    let mut seq = 0u32;
    let mut actions = vec![];
    let mut notices = vec![];
    while !stop.load(Ordering::Acquire) {
        let now = Instant::now();
        if due > now {
            thread::park_timeout(due - now);
            continue;
        }
        if now.saturating_duration_since(due) > Duration::from_millis(125) {
            due = now
        }
        let (mut cmd, paused) = {
            let mut x = state.lock().unwrap();
            actions.append(&mut x.actions);
            let c = x.command;
            x.updated = false;
            x.command.trigger.reload = false;
            x.command.trigger.select = 0;
            (c, x.paused)
        };
        seq = seq.wrapping_add(1);
        cmd.seq = seq;
        let (hz, view) = if let Some(c) = remote.as_mut() {
            for a in actions.drain(..) {
                if !c.request(a) {
                    tracing::warn!("Reliable action backlog")
                }
            }
            c.update(&level, cmd)?;
            notices.extend(c.notices());
            let v = c.presentation().map(|(frame, visible)| View {
                id: c.id.unwrap(),
                frame,
                visible,
                rules: c.rules,
                stats: c.stats.clone(),
                instant: now,
            });
            (c.rules.hz, v)
        } else {
            let (arena, nav, squad) = local.as_mut().unwrap();
            for action in actions.drain(..) {
                match action {
                    Action::Buy(item) => notices.push(Notice::Purchase {
                        ok: arena.buy(&level, 0, item),
                    }),
                    Action::Say(text) => notices.push(Notice::Line {
                        from: Some(0),
                        text,
                    }),
                    Action::Rematch if arena.frame.status.phase == Phase::Final => {
                        *arena = Arena::new(&level, arena.rules);
                        arena.frame.players[0].bot = false;
                        arena.frame.players[0].name = name.clone();
                        *squad = Squad::new(squad.difficulty)
                    }
                    _ => (),
                }
            }
            if !paused {
                let mut commands = squad.update(&level, nav, arena);
                commands[0] = cmd;
                arena.step(&level, commands, [0; 10]);
                notices.extend(arena.events.iter().copied().map(Notice::Event));
            }
            let mut stats = NetworkStats::default();
            stats.tick_ms = now.elapsed().as_secs_f32() * 1000.;
            (
                arena.rules.hz,
                Some(View {
                    id: 0,
                    frame: arena.frame.clone(),
                    visible: [true; 10],
                    rules: arena.rules,
                    stats,
                    instant: now,
                }),
            )
        };
        {
            let mut x = state.lock().unwrap();
            if x.notices.len() + notices.len() > 256 {
                x.notices.clear()
            }
            x.notices.append(&mut notices);
            x.latest = view;
        }
        due += Duration::from_secs_f64(1. / hz as f64);
    }
    Ok(())
}
