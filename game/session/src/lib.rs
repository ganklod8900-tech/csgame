//! Independent client transport. The owning thread polls at simulation rate,
//! so network IO and authority updates do not depend on the GPU frame rate.
pub mod connection;
mod radio;
use anyhow::Result;
use bw_bots::{Difficulty, Squad};
use bw_modes::{Phase, Rules};
use bw_shared::{
    Command, Level, Venue,
    arena::{Arena, Frame},
    wire::{Action, Notice},
};
use connection::Connection;
pub use radio::{Radio, RadioStats};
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
    Local(Rules, Difficulty, usize),
    Remote(SocketAddr),
}
#[derive(Clone)]
pub struct View {
    pub id: usize,
    pub frame: Frame,
    pub visible: [bool; 10],
    pub rules: Rules,
    pub stats: NetworkStats,
    pub waiting_for: u8,
    pub marks: bw_shared::callouts::SquadMarks,
    pub instant: Instant,
}
// Input sampled before a spawn or a change of team cannot control the new body.
#[derive(Clone, Copy, PartialEq, Eq)]
struct Control {
    id: usize,
    round: u16,
    alive: bool,
}
impl Control {
    fn of(id: usize, frame: &Frame) -> Self {
        Self {
            id,
            round: frame.status.round,
            alive: frame.players[id].alive(),
        }
    }
}
/// Physical state after the latest render sample. This is distinct from a
/// short press that started and ended between two simulation steps.
#[derive(Clone, Copy, Debug, Default)]
pub struct HeldButtons {
    pub fire: bool,
    pub jump: bool,
}

#[derive(Default)]
struct Exchange {
    controlled: Option<Control>,
    command: Command,
    held: HeldButtons,
    updated: bool,
    actions: Vec<Action>,
    notices: Vec<Notice>,
    latest: Option<View>,
    error: Option<String>,
    paused: bool,
}

impl Exchange {
    fn publish(
        &mut self,
        mut cmd: Command,
        held: Option<HeldButtons>,
        paused: bool,
        controlled: Option<Control>,
    ) {
        // Entering UI cancels unconsumed taps and immediately releases movement
        // even when the graphics surface stops producing frames while minimized.
        if let Some(buttons) = held.filter(|_| !paused) {
            if self.updated && self.controlled == controlled {
                cmd.trigger.reload |= self.command.trigger.reload;
                cmd.trigger.fire |= self.command.trigger.fire;
                cmd.motion.jump |= self.command.motion.jump;
                if cmd.trigger.select == 0 {
                    cmd.trigger.select = self.command.trigger.select;
                }
            }
            self.held = buttons;
            self.updated = true;
        } else {
            cmd = Command::idle(cmd.look);
            self.held = HeldButtons::default();
            self.updated = false;
        }
        self.controlled = controlled;
        self.command = cmd;
        self.paused = paused;
    }

    fn consume(&mut self) -> Command {
        let cmd = self.command;
        self.updated = false;
        self.command.trigger.reload = false;
        self.command.trigger.select = 0;
        self.command.trigger.fire = self.held.fire;
        self.command.motion.jump = self.held.jump;
        cmd
    }
}

