//! Headless UDP host. Socket polling, input budgets, rules, records and replication.
//! Deliberately has no dependency on winit, audio, wgpu, glTF or Blender.
mod handshake;
mod receive;
pub mod rounds;
use anyhow::{Context, Result, ensure};
use bw_bots::{Difficulty, Squad};
use bw_modes::{Mode, Phase, Rules};
use bw_shared::{
    Command, Event, Level, Venue,
    arena::{Arena, CALLSIGNS},
    replay,
    wire::*,
};
use handshake::{Budget, Gate};
pub use receive::ReaderStats;
use serde::{Deserialize, Serialize};
use std::net::UdpSocket;
use std::{
    collections::{HashMap, VecDeque},
    fs::OpenOptions,
    io::Write,
    net::{IpAddr, SocketAddr},
    path::{Path, PathBuf},
    time::{Duration, Instant},
};
use tide_nav::NavMesh;
use tide_net::{
    Assembler, Bucket, Channel, Commands, History, MAX_PACKET, MTU, fragment, pack_into, unpack,
};
use tide_profiler::thread_cpu_time;
use tracing::{info, warn};
#[derive(Clone, Serialize, Deserialize, Debug)]
#[serde(default)]
pub struct Config {
    pub map: Venue,
    pub name: String,
    pub bind: SocketAddr,
    pub rules: Rules,
    pub bots: bool,
    pub difficulty: Difficulty,
    pub record: Option<PathBuf>,
    pub reports: PathBuf,
    pub stop_after: Option<u32>,
    /// Offload socket reads in serve(). Manual tick() calls poll the socket directly.
    pub receive_worker: bool,
    /// Hold the final score for two seconds, then exit without a rematch.
    pub once: bool,
    pub wait_for_players: u8,
}
impl Default for Config {
    fn default() -> Self {
        Self {
            map: Venue::default(),
            name: "Caldera / Open".into(),
            bind: SocketAddr::from(([0, 0, 0, 0], PORT)),
            rules: Rules::default(),
            bots: true,
            difficulty: Difficulty::Operator,
            record: None,
            reports: "user/reports.jsonl".into(),
            stop_after: None,
            receive_worker: false,
            once: false,
            wait_for_players: 1,
        }
    }
}
struct Peer {
    addr: SocketAddr,
    token: u128,
    nonce: u64,
    seen: Instant,
    ack: u32,
    clock: u32,
    sequence: u32,
    commands: Commands<Command>,
    latest: Command,
    control_since: u32,
    missed: u8,
    use_grace: u8,
    notices: Channel<Notice>,
    sent: History,
    events: Vec<Event>,
    rate: Bucket,
    actions: Bucket,
    confirmed: bool,
    swapped_round: Option<u16>,
    reports: Bucket,
    radio: Bucket,
    stream: u32,
    last_voice: Option<u32>,
    times: VecDeque<(u32, Instant)>,
    latency: f32,
    echo: u32,
}
impl Peer {
    fn new(addr: SocketAddr, nonce: u64, look: tide_core::Look, hz: u16) -> Self {
        Self {
            addr,
            token: rand::random::<u128>().max(1),
            nonce,
            seen: Instant::now(),
            ack: 0,
            clock: 0,
            sequence: 0,
            commands: Commands::new(hz as u32 * 4),
            latest: Command::idle(look),
            control_since: 0,
            missed: 0,
            use_grace: (3 * hz / 64) as u8,
            notices: Channel::default(),
            sent: Default::default(),
            events: Vec::with_capacity(18),
            rate: Bucket::new(hz as f32 * 1.7, 72.),
            actions: Bucket::new(6., 10.),
            confirmed: false,
            swapped_round: None,
            reports: Bucket::new(0.10, 2.),
            radio: Bucket::new(52., 7.),
            stream: rand::random(),
            last_voice: None,
            times: Default::default(),
            latency: 0.,
            echo: 0,
        }
    }
    fn spawn(&mut self, look: tide_core::Look, tick: u32) {
        self.latest = Command::idle(look);
        self.control_since = tick;
        self.missed = 0;
        self.commands.discard();
    }
    fn command(&mut self, using_device: bool) -> Command {
        if let Some(mut c) = self.commands.pop() {
            // A burst of late packets is one simulation step. Keep at most
            // two more commands queued and merge discrete button edges.
            while self.commands.backlog() > 2 {
                let mut next = self.commands.pop().unwrap();
                next.trigger.fire |= c.trigger.fire;
                next.trigger.reload |= c.trigger.reload;
                next.motion.jump |= c.motion.jump;
                if next.trigger.select == 0 {
                    next.trigger.select = c.trigger.select;
                }
                c = next;
            }
            self.latest = c;
            self.missed = 0;
            return c;
        }
        self.missed = self.missed.saturating_add(1);
        // Preserve movement over a short gap, never manufacture an extra fire edge.
        let mut cmd = if self.missed <= 3 {
            let mut cmd = self.latest;
            cmd.trigger.fire = false;
            cmd.trigger.select = 0;
            cmd.trigger.reload = false;
            cmd
        } else {
            Command::idle(self.latest.look)
        };
        // A missing datagram isn't a release of a held button. Bridge only
        // an existing server-confirmed action, for at most 46.875 ms at
        // both tickrates. Arena still checks life, grounding, range and LOS.
        cmd.interact = using_device && self.latest.interact && self.missed <= self.use_grace;
        cmd
    }
    fn acknowledge(&mut self, echo: u32, now: Instant) {
        if echo <= self.echo {
            return;
        }
        if let Some((_, ts)) = self.times.iter().find(|(id, _)| *id == echo) {
            let seconds = now.saturating_duration_since(*ts).as_secs_f32().min(0.4);
            self.latency = if self.echo == 0 {
                seconds
            } else {
                self.latency * 0.88 + seconds * 0.12
            };
            self.echo = echo;
        }
    }
    fn notify(&mut self, n: Notice) {
        if self.notices.backlog() >= 40 && matches!(n, Notice::Line { from: Some(_), .. }) {
            return;
        }
        if !self.notices.queue(n) {
            warn!(peer=%self.addr,"reliable queue full")
        }
    }
}
#[derive(Default, Serialize, Debug, Clone)]
pub struct Metrics {
    pub tickrate: u16,
    pub mode: Mode,
    pub snapshots: u64,
    pub max_batch: u32,
    #[serde(flatten)]
    pub timeline: rounds::Timeline,
    pub ticks: u32,
    pub rejected: u64,
    pub source_rejections: u64,
    pub shared_ip_inputs: u64,
    pub received: u64,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub reader: Option<ReaderStats>,
    pub receive_yields: u32,
    pub continued_use_ticks: u64,
    pub expired_uses: u64,
    pub send_errors: u64,
    pub receive_us: u64,
    pub socket_read_us: u64,
    pub packet_handling_us: u64,
    pub longest_read_us: u64,
    pub longest_handler_us: u64,
    pub simulation_us: u64,
    pub replication_us: u64,
    pub sent: u64,
    pub voice_frames: u64,
    pub voice_deliveries: u64,
    pub bytes: u64,
    pub full_bytes: u64,
    pub delta_bytes: u64,
    pub joins: u64,
    /// CPU time of the simulation thread, not process-wide wall time.
    pub thread_cpu_us: u64,
    pub cpu_samples: u32,
    /// The following measurements all describe the same worst wall tick.
    pub peak_tick: u32,
    pub peak_receive_us: u64,
    pub peak_packets: u32,
    pub peak_socket_read_us: u64,
    pub peak_packet_handling_us: u64,
    pub peak_simulation_us: u64,
    pub peak_replication_us: u64,
    pub peak_tick_cpu_us: u64,
    pub peak_cpu_known: bool,
    pub max_tick_us: u32,
    pub mean_tick_us: f64,
    pub p50_us: u32,
    pub p95_us: u32,
    pub p99_us: u32,
    pub over_budget: u32,
    /// Timer dispatch lag is separate from the cost of simulating the tick.
    pub late_starts: u32,
    pub discarded_ticks: u64,
    pub peak_lag_us: u64,
    pub actual_hz: f64,
}
const TICK_WINDOW: usize = 16_384;

