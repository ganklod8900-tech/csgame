use anyhow::{Result, ensure};
use bw_modes::Rules;
use bw_shared::{
    Command, Event, Level,
    arena::{Frame, predict},
    wire::*,
};
use glam::Vec3;
use std::{
    collections::VecDeque,
    io::ErrorKind,
    net::{SocketAddr, UdpSocket},
    time::{Duration, Instant},
};
use tide_net::{Assembler, Channel, History, MTU, NetworkStats, fragment, pack, unpack};

#[derive(Clone, Copy, Default, Debug)]
pub struct Conditions {
    pub loss_every: u32,
    pub delay_ms: u32,
}
struct Datagram {
    deadline: Instant,
    data: Vec<u8>,
}
pub struct Connection {
    socket: UdpSocket,
    name: String,
    content: u32,
    nonce: u64,
    token: u128,
    proof: u64,
    started: Instant,
    joined: Option<Instant>,
    last: Instant,
    sent: Option<Instant>,
    clock: u32,
    seq: u32,
    ack: u32,
    packet: u32,
    baseline: u32,
    assembler: Assembler,
    reliable: Channel<Action>,
    history: History,
    pending: VecDeque<Command>,
    timeline: VecDeque<(Frame, [bool; 10])>,
    names: [String; 10],
    events: Vec<Notice>,
    radio: Vec<tide_voice::Packet>,
    talk_seq: u32,
    latched: VecDeque<Datagram>,
    counter: u32,
    offset: Vec3,
    pub id: Option<usize>,
    pub waiting_for: u8,
    pub rules: Rules,
    pub frame: Option<Frame>,
    pub visible: [bool; 10],
    pub stats: NetworkStats,
    pub conditions: Conditions,
    pub corrections: u32,
    pub last_seq: u32,
    pub reconnects: u32,
    pub newest_tick: u32,
    pub snap_count: u32,
}
impl Connection {
    pub fn connect(addr: SocketAddr, name: &str, level: &Level) -> Result<Self> {
        let socket = UdpSocket::bind(if addr.is_ipv6() {
            "[::]:0"
        } else {
            "0.0.0.0:0"
        })?;
        socket.connect(addr)?;
        socket.set_nonblocking(true)?;
        let now = Instant::now();
        Ok(Self {
            socket,
            name: clean(name, 18),
            content: content_id(level),
            radio: Vec::with_capacity(16),
            talk_seq: 0,
            nonce: rand::random::<u64>().max(1),
            proof: 0,
            token: 0,
            started: now,
            joined: None,
            last: now,
            sent: None,
            clock: 0,
            seq: 0,
            ack: 0,
            packet: 0,
            baseline: 0,
            assembler: Default::default(),
            reliable: Default::default(),
            history: Default::default(),
            pending: Default::default(),
            timeline: Default::default(),
            names: Default::default(),
            events: vec![],
            latched: Default::default(),
            counter: 0,
            offset: Vec3::ZERO,
            id: None,
            waiting_for: 0,
            rules: Rules::default(),
            frame: None,
            visible: [false; 10],
            stats: Default::default(),
            conditions: Default::default(),
            corrections: 0,
            last_seq: 0,
            reconnects: 0,
            newest_tick: 0,
            snap_count: 0,
        })
    }
    fn transmit(&mut self, msg: Request) -> Result<()> {
        self.packet = self.packet.wrapping_add(1);
        let bytes = pack(&msg)?;
        ensure!(bytes.len() + 16 <= MTU, "Client command budget exceeded");
        let mut err = None;
        fragment(&bytes, self.packet, |packet| {
            match self.socket.send(packet) {
                Ok(n) => self.stats.out_bytes += n as u64,
                Err(e)
                    if matches!(
                        e.kind(),
                        ErrorKind::WouldBlock
                            | ErrorKind::ConnectionRefused
                            | ErrorKind::ConnectionReset
                    ) => {}
                Err(e) => err = Some(e),
            }
        })?;
        if let Some(e) = err {
            return Err(e.into());
        }
        Ok(())
    }
    pub fn voice(&mut self, block: tide_voice::Block) -> Result<bool> {
        let Some(id) = self.id else { return Ok(false) };
        if self.frame.is_none() || self.rules.mode == bw_modes::Mode::Deathmatch || !block.valid() {
            return Ok(false);
        }
        self.talk_seq = self.talk_seq.wrapping_add(1);
        self.transmit(Request::Voice {
            token: self.token,
            expected_slot: id as u8,
            seq: self.talk_seq,
            block,
        })?;
        Ok(true)
    }
    pub fn take_radio(&mut self) -> impl Iterator<Item = tide_voice::Packet> + '_ {
        self.radio.drain(..)
    }
    pub fn request(&mut self, action: Action) -> bool {
        action.valid() && self.reliable.queue(action)
    }
    pub fn notices(&mut self) -> impl Iterator<Item = Notice> + '_ {
        self.events.drain(..)
    }
    pub fn unacked(&self) -> usize {
        self.reliable.backlog()
    }
    pub fn reconnect(&mut self) {
        self.radio.clear();
        self.id = None;
        self.nonce = rand::random::<u64>().max(1);
        self.proof = 0;
        self.sent = None;
        self.joined = None;
        self.started = Instant::now();
        self.reconnects += 1;
    }
    fn receive(&mut self, l: &Level, now: Instant) -> Result<()> {
        let mut data = [0u8; MTU + 1];
        for _ in 0..128 {
            let n = match self.socket.recv(&mut data) {
                Ok(n) => n,
                Err(e)
                    if matches!(
                        e.kind(),
                        ErrorKind::WouldBlock
                            | ErrorKind::ConnectionRefused
                            | ErrorKind::ConnectionReset
                    ) =>
                {
                    break;
                }
                Err(e) => return Err(e.into()),
            };
            self.stats.in_bytes += n as u64;
            self.counter = self.counter.wrapping_add(1);
            if self.conditions.loss_every > 0
                && self.counter.is_multiple_of(self.conditions.loss_every)
            {
                continue;
            }
            if self.latched.len() < 256 {
                self.latched.push_back(Datagram {
                    deadline: now + Duration::from_millis(self.conditions.delay_ms as u64),
                    data: data[..n].into(),
                });
            }
        }
        while self.latched.front().is_some_and(|p| p.deadline <= now) {
            let p = self.latched.pop_front().unwrap();
            let Ok(Some(bytes)) = self.assembler.push(&p.data, true) else {
                continue;
            };
            let Ok(msg) = unpack::<Answer>(&bytes) else {
                continue;
            };
            match msg {
                Answer::Voice { token, packet }
                    if token == self.token
                        && self.id.is_some_and(|id| {
                            let speaker = packet.sender as usize;
                            speaker != id && speaker / 5 == id / 5
                        })
                        && self.rules.mode != bw_modes::Mode::Deathmatch
                        && packet.block.valid()
                        && self.radio.len() < 32 =>
                {
                    self.radio.push(packet)
                }
                Answer::Challenge { nonce, proof }
                    if nonce == self.nonce && self.id.is_none() && proof != 0 =>
                {
                    if self.proof != proof {
                        self.proof = proof;
                        self.sent = None;
                    }
                }
                Answer::Reject { nonce, reason } if nonce == self.nonce && self.id.is_none() => {
                    anyhow::bail!("Server refused: {reason}")
                }
                Answer::Welcome {
                    nonce,
                    token,
                    id,
                    rules,
                    names,
                    tick,
                } if nonce == self.nonce
                    && self.proof != 0
                    && id < 10
                    && token != 0
                    && (self.id.is_none() || tick >= self.newest_tick)
                    && names.iter().all(|s| is_clean(s, 18)) =>
                {
                    if self.id.is_some() && self.token == token {
                        continue;
                    }
                    self.rules = rules.validate()?;
                    self.radio.clear();
                    self.id = Some(id as usize);
                    self.token = token;
                    self.names = names;
                    self.last = now;
                    self.joined = Some(now);
                    self.newest_tick = tick.saturating_sub(1);
                    self.seq = 0;
                    self.ack = 0;
                    self.baseline = 0;
                    self.last_seq = 0;
                    self.reliable = Channel::default();
                    self.pending.clear();
                    self.timeline.clear();
                    self.history = History::default();
                    self.frame = None;
                    self.stats = Default::default();
                    self.offset = Vec3::ZERO;
                    tracing::info!(id, tick, hz = rules.hz, "joined match");
                }
                Answer::Snapshot {
                    token,
                    packet,
                    clock,
                    tick,
                    cmd_ack,
                    ack,
                    tick_us,
                    waiting_for,
                    reliable,
                    update,
                    sounds,
                } if token == self.token && self.id.is_some() && tick > self.newest_tick => {
                    if waiting_for > 10
                        || cmd_ack > self.seq
                        || cmd_ack < self.ack
                        || sounds.len() > 16
                        || !sounds.iter().all(Event::valid)
                        || reliable.len() > NOTICES
                        || reliable.iter().any(|v| !v.payload.valid())
                    {
                        continue;
                    }
                    let Ok(bytes) = update.decode(self.history.get(update.base)) else {
                        self.baseline = 0;
                        continue;
                    };
                    let Ok(snap) = unpack::<Snapshot>(&bytes) else {
                        self.baseline = 0;
                        continue;
                    };
                    let id = snap.me.id as usize;
                    if !snap.validate(snap.me.id, &l.catalog) || snap.tick != tick {
                        continue;
                    }
                    if self.id != Some(id)
                        || self.frame.is_none()
                        || self.frame.as_ref().is_some_and(|f| {
                            f.status.round != snap.status.round
                                || f.players[id].alive() != snap.me.alive()
                        })
                    {
                        if self.id != Some(id) {
                            self.radio.clear();
                        }
                        self.pending.clear();
                        self.id = Some(id);
                        self.timeline.clear();
                        self.frame = None;
                        self.offset = Vec3::ZERO;
                    }
                    self.last = now;
                    self.waiting_for = waiting_for;
                    self.stats.packet(packet);
                    self.stats.tick_ms = tick_us as f32 * 0.001;
                    let rtt = self.clock.wrapping_sub(clock);
                    if clock != 0 && rtt <= 5000 {
                        self.stats.pong(Duration::from_millis(rtt as u64))
                    }
                    self.last_seq = packet;
                    self.reliable.confirm(ack);
                    for note in reliable {
                        if !self.reliable.accept(note.id) {
                            continue;
                        }
                        if let Notice::Roster(names) = &note.payload {
                            self.names.clone_from(names.as_ref())
                        }
                        self.events.push(note.payload)
                    }
                    self.history.insert(tick, bytes);
                    self.baseline = tick;
                    self.newest_tick = tick;
                    self.ack = cmd_ack;
                    self.snap_count += 1;
                    self.events
                        .extend(sounds.into_iter().take(32).filter(|e|!matches!(e,Event::Shot{source,..}|Event::Reload{source,..} if *source as usize==id)).map(Notice::Event));
                    while self.pending.front().is_some_and(|c| c.seq <= cmd_ack) {
                        self.pending.pop_front();
                    }
                    let (mut frame, visible) = snap.materialize(l, &self.names);
                    self.timeline.push_back((frame.clone(), visible));
                    while self.timeline.len() > 12 {
                        self.timeline.pop_front();
                    }
                    // Restore the exact server body + gun timers, then replay input still in flight.
                    for (n, cmd) in self
                        .pending
                        .iter()
                        .take(if self.waiting_for == 0 { usize::MAX } else { 0 })
                        .enumerate()
                    {
                        predict(
                            &mut frame.players[id],
                            l,
                            self.rules,
                            &frame.status,
                            *cmd,
                            tick.wrapping_add(n as u32 + 1),
                        );
                    }
                    if let Some(old) = self.frame.as_ref() {
                        let diff = old.players[id].body.feet - frame.players[id].body.feet;
                        if diff.length() > 0.018 {
                            self.corrections += 1;
                        }
                        if diff.length() < 0.58 {
                            self.offset = (self.offset + diff).clamp_length_max(0.28)
                        } else {
                            self.offset = Vec3::ZERO
                        }
                    }
                    self.visible = visible;
                    self.frame = Some(frame);
                }
                _ => {}
            }
        }
        Ok(())
    }
    pub fn update(&mut self, level: &Level, mut cmd: Command) -> Result<()> {
        let now = Instant::now();
        self.clock = now.duration_since(self.started).as_millis() as u32;
        let previous = self
            .id
            .zip(self.frame.as_ref())
            .map(|(id, f)| super::Control::of(id, f));
        self.receive(level, now)?;
        if self.id.is_some() && now.duration_since(self.last) > Duration::from_secs(2) {
            self.reconnect()
        }
        let Some(id) = self.id else {
            ensure!(
                now.duration_since(self.started) < Duration::from_secs(12),
                "Server timed out"
            );
            if self
                .sent
                .is_none_or(|t| now.duration_since(t) > Duration::from_millis(350))
            {
                self.transmit(Request::Join {
                    version: VERSION,
                    content: self.content,
                    name: self.name.clone(),
                    nonce: self.nonce,
                    resume: self.token,
                    proof: self.proof,
                })?;
                self.sent = Some(now)
            }
            return Ok(());
        };
        if previous.is_none() || previous != self.frame.as_ref().map(|f| super::Control::of(id, f))
        {
            let look = self.frame.as_ref().map_or_else(
                || level.spawn((id / 5) as u8, id % 5).1,
                |f| f.players[id].look,
            );
            cmd = Command::idle(look);
        }
        self.seq = self.seq.wrapping_add(1);
        cmd.seq = self.seq;
        if !cmd.valid() {
            cmd = Command {
                seq: self.seq,
                ..Default::default()
            }
        }
        self.pending.push_back(cmd);
        while self.pending.len() > self.rules.hz as usize * 2 {
            self.pending.pop_front();
        }
        if self.waiting_for == 0
            && let Some(frame) = self.frame.as_mut()
        {
            let p = &mut frame.players[id];
            let old = p.kit.reload;
            if let Some(fire) = predict(p, level, self.rules, &frame.status, cmd, self.seq) {
                self.events.push(Notice::Event(Event::Shot {
                    source: p.id,
                    kind: fire.kind,
                    pos: p.body.eye(),
                    dir: fire.look.forward(),
                }))
            }
            if p.kit.reload > old {
                self.events.push(Notice::Event(Event::Reload {
                    source: p.id,
                    pos: p.body.eye(),
                }))
            }
        }
        self.offset *= (-25. * self.rules.dt()).exp();
        let cmds = self.pending.iter().rev().take(4).rev().copied().collect();
        let reliable = self.reliable.batch(ACTIONS, 640);
        self.transmit(Request::Input {
            token: self.token,
            clock: self.clock,
            baseline: self.baseline,
            echo: self.last_seq,
            ack: self.reliable.ack(),
            reliable,
            cmds,
        })
    }
    pub fn presentation(&self) -> Option<(Frame, [bool; 10])> {
        let id = self.id?;
        let mut current = self.frame.clone()?;
        let elapsed = self.last.elapsed().as_secs_f32().min(0.0625);
        let wanted = self.newest_tick as f32 - (0.0625 - elapsed) * self.rules.hz as f32;
        let a = self
            .timeline
            .iter()
            .rfind(|(f, _)| f.tick as f32 <= wanted)
            .or_else(|| self.timeline.front())?;
        let b = self
            .timeline
            .iter()
            .find(|(f, _)| f.tick as f32 >= wanted)
            .or_else(|| self.timeline.back())?;
        let t = ((wanted - a.0.tick as f32) / (b.0.tick - a.0.tick).max(1) as f32).clamp(0., 1.);
        for (i, p) in current.players.iter_mut().enumerate() {
            if i == id {
                p.body.feet += self.offset;
                continue;
            }
            let x = &a.0.players[i];
            let y = &b.0.players[i];
            if self.visible[i] && a.1[i] && b.1[i] && x.body.feet.distance(y.body.feet) < 3. {
                p.body.feet = x.body.feet.lerp(y.body.feet, t);
                let angle = y.look.yaw - x.look.yaw;
                p.look.yaw = x.look.yaw + angle.sin().atan2(angle.cos()) * t;
                p.look.pitch = x.look.pitch + (y.look.pitch - x.look.pitch) * t;
            }
        }
        Some((current, self.visible))
    }
}
impl Drop for Connection {
    fn drop(&mut self) {
        if self.token != 0 {
            let _ = self.transmit(Request::Bye { token: self.token });
        }
    }
}