pub struct Live {
    stop: Arc<AtomicBool>,
    state: Arc<Mutex<Exchange>>,
    worker: Option<JoinHandle<()>>,
    pub kind: MatchKind,
    pub radio: Option<Radio>,
}
impl Live {
    pub fn launch(kind: MatchKind, name: String) -> Result<Self> {
        Self::launch_with_audio(kind, name, None)
    }
    pub fn launch_with_audio(
        kind: MatchKind,
        name: String,
        audio: Option<tide_voice::Output>,
    ) -> Result<Self> {
        Self::launch_at(Venue::default(), kind, name, audio)
    }
    pub fn launch_at(
        venue: Venue,
        kind: MatchKind,
        name: String,
        audio: Option<tide_voice::Output>,
    ) -> Result<Self> {
        let (radio, relay) = if let (MatchKind::Remote(_), Some(out)) = (kind, audio) {
            let (radio, relay) = Radio::connect(out);
            (Some(radio), Some(relay))
        } else {
            (None, None)
        };
        let state = Arc::new(Mutex::new(Exchange::default()));
        let stop = Arc::new(AtomicBool::new(false));
        let status = state.clone();
        let end = stop.clone();
        let worker = thread::Builder::new().name("match".into()).spawn(move || {
            if let Err(e) = run(venue, kind, name, &status, &end, relay) {
                status.lock().unwrap().error = Some(format!("{e:#}"))
            }
        })?;
        Ok(Self {
            stop,
            state,
            worker: Some(worker),
            radio,
            kind,
        })
    }
    pub fn send(&self, cmd: Command, held: Option<HeldButtons>, paused: bool, view: Option<&View>) {
        let controlled = view.map(|v| Control::of(v.id, &v.frame));
        self.state
            .lock()
            .unwrap()
            .publish(cmd, held, paused, controlled);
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
fn run(
    venue: Venue,
    kind: MatchKind,
    name: String,
    state: &Mutex<Exchange>,
    stop: &AtomicBool,
    mut relay: Option<radio::Relay>,
) -> Result<()> {
    let root = asset_dir();
    let level = Level::load_at(&root, venue)?;
    let mut remote = None;
    let mut local = None;
    let mut owner = 0;
    let mut switched = None;
    match kind {
        MatchKind::Remote(addr) => remote = Some(Connection::connect(addr, &name, &level)?),
        MatchKind::Local(rules, difficulty, faction) => {
            anyhow::ensure!(faction < 2, "Bad team");
            owner = faction * 5;
            let nav = NavMesh::load(venue.file(&root, "nav"), &level.world)
                .unwrap_or_else(|_| NavMesh::bake(&level.world));
            let mut arena = Arena::new(&level, rules.validate()?);
            arena.frame.players[owner].bot = false;
            arena.frame.players[owner].name = name.clone();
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
        let (mut cmd, paused, controlled) = {
            let mut x = state.lock().unwrap();
            actions.append(&mut x.actions);
            (x.consume(), x.paused, x.controlled)
        };
        seq = seq.wrapping_add(1);
        cmd.seq = seq;
        let (hz, view) = if let Some(c) = remote.as_mut() {
            for a in actions.drain(..) {
                if !c.request(a) {
                    tracing::warn!("Reliable action backlog")
                }
            }
            if let (Some(id), Some(frame)) = (c.id, &c.frame)
                && controlled != Some(Control::of(id, frame))
            {
                cmd = Command::idle(frame.players[id].look);
            }
            c.update(&level, cmd)?;
            if let Some(r) = &mut relay {
                r.tick(c)?;
            }
            notices.extend(c.notices());
            let v = c.presentation().map(|(frame, visible)| View {
                id: c.id.unwrap(),
                frame,
                visible,
                rules: c.rules,
                stats: c.stats.clone(),
                waiting_for: c.waiting_for,
                marks: c.marks,
                instant: now,
            });
            (c.rules.hz, v)
        } else {
            let (arena, nav, squad) = local.as_mut().unwrap();
            for action in actions.drain(..) {
                match action {
                    Action::Mark(request) if !paused => {
                        arena.mark(&level, owner, request);
                    }
                    Action::Buy(item) => notices.push(Notice::Purchase {
                        ok: arena.buy(&level, owner, item),
                    }),
                    Action::Say(text) => notices.push(Notice::Line {
                        from: Some(owner as u8),
                        text,
                    }),
                    Action::SwitchTeam if switched != Some(arena.frame.status.round) => {
                        let other = (owner + 5) % 10;
                        if arena.change_squad(&level, owner, other) {
                            owner = other;
                            switched = Some(arena.frame.status.round);
                        }
                    }
                    Action::Rematch if arena.frame.status.phase == Phase::Final => {
                        *arena = Arena::new(&level, arena.rules);
                        switched = None;
                        arena.frame.players[owner].bot = false;
                        arena.frame.players[owner].name = name.clone();
                        *squad = Squad::new(squad.difficulty)
                    }
                    _ => (),
                }
            }
            if !paused && controlled.is_some() {
                let mut commands = squad.update(&level, nav, arena);
                if controlled != Some(Control::of(owner, &arena.frame)) {
                    cmd = Command {
                        seq,
                        ..Command::idle(arena.frame.players[owner].look)
                    };
                }
                commands[owner] = cmd;
                arena.step(&level, commands, [0; 10]);
                notices.extend(arena.events.iter().copied().map(Notice::Event));
            }
            let mut stats = NetworkStats::default();
            stats.tick_ms = now.elapsed().as_secs_f32() * 1000.;
            (
                arena.rules.hz,
                Some(View {
                    id: owner,
                    frame: arena.frame.clone(),
                    visible: [true; 10],
                    rules: arena.rules,
                    stats,
                    waiting_for: 0,
                    marks: arena.squad_marks(owner),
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

#[cfg(test)]
mod command_tests {
    use super::*;

    const PILOT: Control = Control {
        id: 2,
        round: 3,
        alive: true,
    };
    const DOWN: HeldButtons = HeldButtons {
        fire: true,
        jump: true,
    };

    fn tap() -> Command {
        let mut cmd = Command::default();
        cmd.trigger.fire = true;
        cmd.trigger.reload = true;
        cmd.trigger.select = 2;
        cmd.motion.jump = true;
        cmd
    }
    fn neutral(c: Command) {
        assert!(!c.trigger.fire && !c.trigger.reload && !c.motion.jump);
        assert_eq!(c.trigger.select, 0);
        assert!(!c.interact && !c.trigger.zoom);
        assert_eq!(c.motion.axis.length_squared(), 0.);
    }

    #[test]
    fn a_completed_click_is_only_visible_for_one_simulation_step() {
        for render_samples in [1, 2, 4, 16] {
            let mut e = Exchange::default();
            let released = Some(HeldButtons::default());
            e.publish(tap(), released, false, Some(PILOT));
            for _ in 1..render_samples {
                e.publish(Command::default(), released, false, Some(PILOT));
            }
            let first = e.consume();
            assert!(first.trigger.fire && first.trigger.reload && first.motion.jump);
            assert_eq!(first.trigger.select, 2);
            // A long frame must not turn this click into an automatic burst.
            for _ in 0..128 {
                neutral(e.consume());
            }
        }
    }

    #[test]
    fn a_hold_survives_slow_rendering_and_a_release_finishes_it() {
        let mut e = Exchange::default();
        e.publish(tap(), Some(DOWN), false, Some(PILOT));
        e.consume();
        for _ in 0..8 {
            let cmd = e.consume();
            assert!(cmd.trigger.fire && cmd.motion.jump);
            assert!(!cmd.trigger.reload);
            assert_eq!(cmd.trigger.select, 0);
        }
        e.publish(
            Command::default(),
            Some(HeldButtons::default()),
            false,
            Some(PILOT),
        );
        neutral(e.consume());
    }

    #[test]
    fn focus_and_possession_changes_discard_stale_input() {
        for paused in [true, false] {
            let mut e = Exchange::default();
            let mut old = tap();
            old.interact = true;
            old.motion.axis.x = 1.;
            old.trigger.zoom = true;
            old.look.yaw = 0.83;
            e.publish(old, Some(DOWN), false, Some(PILOT));
            e.publish(old, None, paused, Some(PILOT));
            let c = e.consume();
            neutral(c);
            assert_eq!(c.look.yaw, old.look.yaw);
            neutral(e.consume());
        }
        for new in [
            Control { id: 6, ..PILOT },
            Control { round: 4, ..PILOT },
            Control {
                alive: false,
                ..PILOT
            },
        ] {
            let mut e = Exchange::default();
            e.publish(tap(), Some(DOWN), false, Some(PILOT));
            e.publish(
                Command::default(),
                Some(HeldButtons::default()),
                false,
                Some(new),
            );
            neutral(e.consume());
        }
    }
}