#[derive(Default)]
struct ReceiveSample {
    packets: u32,
    read: Duration,
    dispatch: Duration,
    longest_read: Duration,
    longest_handler: Duration,
}

struct TickSample {
    parts: ReceiveSample,
    receive: Duration,
    simulate: Duration,
    replicate: Duration,
    cpu: Option<Duration>,
}

impl Metrics {
    fn record(&mut self, sample: TickSample, hz: u16, window: &mut Vec<u32>) -> u32 {
        let micros = |t: Duration| t.as_micros() as u64;
        let total = micros(sample.receive + sample.simulate + sample.replicate)
            .min(u64::from(u32::MAX)) as u32;
        let rx = sample.parts;
        self.receive_us += micros(sample.receive);
        self.socket_read_us += micros(rx.read);
        self.packet_handling_us += micros(rx.dispatch);
        self.longest_read_us = self.longest_read_us.max(micros(rx.longest_read));
        self.longest_handler_us = self.longest_handler_us.max(micros(rx.longest_handler));
        self.simulation_us += micros(sample.simulate);
        self.replication_us += micros(sample.replicate);
        if let Some(cpu) = sample.cpu {
            self.thread_cpu_us += micros(cpu);
            self.cpu_samples += 1;
        }
        if window.len() < TICK_WINDOW {
            window.push(total);
        } else {
            // Before incrementing, ticks points at the oldest sample.
            window[self.ticks as usize % TICK_WINDOW] = total;
        }
        self.ticks += 1;
        if self.ticks == 1 || total > self.max_tick_us {
            self.max_tick_us = total;
            self.peak_tick = self.ticks;
            self.peak_receive_us = micros(sample.receive);
            self.peak_packets = rx.packets;
            self.peak_socket_read_us = micros(rx.read);
            self.peak_packet_handling_us = micros(rx.dispatch);
            self.peak_simulation_us = micros(sample.simulate);
            self.peak_replication_us = micros(sample.replicate);
            self.peak_cpu_known = sample.cpu.is_some();
            self.peak_tick_cpu_us = sample.cpu.map(micros).unwrap_or_default();
        }
        self.over_budget += u32::from(total > 1_000_000 / u32::from(hz));
        self.mean_tick_us += (f64::from(total) - self.mean_tick_us) / f64::from(self.ticks);
        total
    }
}
/// Keep the scheduled time grid through short OS stalls. Only two missed
/// steps can follow the current tick, even after suspend/resume. Discarded
/// wall time never turns into an oversized movement, shot or physics step.
fn skipped_slots(period: Duration, delay: Duration) -> u32 {
    let missed = delay.as_nanos() / period.as_nanos();
    missed.saturating_sub(2).min((u32::MAX - 1) as u128) as u32
}
/// Each client still receives 32 states per second. Adjacent player slots
/// are scheduled on successive ticks. Opponents with the same roster index
/// start half a snapshot interval apart. This also balances partially filled
/// servers because players are assigned to alternating squads.
fn snapshot_due(slot: usize, tick: u32, hz: u16) -> bool {
    debug_assert!(slot < 10 && matches!(hz, 64 | 128));
    let period = u32::from(hz) / 32;
    let squad = (slot / 5) as u32;
    let lane = (slot % 5) as u32 + squad * (period / 2);
    tick % period == lane % period
}