pub fn probe(
    addresses: &[SocketAddr],
    timeout: Duration,
) -> Result<Vec<(SocketAddr, ServerInfo, u32)>> {
    let socket = UdpSocket::bind("0.0.0.0:0")?;
    socket.set_broadcast(true)?;
    socket.set_read_timeout(Some(Duration::from_millis(20)))?;
    let start = Instant::now();
    let nonce = rand::random::<u64>();
    let probe = pack(&Request::Probe {
        nonce,
        padding: vec![0; DISCOVERY_BYTES],
    })?;
    for &addr in addresses {
        fragment(&probe, 0, |p| {
            let _ = socket.send_to(p, addr);
        })?
    }
    let mut list = vec![];
    let mut b = [0; MTU];
    let mut assembler = Assembler::default();
    while start.elapsed() < timeout {
        let Ok((n, addr)) = socket.recv_from(&mut b) else {
            continue;
        };
        let Ok(Some(data)) = assembler.push(&b[..n], false) else {
            continue;
        };
        if let Ok(Answer::Info { nonce: reply, info }) = unpack(&data)
            && reply == nonce
            && matches!(info.hz, 64 | 128)
            && info.capacity == 10
            && info.humans <= info.capacity
            && clean(&info.map, 48) == info.map
            && clean(&info.name, 48) == info.name
            && list.len() < 256
            && !list.iter().any(|(a, _, _)| *a == addr)
        {
            list.push((addr, info, start.elapsed().as_millis() as u32));
        }
    }
    list.sort_by_key(|(_, _, latency)| *latency);
    Ok(list)
}