pub struct Host {
    pub config: Config,
    pub arena: Arena,
    peers: [Option<Peer>; 10],
    level: Level,
    nav: NavMesh,
    bots: Squad,
    content: u32,
    packet: u32,
    assembler: Assembler,
    outbound: Box<[u8]>,
    delta_buffer: Vec<u8>,
    pub metrics: Metrics,
    recorder: Option<replay::Writer>,
    rates: HashMap<IpAddr, Budget>,
    gate: Gate,
    capture: rounds::Capture,
    samples: Vec<u32>,
    record_ready: bool,
}
impl Host {
    pub fn new(mut config: Config, root: &Path) -> Result<Self> {
        config.rules.validate()?;
        ensure!(config.wait_for_players <= 10, "At most 10 players");
        ensure!(
            config.rules.mode != Mode::Training,
            "Use breakwater --range for private training"
        );
        config.name = clean(&config.name, 48);
        if config.map == Venue::Fjell && config.name == "Caldera / Open" {
            config.name = "Fjell / Open".into();
        }
        let level = Level::load_at(root, config.map)?;
        info!(map = %level.world.map.name, "loaded arena");
        let content = content_id(&level);
        let nav = NavMesh::load(config.map.file(root, "nav"), &level.world)
            .unwrap_or_else(|_| NavMesh::bake(&level.world));
        let mut arena = Arena::new(&level, config.rules);
        arena.match_seed = rand::random();
        if !config.bots {
            for i in 0..10 {
                arena.set_enabled(i, false)
            }
        }
        let bots = Squad::new(config.difficulty);
        let recorder = if let Some(file) = &config.record {
            if let Some(p) = file.parent() {
                std::fs::create_dir_all(p)?
            }
            ensure!(!file.exists(), "Recording exists: {}", file.display());
            Some(replay::Writer::create(file, config.rules, &level)?)
        } else {
            None
        };
        let rules = config.rules;
        Ok(Self {
            config,
            arena,
            peers: std::array::from_fn(|_| None),
            level,
            nav,
            bots,
            content,
            packet: 0,
            assembler: Default::default(),
            outbound: vec![0; MAX_PACKET].into_boxed_slice(),
            delta_buffer: Vec::new(),
            metrics: Metrics {
                tickrate: rules.hz,
                mode: rules.mode,
                ..Default::default()
            },
            recorder,
            rates: Default::default(),
            gate: Default::default(),
            capture: rounds::Capture::new(rules.hz),
            samples: Vec::with_capacity(TICK_WINDOW),
            record_ready: true,
        })
    }
    fn roster(&self) -> [String; 10] {
        self.arena.frame.players.each_ref().map(|p| p.name.clone())
    }
    fn broadcast(&mut self, n: Notice) {
        for peer in self.peers.iter_mut().flatten() {
            peer.notify(n.clone());
        }
    }
    fn announce(&mut self) {
        self.broadcast(Notice::Roster(Box::new(self.roster())))
    }
    fn disconnect(&mut self, id: usize) {
        if let Some(p) = self.peers[id].take() {
            info!(id,peer=%p.addr,"player left");
            let player = &mut self.arena.frame.players[id];
            player.bot = true;
            player.name = CALLSIGNS[id].into();
            if !self.config.bots {
                self.arena.set_enabled(id, false)
            }
            self.announce();
        }
    }
    fn reject(&mut self, addr: SocketAddr, reason: &str) {
        self.metrics.rejected += 1;
        if self.metrics.rejected <= 5 || self.metrics.rejected.is_power_of_two() {
            warn!(peer=%addr,rejected=self.metrics.rejected,"ignored packet: {reason}")
        }
    }
    fn send(&mut self, socket: &UdpSocket, addr: SocketAddr, msg: &Answer) -> Result<()> {
        let data = pack_into(msg, &mut self.outbound)?;
        self.packet = self.packet.wrapping_add(1);
        fragment(data, self.packet, |d| {
            if let Ok(n) = socket.send_to(d, addr) {
                self.metrics.sent += 1;
                self.metrics.bytes += n as u64;
            } else {
                self.metrics.send_errors += 1;
            }
        })?;
        Ok(())
    }
    fn active_squads(&self) -> [u8; 2] {
        let now = Instant::now();
        let mut squads = [0; 2];
        for (id, slot) in self.peers.iter().enumerate() {
            if slot.as_ref().is_some_and(|p| {
                p.confirmed && now.saturating_duration_since(p.seen) < Duration::from_secs(4)
            }) {
                squads[id / 5] += 1;
            }
        }
        squads
    }
    pub fn humans(&self) -> u8 {
        self.active_squads().iter().sum()
    }
    fn waiting_for(&self) -> u8 {
        let squads = self.active_squads();
        let total = self
            .config
            .wait_for_players
            .saturating_sub(squads.iter().sum());
        // Do not start a team round against an empty side. During combat,
        // let the round conclude normally when an opponent explicitly quits.
        if !self.config.bots
            && self.config.wait_for_players != 0
            && self.arena.frame.status.phase == Phase::Buy
            && matches!(self.config.rules.mode, Mode::Relay | Mode::TeamDeathmatch)
        {
            total.max(squads.iter().filter(|&&n| n == 0).count() as u8)
        } else {
            total
        }
    }
    fn slot(&self, addr: SocketAddr, token: u128) -> Option<usize> {
        self.peers.iter().position(|p| {
            p.as_ref()
                .is_some_and(|p| p.addr == addr && p.token == token)
        })
    }
    fn welcome(&mut self, socket: &UdpSocket, id: usize) -> Result<()> {
        let p = self.peers[id].as_ref().context("missing peer")?;
        let msg = Answer::Welcome {
            nonce: p.nonce,
            token: p.token,
            id: id as u8,
            rules: self.config.rules,
            names: self.roster(),
            tick: self.arena.frame.tick,
        };
        self.send(socket, p.addr, &msg)
    }
    fn assign(
        &mut self,
        socket: &UdpSocket,
        id: usize,
        addr: SocketAddr,
        nonce: u64,
        name: String,
    ) -> Result<()> {
        let name = if name.is_empty() {
            format!("Pilot {}", id + 1)
        } else {
            name
        };
        self.arena.occupy(&self.level, id, name);
        let mut peer = Peer::new(
            addr,
            nonce,
            self.arena.frame.players[id].look,
            self.config.rules.hz,
        );
        peer.spawn(
            self.arena.frame.players[id].look,
            self.arena.frame.tick.saturating_add(1),
        );
        if let Some(old) = self.peers[id].take() {
            peer.actions = old.actions;
            peer.reports = old.reports;
            peer.swapped_round = old.swapped_round;
        }
        self.peers[id] = Some(peer);
        self.metrics.joins += 1;
        info!(id,peer=%addr,"assigned slot");
        self.welcome(socket, id)?;
        self.announce();
        Ok(())
    }
    /// Only consulted when the normal per-IP bucket is empty. Ten clients
    /// behind one NAT can accumulate over 192 packets during a scheduling
    /// stall. Debit the next refill, only for recent, confirmed endpoints.
    fn shared_input_token(&mut self, addr: SocketAddr, now: Instant) -> Option<u128> {
        let mut count: u16 = 0;
        let mut token = None;
        for peer in self.peers.iter().flatten() {
            if peer.confirmed
                && peer.addr.ip() == addr.ip()
                && now.saturating_duration_since(peer.seen) < Duration::from_secs(4)
            {
                count += 1;
                if peer.addr == addr {
                    token = Some(peer.token);
                }
            }
        }
        let token = token?;
        if count < 2 {
            return None;
        }
        // At 128 Hz a further 125 ms per additional player. All ten
        // combined may advance at most 144 packets, or 70.3 ms of refill.
        let rate = &mut self.rates.get_mut(&addr.ip())?.packets;
        rate.allow_advance(now, (count - 1) * (self.config.rules.hz / 8))
            .then_some(token)
    }
    fn handle(&mut self, socket: &UdpSocket, addr: SocketAddr, data: &[u8]) -> Result<()> {
        let now = Instant::now();
        if self.rates.len() >= 1024 && !self.rates.contains_key(&addr.ip()) {
            return Ok(());
        }
        let advance = if self.rates.entry(addr.ip()).or_default().packets.allow(now) {
            None
        } else if let Some(token) = self.shared_input_token(addr, now) {
            Some(token)
        } else {
            self.metrics.source_rejections += 1;
            self.reject(addr, "source rate");
            return Ok(());
        };
        let Some(bytes) = self.assembler.push(data, false)? else {
            return Ok(());
        };
        let msg = unpack::<Request>(&bytes)?;
        if let Some(expected) = advance
            && !matches!(&msg, Request::Input { token, .. } if *token == expected)
        {
            self.metrics.source_rejections += 1;
            self.reject(addr, "shared source requires confirmed input");
            return Ok(());
        }
        if matches!(msg, Request::Probe { .. } | Request::Join { .. })
            && (!self
                .rates
                .get_mut(&addr.ip())
                .unwrap()
                .handshakes
                .allow(now)
                || !self.gate.allow(now))
        {
            self.reject(addr, "handshake rate");
            return Ok(());
        }
        match msg {
            Request::Probe { nonce, padding } => {
                if padding.len() != DISCOVERY_BYTES || padding.iter().any(|b| *b != 0) {
                    self.reject(addr, "probe size");
                    return Ok(());
                }
                self.send(
                    socket,
                    addr,
                    &Answer::Info {
                        nonce,
                        info: ServerInfo {
                            name: self.config.name.clone(),
                            mode: self.config.rules.mode,
                            hz: self.config.rules.hz,
                            version: VERSION,
                            humans: self.humans(),
                            capacity: 10,
                            map: clean(&self.level.world.map.name, 48),
                            content: self.content,
                        },
                    },
                )?
            }
            Request::Join {
                version,
                content,
                name,
                nonce,
                resume,
                proof,
            } => {
                if name.len() > 72 || nonce == 0 {
                    self.reject(addr, "join fields");
                    return Ok(());
                }
                if let Err(proof) = self.gate.verify(addr, nonce, proof, now) {
                    return self.send(socket, addr, &Answer::Challenge { nonce, proof });
                }
                if version != VERSION || content != self.content {
                    return self.send(
                        socket,
                        addr,
                        &Answer::Reject {
                            nonce,
                            reason: "Version or map data mismatch".into(),
                        },
                    );
                }
                if let Some(index) = self.peers.iter().position(|p| {
                    p.as_ref()
                        .is_some_and(|p| p.addr == addr && nonce == p.nonce)
                }) {
                    return self.welcome(socket, index);
                }
                let existing = self
                    .peers
                    .iter()
                    .position(|p| p.as_ref().is_some_and(|p| p.token == resume && resume != 0));
                if self
                    .peers
                    .iter()
                    .enumerate()
                    .any(|(i, p)| Some(i) != existing && p.as_ref().is_some_and(|p| p.addr == addr))
                {
                    self.reject(addr, "address already active");
                    return Ok(());
                }
                let Some(idx) = existing.or_else(|| {
                    [0, 5, 1, 6, 2, 7, 3, 8, 4, 9]
                        .into_iter()
                        .find(|&i| self.peers[i].is_none())
                }) else {
                    return self.send(
                        socket,
                        addr,
                        &Answer::Reject {
                            nonce,
                            reason: "Server full".into(),
                        },
                    );
                };
                self.assign(socket, idx, addr, nonce, clean(&name, 18))?;
            }
            Request::Voice {
                token,
                seq,
                expected_slot,
                block,
            } => {
                let Some(id) = self.slot(addr, token) else {
                    self.reject(addr, "radio session");
                    return Ok(());
                };
                let peer = self.peers[id].as_mut().unwrap();
                if self.config.rules.mode == Mode::Deathmatch
                    || !peer.confirmed
                    || now.saturating_duration_since(peer.seen) > Duration::from_secs(4)
                    || !peer.radio.allow(now)
                    || !block.valid()
                {
                    self.reject(addr, "radio policy");
                    return Ok(());
                }
                if id != expected_slot as usize {
                    return Ok(());
                }
                // An old datagram can arrive after a newer one. Suppress
                // duplicates at the relay instead of replaying stale sound.
                if peer
                    .last_voice
                    .is_some_and(|n| seq.wrapping_sub(n) as i32 <= 0)
                {
                    return Ok(());
                }
                peer.last_voice = Some(seq);
                let packet = tide_voice::Packet {
                    sender: id as u8,
                    stream: peer.stream,
                    seq,
                    block,
                };
                self.metrics.voice_frames += 1;
                for other in (id / 5 * 5)..(id / 5 * 5 + 5) {
                    if other == id {
                        continue;
                    }
                    let Some(dst) = self.peers[other].as_ref() else {
                        continue;
                    };
                    if !dst.confirmed
                        || now.saturating_duration_since(dst.seen) > Duration::from_secs(4)
                    {
                        continue;
                    }
                    let answer = Answer::Voice {
                        token: dst.token,
                        packet,
                    };
                    self.send(socket, dst.addr, &answer)?;
                    self.metrics.voice_deliveries += 1;
                }
            }
            Request::Bye { token } => {
                if let Some(i) = self.slot(addr, token) {
                    self.disconnect(i)
                }
            }
            Request::Input {
                token,
                clock,
                baseline,
                echo,
                ack,
                reliable,
                cmds,
            } => {
                let Some(id) = self.slot(addr, token) else {
                    self.reject(addr, "session token");
                    return Ok(());
                };
                let peer = self.peers[id].as_mut().unwrap();
                if !peer.rate.allow(now) {
                    self.reject(addr, "packet rate");
                    return Ok(());
                }
                if cmds.samples().iter().any(|c| {
                    !c.valid()
                        || c.seq == 0
                        || c.seq.saturating_sub(peer.commands.consumed)
                            > self.config.rules.hz as u32 * 4
                }) || reliable.len() > ACTIONS
                    || reliable.iter().any(|e| !e.payload.valid())
                {
                    self.reject(addr, "invalid command");
                    return Ok(());
                }
                self.metrics.shared_ip_inputs += u64::from(advance.is_some());
                peer.confirmed = true;
                peer.seen = now;
                peer.clock = clock;
                peer.ack = baseline;
                peer.acknowledge(echo, now);
                peer.notices.confirm(ack);
                self.arena.frame.players[id].bot = false;
                if baseline >= peer.control_since && baseline <= self.arena.frame.tick {
                    for &c in cmds.samples() {
                        peer.commands.push(c.seq, c);
                    }
                }
                // A squad change can move the owner during this same batch.
                for action in reliable {
                    let Some(id) = self.slot(addr, token) else {
                        break;
                    };
                    let peer = self.peers[id].as_mut().unwrap();
                    if !peer.notices.accept(action.id) {
                        continue;
                    }
                    if peer.actions.allow(now) {
                        self.action(id, action.payload)?
                    } else {
                        self.reject(addr, "action rate")
                    }
                }
            }
        }
        Ok(())
    }
    fn action(&mut self, id: usize, action: Action) -> Result<()> {
        match action {
            Action::Buy(item) => {
                let ok = self.arena.buy(&self.level, id, item);
                self.peers[id]
                    .as_mut()
                    .unwrap()
                    .notify(Notice::Purchase { ok });
            }
            Action::Mark(request) => {
                if self.waiting_for() == 0
                    && self.peers[id]
                        .as_ref()
                        .is_some_and(|peer| request.tick >= peer.control_since)
                {
                    self.arena.mark(&self.level, id, request);
                }
            }
            Action::Say(t) => self.broadcast(Notice::Line {
                from: Some(id as u8),
                text: clean(&t, 96),
            }),
            Action::Report { target, reason } => {
                if id != target as usize
                    && self.peers[id]
                        .as_mut()
                        .unwrap()
                        .reports
                        .allow(Instant::now())
                {
                    let p = &self.config.reports;
                    if let Some(dir) = p.parent() {
                        std::fs::create_dir_all(dir)?
                    }
                    let record = serde_json::json!({"tick":self.arena.frame.tick,"reporter":id,"subject":target,"name":self.arena.frame.players[target as usize].name,"reason":clean(&reason,96)});
                    writeln!(
                        OpenOptions::new().create(true).append(true).open(p)?,
                        "{record}"
                    )?;
                    self.peers[id].as_mut().unwrap().notify(Notice::Line {
                        from: None,
                        text: "Жалоба сохранена на сервере".into(),
                    });
                }
            }
            Action::SwitchTeam => {
                let round = self.arena.frame.status.round;
                if self.peers[id]
                    .as_ref()
                    .is_some_and(|p| p.swapped_round != Some(round))
                    && let Some(other) =
                        (0..10).find(|i| i / 5 != id / 5 && self.peers[*i].is_none())
                    && self.arena.change_squad(&self.level, id, other)
                {
                    let mut p = self.peers[id].take().unwrap();
                    p.swapped_round = Some(round);
                    p.sent = History::default();
                    p.ack = 0;
                    p.events.clear();
                    p.spawn(
                        self.arena.frame.players[other].look,
                        self.arena.frame.tick.saturating_add(1),
                    );
                    self.peers[other] = Some(p);
                    self.announce();
                } else {
                    self.peers[id].as_mut().unwrap().notify(Notice::Line {
                        from: None,
                        text: "Смена команды сейчас недоступна".into(),
                    });
                }
            }
            Action::Rematch => {
                if !self.config.once && self.arena.frame.status.phase == Phase::Final {
                    self.restart()
                }
            }
        }
        Ok(())
    }
    fn restart(&mut self) {
        self.capture.rematch(&mut self.metrics);
        let names = self.roster();
        let tick = self.arena.frame.tick;
        self.arena = Arena::new(&self.level, self.config.rules);
        self.arena.match_seed = rand::random();
        self.arena.frame.tick = tick;
        self.bots = Squad::new(self.config.difficulty);
        for (i, name) in names.into_iter().enumerate() {
            if self.peers[i].is_some() {
                self.arena.frame.players[i].name = name;
                self.arena.frame.players[i].bot = false;
            } else if !self.config.bots {
                self.arena.set_enabled(i, false)
            }
        }
        for (i, entry) in self.peers.iter_mut().enumerate() {
            if let Some(peer) = entry {
                peer.swapped_round = None;
                peer.spawn(self.arena.frame.players[i].look, tick.saturating_add(1));
            }
        }
        self.record_ready = true;
    }
    fn apply(&mut self, waiting: bool) {
        for i in 0..10 {
            let Some(p) = &self.peers[i] else { continue };
            let elapsed = p.seen.elapsed().as_secs_f32();
            if elapsed > 20. || !p.confirmed && elapsed > 4. {
                self.disconnect(i)
            } else if elapsed > 4. && self.config.bots {
                self.arena.frame.players[i].bot = true
            }
        }
        if waiting {
            self.arena.frame.tick = self.arena.frame.tick.wrapping_add(1);
            self.arena.events.clear();
            for p in self.peers.iter_mut().flatten() {
                p.command(false);
            }
            return;
        }
        let old = self.arena.frame.status.phase;
        let old_round = self.arena.frame.status.round;
        let alive = self.arena.frame.players.each_ref().map(|p| p.alive());
        let mut inputs = self.bots.update(&self.level, &self.nav, &mut self.arena);
        let mut rewind = [0u8; 10];
        for (i, slot) in self.peers.iter_mut().enumerate() {
            if let Some(peer) = slot
                && !self.arena.frame.players[i].bot
            {
                let using = self.arena.frame.status.actor == Some(i as u8);
                inputs[i] = peer.command(using);
                if using && peer.missed > 0 && peer.latest.interact {
                    self.metrics.continued_use_ticks += u64::from(inputs[i].interact);
                    self.metrics.expired_uses += u64::from(peer.missed == peer.use_grace + 1);
                }
                // Interpolation uses a two-snapshot delay in addition to measured one-way transit.
                rewind[i] =
                    ((peer.latency * 0.5 + 0.0625) * self.config.rules.hz as f32).round() as u8;
            }
        }
        self.arena.step(&self.level, inputs, rewind);
        if let Some(recorder) = &mut self.recorder
            && self.record_ready
        {
            if let Err(e) = recorder.tick(&self.arena.frame, &self.arena.events) {
                warn!("recording paused: {e}");
                self.record_ready = false
            }
            if self.arena.frame.status.phase == Phase::Final {
                self.record_ready = false;
                let _ = recorder.flush();
            }
        }
        if old != self.arena.frame.status.phase {
            info!(tick=self.arena.frame.tick,phase=?self.arena.frame.status.phase,score=?self.arena.frame.status.score,"stage")
        }
        for (i, entry) in self.peers.iter_mut().enumerate() {
            let Some(p) = entry else { continue };
            let player = &self.arena.frame.players[i];
            if self.arena.frame.status.round != old_round || (!alive[i] && player.alive()) {
                p.spawn(player.look, self.arena.frame.tick);
            }
            let eye = self.arena.frame.camera(self.config.rules.mode, i);
            for &event in &self.arena.events {
                match event {
                    Event::Kill { .. } | Event::Plant { .. } | Event::Defuse { .. } => {
                        p.notify(Notice::Event(event))
                    }
                    Event::Hit { source, victim, .. } => {
                        if source as usize == i || victim as usize == i {
                            p.notify(Notice::Event(event))
                        }
                    }
                    _ => {
                        if p.events.len() < 16
                            && let Some(sound) = self.arena.frame.spatial_event(
                                &self.level,
                                self.config.rules.mode,
                                eye,
                                event,
                            )
                        {
                            p.events.push(sound);
                        }
                    }
                }
            }
        }
    }
    fn snapshot(&mut self, socket: &UdpSocket, i: usize, waiting_for: u8) -> Result<()> {
        let Some(p) = &mut self.peers[i] else {
            return Ok(());
        };
        if !p.confirmed || p.seen.elapsed() > Duration::from_secs(4) {
            return Ok(());
        }
        let tick = self.arena.frame.tick;
        let snap = Snapshot::view(&self.arena.frame, &self.level, self.config.rules.mode, i);
        let update = p.sent.snapshot(
            tick,
            p.ack,
            &snap,
            &mut self.outbound,
            std::mem::take(&mut self.delta_buffer),
        )?;
        self.metrics.snapshots += 1;
        self.metrics.full_bytes += u64::from(update.length);
        self.metrics.delta_bytes += update.data.len() as u64;
        p.sequence = p.sequence.wrapping_add(1);
        if p.times.len() >= 64 {
            p.times.pop_front();
        }
        p.times.push_back((p.sequence, Instant::now()));
        let reply = Answer::Snapshot {
            token: p.token,
            packet: p.sequence,
            clock: p.clock,
            tick,
            cmd_ack: p.commands.consumed,
            ack: p.notices.ack(),
            tick_us: self.capture.peak_us(),
            waiting_for,
            marks: self.arena.squad_marks(i),
            reliable: p.notices.batch(NOTICES, 840),
            update,
            sounds: std::mem::take(&mut p.events),
        };
        let addr = p.addr;
        let result = self.send(socket, addr, &reply);
        // send serializes synchronously. Reclaim the vector even when this
        // datagram failed. Events stay private to the peer that heard them.
        if let Answer::Snapshot {
            update, mut sounds, ..
        } = reply
        {
            self.delta_buffer = update.data;
            sounds.clear();
            if let Some(peer) = &mut self.peers[i] {
                peer.events = sounds;
            }
        }
        result
    }
    pub fn tick(&mut self, socket: &UdpSocket) -> Result<()> {
        self.tick_from(socket, None)
    }
    fn tick_from(
        &mut self,
        socket: &UdpSocket,
        mut worker: Option<&mut receive::Reader>,
    ) -> Result<()> {
        let cpu_start = thread_cpu_time();
        let start = Instant::now();
        let mut packet = [0u8; MTU + 1];
        // Leave time for gameplay and replication on every tick. Ingress
        // rates have a separate per-address and per-session token budget.
        let allowance = Duration::from_micros(400_000 / u64::from(self.config.rules.hz));
        let mut parts = ReceiveSample::default();
        for attempt in 0..128 {
            let read_start = Instant::now();
            if attempt > 0 && read_start.duration_since(start) >= allowance {
                self.metrics.receive_yields += 1;
                break;
            }
            let datagram = match worker.as_deref_mut() {
                Some(reader) => reader.try_read(&mut packet),
                None => socket.recv_from(&mut packet),
            };
            let read_end = Instant::now();
            let cost = read_end.duration_since(read_start);
            parts.read += cost;
            parts.longest_read = parts.longest_read.max(cost);
            match datagram {
                Ok((n, addr)) => {
                    parts.packets += 1;
                    self.metrics.received += 1;
                    if let Err(e) = self.handle(socket, addr, &packet[..n]) {
                        self.reject(addr, &e.to_string())
                    }
                    let cost = read_end.elapsed();
                    parts.dispatch += cost;
                    parts.longest_handler = parts.longest_handler.max(cost);
                }
                Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => break,
                Err(e)
                    if matches!(
                        e.kind(),
                        std::io::ErrorKind::ConnectionReset | std::io::ErrorKind::ConnectionRefused
                    ) =>
                {
                    continue;
                }
                // Winsock discards oversized datagrams and returns WSAEMSGSIZE.
                #[cfg(windows)]
                Err(e) if e.raw_os_error() == Some(10040) => self.metrics.rejected += 1,
                Err(e) => return Err(e.into()),
            }
        }
        let received = Instant::now();
        let before = self.arena.frame.status;
        let waiting = self.waiting_for() > 0;
        self.apply(waiting);
        let simulated = Instant::now();
        let n = self.arena.frame.tick;
        let hz = self.config.rules.hz;
        let waiting_for = self.waiting_for();
        for i in 0..self.peers.len() {
            if snapshot_due(i, n, hz) {
                self.snapshot(socket, i, waiting_for)?
            }
        }
        if n.is_multiple_of(4096) {
            self.rates.clear()
        }
        let finished = Instant::now();
        let sample = TickSample {
            parts,
            receive: received.duration_since(start),
            simulate: simulated.duration_since(received),
            replicate: finished.duration_since(simulated),
            cpu: cpu_start.and_then(|start| thread_cpu_time()?.checked_sub(start)),
        };
        let us = self
            .metrics
            .record(sample, self.config.rules.hz, &mut self.samples);
        self.capture.tick(
            &mut self.metrics,
            us,
            before,
            self.arena.frame.status,
            waiting,
        );
        Ok(())
    }
    pub async fn serve(mut self, socket: UdpSocket) -> Result<Metrics> {
        let hz = self.config.rules.hz;
        socket.set_nonblocking(true)?;
        let mut reader = if self.config.receive_worker {
            Some(receive::Reader::start(&socket).await?)
        } else {
            None
        };
        info!(listen=%socket.local_addr()?,hz,mode=?self.config.rules.mode,content=self.content,receive_worker=reader.is_some(),"Breakwater server ready");
        let origin = Instant::now();
        let period = Duration::from_secs_f64(1. / hz as f64);
        let mut clock = tokio::time::interval(period);
        clock.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Burst);
        let stop = tokio::signal::ctrl_c();
        tokio::pin!(stop);
        let mut final_since = None;
        loop {
            let scheduled = tokio::select! {_=&mut stop=>break,deadline=clock.tick()=>deadline};
            let lag = scheduled.elapsed();
            self.metrics.peak_lag_us = self.metrics.peak_lag_us.max(lag.as_micros() as u64);
            self.metrics.late_starts += u32::from(lag >= period);
            let dropped = skipped_slots(period, lag);
            if dropped > 0 {
                self.metrics.discarded_ticks += u64::from(dropped);
                clock.reset_at(scheduled + period * (dropped + 1));
            }
            self.tick_from(&socket, reader.as_mut())?;
            // Continue serving snapshots for delayed clients even if the
            // last active player disconnects just as the match concludes.
            if self.config.once
                && self.arena.frame.status.phase == Phase::Final
                && final_since.get_or_insert_with(Instant::now).elapsed() >= Duration::from_secs(2)
            {
                break;
            }
            if self
                .config
                .stop_after
                .is_some_and(|n| self.metrics.ticks >= n)
            {
                break;
            }
        }
        if let Some(r) = &mut self.recorder {
            r.flush()?
        }
        self.capture.finish(&mut self.metrics);
        self.metrics.actual_hz =
            self.metrics.ticks.saturating_sub(1) as f64 / origin.elapsed().as_secs_f64();
        if let Some(reader) = &mut reader {
            let report = reader.finish()?;
            self.metrics.rejected += report.oversized;
            self.metrics.reader = Some(report);
        }
        self.samples.sort_unstable();
        if !self.samples.is_empty() {
            let quantile = |p: usize| self.samples[((self.samples.len() - 1) * p) / 100];
            self.metrics.p50_us = quantile(50);
            self.metrics.p95_us = quantile(95);
            self.metrics.p99_us = quantile(99);
        }
        info!(?self.metrics,"server stopped");
        Ok(self.metrics)
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    use tide_net::pack;
    #[test]
    fn peak_keeps_related_measurements_and_window_drops_oldest() {
        let mut m = Metrics::default();
        let mut window = Vec::new();
        let mut observe = |us, cpu: Option<u64>| {
            let sample = TickSample {
                parts: ReceiveSample {
                    packets: 2,
                    read: Duration::from_micros(9),
                    dispatch: Duration::from_micros(27),
                    longest_read: Duration::from_micros(7),
                    longest_handler: Duration::from_micros(16),
                },
                receive: Duration::from_micros(41),
                simulate: Duration::from_micros(72),
                replicate: Duration::from_micros(us),
                cpu: cpu.map(Duration::from_micros),
            };
            m.record(sample, 128, &mut window)
        };
        assert_eq!(observe(10_000, None), 10_113);
        assert_eq!(observe(12_000, Some(802)), 12_113);
        for _ in 2..=TICK_WINDOW {
            observe(309, Some(121));
        }
        assert_eq!(m.ticks, TICK_WINDOW as u32 + 1);
        assert_eq!(m.cpu_samples, m.ticks - 1);
        assert_eq!(m.thread_cpu_us, 802 + 121 * (u64::from(m.ticks) - 2));
        assert_eq!(m.over_budget, 2);
        assert_eq!(m.peak_tick, 2);
        assert_eq!(m.peak_packets, 2);
        assert_eq!(m.peak_socket_read_us, 9);
        assert_eq!(m.peak_packet_handling_us, 27);
        assert_eq!(m.longest_read_us, 7);
        assert_eq!(m.longest_handler_us, 16);
        assert!(m.peak_cpu_known);
        assert_eq!(m.peak_tick_cpu_us, 802);
        assert_eq!(
            m.peak_receive_us + m.peak_simulation_us + m.peak_replication_us,
            u64::from(m.max_tick_us)
        );
        assert_eq!(window.len(), TICK_WINDOW);
        assert_eq!(&window[..2], &[422, 12_113]);
    }

    #[tokio::test]
    async fn both_receive_paths_validate_and_reply_on_the_bound_server_port() -> Result<()> {
        for receive_worker in [false, true] {
            let config = Config {
                receive_worker,
                bots: false,
                stop_after: Some(32),
                ..Default::default()
            };
            let host = Host::new(config, Path::new("../../assets"))?;
            let socket = UdpSocket::bind("127.0.0.1:0")?;
            let address = socket.local_addr()?;
            let client = UdpSocket::bind("127.0.0.1:0")?;
            client.set_read_timeout(Some(Duration::from_secs(2)))?;
            let mut data = [0; MTU];
            for (sequence, size) in [(1, DISCOVERY_BYTES - 1), (2, DISCOVERY_BYTES)] {
                let msg = Request::Probe {
                    nonce: u64::from(sequence),
                    padding: vec![0; size],
                };
                client.send_to(tide_net::datagram(&msg, sequence, &mut data)?, address)?;
            }
            let metrics = host.serve(socket).await?;
            assert_eq!(
                (metrics.received, metrics.sent, metrics.rejected),
                (2, 1, 1)
            );
            assert_eq!(metrics.reader.is_some(), receive_worker);
            if let Some(r) = metrics.reader {
                assert_eq!(r.packets, 2);
                assert_eq!(r.pending_at_stop + r.overflow + r.oversized, 0);
                assert!(r.queue_wait_us >= r.max_queue_wait_us);
            }
            let (n, from) = client.recv_from(&mut data)?;
            assert_eq!(from, address);
            let bytes = Assembler::default().push(&data[..n], true)?.unwrap();
            assert!(matches!(
                unpack::<Answer>(&bytes)?,
                Answer::Info { nonce: 2, .. }
            ));
        }
        Ok(())
    }
    #[test]
    fn snapshot_lanes_are_balanced_and_keep_every_clients_cadence() {
        for hz in [64u16, 128] {
            let period = u32::from(hz) / 32;
            // The wrap is intentional. Both supported periods divide 2^32.
            let start = u32::MAX - 15;
            let ticks = 0..u32::from(hz);
            for slot in 0..10 {
                let due: Vec<_> = ticks
                    .clone()
                    .filter(|&t| snapshot_due(slot, start.wrapping_add(t), hz))
                    .collect();
                assert_eq!(due.len(), 32);
                assert!(due.windows(2).all(|t| t[1] - t[0] == period));
                if slot < 5 {
                    for t in due {
                        assert!(snapshot_due(
                            slot + 5,
                            start.wrapping_add(t + period / 2),
                            hz
                        ));
                    }
                }
            }
            let order = [0, 5, 1, 6, 2, 7, 3, 8, 4, 9];
            for players in 1..=10 {
                for tick in ticks.clone() {
                    let count = order[..players]
                        .iter()
                        .filter(|&&i| snapshot_due(i, tick, hz))
                        .count();
                    let low = players / period as usize;
                    let high = players.div_ceil(period as usize);
                    assert!(
                        (low..=high).contains(&count),
                        "{hz} Hz, {players} players, tick={tick}, count={count}"
                    );
                }
            }
        }
    }
    #[test]
    fn scheduler_keeps_short_stalls_and_limits_long_ones() {
        for hz in [64, 128] {
            let dt = Duration::from_secs_f64(1. / hz as f64);
            for missed in [0, 1, 2, 3, 8, 1400, 60 * 128] {
                let late = dt * missed + dt / 2;
                let dropped = skipped_slots(dt, late);
                assert_eq!(missed - dropped, missed.min(2));
                let next = dt * (dropped + 1);
                assert!(next + dt * 2 > late);
            }
        }
    }
    #[test]
    fn team_round_waits_for_both_sides_and_confirmed_sessions() -> Result<()> {
        let mut host = Host::new(
            Config {
                bots: false,
                ..Default::default()
            },
            Path::new("../../assets"),
        )?;
        let peer = || Peer::new("127.0.0.1:4000".parse().unwrap(), 1, Default::default(), 64);
        assert_eq!(host.waiting_for(), 2);
        host.peers[0] = Some(peer());
        host.peers[1] = Some(peer());
        host.peers[5] = Some(peer());
        for id in [0, 1] {
            host.peers[id].as_mut().unwrap().confirmed = true;
        }
        assert_eq!(host.waiting_for(), 1);
        let time = host.arena.frame.status.remaining;
        host.apply(host.waiting_for() > 0);
        assert_eq!(host.arena.frame.status.remaining, time);
        host.peers[5].as_mut().unwrap().confirmed = true;
        assert_eq!(host.waiting_for(), 0);
        host.peers[5].as_mut().unwrap().seen -= Duration::from_secs(5);
        assert_eq!(host.waiting_for(), 1);
        host.config.wait_for_players = 6;
        assert_eq!(host.waiting_for(), 4);
        host.config.wait_for_players = 1;
        host.config.rules.mode = Mode::TeamDeathmatch;
        assert_eq!(host.waiting_for(), 1);
        host.config.rules.mode = Mode::Deathmatch;
        assert_eq!(host.waiting_for(), 0);
        host.config.rules.mode = Mode::Relay;
        host.config.bots = true;
        assert_eq!(host.waiting_for(), 0);
        host.config.bots = false;
        host.arena.frame.status.phase = Phase::Live;
        assert_eq!(host.waiting_for(), 0);
        Ok(())
    }
    #[test]
    fn held_use_survives_short_gaps_without_inventing_new_actions() {
        for hz in [64, 128] {
            let mut peer = Peer::new(
                "127.0.0.1:49215".parse().unwrap(),
                9,
                Default::default(),
                hz,
            );
            let mut hold = Command {
                interact: true,
                ..Default::default()
            };
            hold.trigger.fire = true;
            hold.trigger.reload = true;
            hold.trigger.select = 2;
            peer.commands.push(1, hold);
            assert!(peer.command(false).interact);
            assert!(
                !peer.command(false).interact,
                "must not initiate on stale input"
            );
            peer.commands.push(2, hold);
            assert!(peer.command(false).interact);
            for _ in 0..3 * hz / 64 {
                let cmd = peer.command(true);
                assert!(cmd.interact);
                assert!(!cmd.trigger.fire && !cmd.trigger.reload && cmd.trigger.select == 0);
            }
            assert!(!peer.command(true).interact);
            peer.commands.push(3, hold);
            assert!(peer.command(false).interact);
            peer.commands.push(4, Command::default());
            assert!(!peer.command(true).interact, "explicit release");
            assert!(!peer.command(true).interact, "gap following release");
            peer.commands.push(5, hold);
            assert!(peer.command(false).interact);
            peer.spawn(Default::default(), 42);
            assert!(!peer.command(true).interact);
        }
    }
    #[test]
    fn plant_and_disarm_are_continuous_at_both_rates_with_gaps() -> Result<()> {
        let level = Level::load(Path::new("../../assets"))?;
        for hz in [64, 128] {
            let rules = Rules {
                hz,
                plant: 0.25,
                disarm: 0.25,
                ..Default::default()
            };
            let mut arena = Arena::new(&level, rules);
            let start = level.world.map.sites[1].center.with_z(-2.);
            arena.frame.status.phase = Phase::Live;
            for (slot, offset) in [(0, 0.), (5, 1.)] {
                let mut peer = Peer::new("127.0.0.1:49215".parse()?, 9, Default::default(), hz);
                arena.frame.players[slot].body.feet = start.with_x(21. + offset);
                for t in 1..=u32::from(hz) / 4 {
                    if t % 4 == 1 {
                        peer.commands.push(
                            t,
                            Command {
                                interact: true,
                                ..Default::default()
                            },
                        );
                    }
                    let mut inputs = [Command::default(); 10];
                    inputs[slot] = peer.command(arena.frame.status.actor == Some(slot as u8));
                    arena.step(&level, inputs, [0; 10]);
                    if t < u32::from(hz) / 4 {
                        assert_eq!(arena.frame.status.actor, Some(slot as u8));
                    }
                }
                if slot == 0 {
                    assert_eq!(arena.frame.status.phase, Phase::Armed);
                }
            }
            assert_eq!(arena.frame.status.reason, Some(bw_modes::Reason::Disarmed));
        }
        Ok(())
    }
    #[test]
    fn delayed_burst_is_bounded_to_one_step() {
        let mut peer = Peer::new(
            "127.0.0.1:42712".parse().unwrap(),
            43,
            Default::default(),
            64,
        );
        for seq in 1..=36 {
            let mut c = Command {
                seq,
                ..Default::default()
            };
            c.trigger.reload = seq == 4;
            peer.commands.push(seq, c);
        }
        let c = peer.command(false);
        assert_eq!(c.seq, 34);
        assert!(c.trigger.reload);
        assert_eq!(peer.commands.backlog(), 2);
        peer.spawn(Default::default(), 42);
        assert_eq!(peer.commands.consumed, 36);
        assert!(!peer.command(false).trigger.reload);
    }
    #[test]
    fn source_advance_only_accepts_bound_input_from_recent_shared_endpoints() -> Result<()> {
        let mut host = Host::new(Config::default(), Path::new("../../assets"))?;
        let socket = UdpSocket::bind("127.0.0.1:0")?;
        let addr: SocketAddr = "127.0.0.1:4200".parse()?;
        let other: SocketAddr = "127.0.0.1:4201".parse()?;
        let mut a = Peer::new(addr, 3, Default::default(), 128);
        a.confirmed = true;
        let token = a.token;
        host.peers[0] = Some(a);
        host.peers[1] = Some(Peer::new(other, 5, Default::default(), 128));
        host.rates.entry(addr.ip()).or_default().packets = Bucket::new(0., 0.);
        assert_eq!(host.shared_input_token(addr, Instant::now()), None);
        host.peers[1].as_mut().unwrap().confirmed = true;
        let send = |host: &mut Host, endpoint, msg| -> Result<()> {
            let mut payload = vec![];
            fragment(&pack(&msg)?, 1, |p| payload.extend_from_slice(p))?;
            host.handle(&socket, endpoint, &payload)
        };
        let input = |token| Request::Input {
            token,
            clock: 132,
            baseline: 0,
            echo: 0,
            ack: 0,
            reliable: vec![],
            cmds: CommandBatch::default(),
        };
        send(&mut host, "127.0.0.1:4202".parse()?, input(token))?;
        send(&mut host, addr, input(token ^ 1))?;
        send(
            &mut host,
            addr,
            Request::Join {
                version: VERSION,
                content: 0,
                name: "Guest".into(),
                nonce: 9,
                resume: 0,
                proof: 0,
            },
        )?;
        send(&mut host, addr, Request::Bye { token })?;
        assert_eq!(host.metrics.source_rejections, 4);
        assert_eq!(host.metrics.shared_ip_inputs, 0);
        assert_eq!(host.peers[0].as_ref().unwrap().clock, 0);
        send(&mut host, addr, input(token))?;
        assert_eq!(host.metrics.shared_ip_inputs, 1);
        assert_eq!(host.peers[0].as_ref().unwrap().clock, 132);
        host.peers[1].as_mut().unwrap().seen -= Duration::from_secs(5);
        send(&mut host, addr, input(token))?;
        assert_eq!(host.metrics.shared_ip_inputs, 1);
        assert_eq!(host.metrics.source_rejections, 5);
        Ok(())
    }
    #[test]
    fn shared_source_consumes_a_bounded_advance_at_both_rates() -> Result<()> {
        for hz in [64, 128] {
            let mut config = Config::default();
            config.rules.hz = hz;
            let mut host = Host::new(config, Path::new("../../assets"))?;
            for (i, p) in host.peers.iter_mut().enumerate() {
                let addr = SocketAddr::from(([127, 0, 0, 1], 4200 + i as u16));
                let mut peer = Peer::new(addr, i as u64 + 1, Default::default(), hz);
                peer.confirmed = true;
                *p = Some(peer);
            }
            let addr = host.peers[0].as_ref().unwrap().addr;
            let source = host.rates.entry(addr.ip()).or_default();
            let now = Instant::now();
            for _ in 0..192 {
                assert!(source.packets.allow(now));
            }
            assert!(!source.packets.allow(now));
            for i in 0..9 * hz / 8 {
                let p = host.peers[i as usize % 10].as_ref().unwrap();
                let (endpoint, token) = (p.addr, p.token);
                assert_eq!(host.shared_input_token(endpoint, now), Some(token));
            }
            assert_eq!(host.shared_input_token(addr, now), None);
        }
        Ok(())
    }
    #[test]
    fn shared_output_keeps_events_and_delta_bases_private_to_each_peer() -> Result<()> {
        let mut host = Host::new(Config::default(), Path::new("../../assets"))?;
        let socket = UdpSocket::bind("127.0.0.1:0")?;
        let clients = [
            UdpSocket::bind("127.0.0.1:0")?,
            UdpSocket::bind("127.0.0.1:0")?,
        ];
        for (id, client) in [0usize, 5].into_iter().zip(&clients) {
            client.set_read_timeout(Some(Duration::from_secs(2)))?;
            let mut peer = Peer::new(client.local_addr()?, id as u64 + 7, Default::default(), 64);
            peer.confirmed = true;
            host.peers[id] = Some(peer);
        }
        // Only the first listener heard the reload. It must not be repeated
        // on the next update or forwarded by the shared send workspace.
        let events = &mut host.peers[0].as_mut().unwrap().events;
        events.push(Event::Reload {
            source: 1,
            pos: Default::default(),
        });
        let allocation = events.as_ptr();
        let mut bases = [Vec::new(), Vec::new()];
        for tick in [32, 34] {
            host.arena.frame.tick = tick;
            for (slot, id) in [0usize, 5].into_iter().enumerate() {
                let expected = pack(&Snapshot::capture(
                    &host.arena.frame,
                    &host.level,
                    host.config.rules.mode,
                    id,
                ))?;
                host.snapshot(&socket, id, 0)?;
                let mut buf = [0; MTU];
                let mut parts = Assembler::default();
                let response: Answer = loop {
                    let n = clients[slot].recv(&mut buf)?;
                    if let Some(bytes) = parts.push(&buf[..n], true)? {
                        break unpack(&bytes)?;
                    }
                };
                let Answer::Snapshot {
                    token,
                    update,
                    sounds,
                    ..
                } = response
                else {
                    panic!("expected a snapshot");
                };
                let peer = host.peers[id].as_mut().unwrap();
                assert_eq!(token, peer.token);
                assert_eq!(update.base, peer.ack);
                assert_eq!(peer.sent.get(tick), Some(expected.as_slice()));
                assert_eq!(
                    update.decode((peer.ack != 0).then_some(bases[slot].as_slice()))?,
                    expected
                );
                if slot == 0 && tick == 32 {
                    assert!(matches!(
                        sounds.as_slice(),
                        [Event::Reload { source: 1, .. }]
                    ));
                } else {
                    assert!(sounds.is_empty());
                }
                assert!(peer.events.is_empty());
                if id == 0 {
                    assert_eq!(allocation, peer.events.as_ptr());
                }
                bases[slot] = expected;
                peer.ack = tick;
            }
        }
        Ok(())
    }
    #[test]
    fn radio_delivers_only_once_to_confirmed_allies() -> Result<()> {
        let mut host = Host::new(Config::default(), Path::new("../../assets"))?;
        let bind = || UdpSocket::bind("127.0.0.1:0");
        let socket = bind()?;
        socket.set_nonblocking(true)?;
        let clients = [bind()?, bind()?, bind()?, bind()?];
        for (id, client) in [0, 1, 2, 5].into_iter().zip(&clients) {
            client.set_nonblocking(true)?;
            let mut p = Peer::new(client.local_addr()?, id as u64 + 11, Default::default(), 64);
            p.confirmed = id != 2;
            host.peers[id] = Some(p);
        }
        let token = host.peers[0].as_ref().unwrap().token;
        let addr = clients[0].local_addr()?;
        let block = tide_voice::Block::encode(&[12500; tide_voice::SAMPLES]);
        let send = |host: &mut Host, seq, token, expected_slot| -> Result<()> {
            let data = pack(&Request::Voice {
                token,
                seq,
                expected_slot,
                block,
            })?;
            let mut d = vec![];
            fragment(&data, seq, |part| d.extend_from_slice(part))?;
            host.handle(&socket, addr, &d)
        };
        send(&mut host, 1, 0, 0)?;
        send(&mut host, 1, token, 5)?;
        assert_eq!(host.metrics.voice_frames, 0);
        send(&mut host, 1, token, 0)?;
        send(&mut host, 1, token, 0)?;
        host.config.rules.mode = Mode::Deathmatch;
        send(&mut host, 2, token, 0)?;
        assert_eq!(host.metrics.voice_deliveries, 1);
        let mut buf = [0; MTU];
        let n = clients[1].recv(&mut buf)?;
        let bytes = Assembler::default().push(&buf[..n], true)?.unwrap();
        let Answer::Voice { token: dst, packet } = unpack(&bytes)? else {
            panic!("wrong type")
        };
        assert_eq!(packet.sender, 0);
        assert_eq!(packet.block, block);
        assert_eq!(dst, host.peers[1].as_ref().unwrap().token);
        for c in &clients {
            assert_eq!(
                c.recv(&mut buf).unwrap_err().kind(),
                std::io::ErrorKind::WouldBlock
            );
        }
        Ok(())
    }
    #[test]
    fn slot_requires_challenge_and_survives_team_switch() -> Result<()> {
        let mut host = Host::new(
            Config {
                bots: false,
                ..Default::default()
            },
            Path::new("../../assets"),
        )?;
        let socket = UdpSocket::bind("127.0.0.1:0")?;
        socket.set_nonblocking(true)?;
        let client = UdpSocket::bind("127.0.0.1:0")?;
        let addr = client.local_addr()?;
        let content = host.content;
        let join = |host: &mut Host, proof| -> Result<()> {
            let bytes = pack(&Request::Join {
                version: VERSION,
                content,
                name: "Pilot".into(),
                nonce: 2026,
                resume: 0,
                proof,
            })?;
            let mut pkt = vec![];
            fragment(&bytes, 1, |d| pkt.extend_from_slice(d))?;
            host.handle(&socket, addr, &pkt)
        };
        join(&mut host, 0)?;
        assert!(host.peers.iter().all(Option::is_none));
        let proof = host.gate.verify(addr, 2026, 0, Instant::now()).unwrap_err();
        join(&mut host, proof)?;
        let token = host.peers[0].as_ref().unwrap().token;
        join(&mut host, proof)?;
        assert_eq!(host.metrics.joins, 1);
        host.action(0, Action::SwitchTeam)?;
        assert_eq!(host.slot(addr, token), Some(5));
        host.action(5, Action::SwitchTeam)?;
        assert_eq!(host.slot(addr, token), Some(5));
        assert_eq!(host.arena.frame.players[5].name, "Pilot");
        assert!(!host.arena.enabled[0]);
        Ok(())
    }
}
