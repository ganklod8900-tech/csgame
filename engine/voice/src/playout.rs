//! Fixed memory per speaker, two blocks of initial jitter tolerance and
//! independent mute controls. The audio callback never waits for the network.
use crate::{Block, Packet, Pcm, SAMPLES};
use std::sync::{
    Arc,
    atomic::{AtomicU16, AtomicU32, Ordering},
    mpsc::{Receiver, SyncSender, sync_channel},
};

const PLAYERS: usize = 10;
const DEPTH: usize = 8;
const WARMUP: usize = 2 * SAMPLES;
const HANG: usize = 12 * SAMPLES;

#[derive(Default)]
struct Shared {
    epoch: AtomicU32,
    muted: AtomicU16,
    active: AtomicU16,
    overflows: AtomicU32,
}
type Envelope = (u32, Packet);

#[derive(Clone)]
pub struct Output {
    shared: Arc<Shared>,
    tx: SyncSender<Envelope>,
}
impl Output {
    pub fn push(&self, packet: Packet) -> bool {
        let id = packet.sender as usize;
        if id >= PLAYERS || !packet.block.valid() || self.muted(id) {
            return false;
        }
        match self
            .tx
            .try_send((self.shared.epoch.load(Ordering::Acquire), packet))
        {
            Ok(()) => true,
            Err(std::sync::mpsc::TrySendError::Full(_)) => {
                self.shared.overflows.fetch_add(1, Ordering::Relaxed);
                false
            }
            Err(std::sync::mpsc::TrySendError::Disconnected(_)) => false,
        }
    }
    pub fn overflows(&self) -> u32 {
        self.shared.overflows.load(Ordering::Relaxed)
    }
    pub fn active(&self) -> u16 {
        self.shared.active.load(Ordering::Acquire) & !self.shared.muted.load(Ordering::Acquire)
    }
    pub fn muted(&self, id: usize) -> bool {
        id >= PLAYERS || self.shared.muted.load(Ordering::Acquire) & (1 << id) != 0
    }
    pub fn toggle_mute(&self, id: usize) {
        if id < PLAYERS {
            self.shared.muted.fetch_xor(1 << id, Ordering::AcqRel);
        }
    }
    pub fn reset(&self) {
        self.shared.muted.store(0, Ordering::Release);
        self.flush();
    }
    /// Keep the user's mute choices over a transport reconnect.
    pub fn flush(&self) {
        self.shared.active.store(0, Ordering::Release);
        self.shared.epoch.fetch_add(1, Ordering::AcqRel);
    }
}

struct Talker {
    stream: u32,
    sequence: u32,
    queue: [Option<(u32, Block)>; DEPTH],
    samples: Pcm,
    cursor: usize,
    warm: usize,
    hang: usize,
    previous: f32,
    missed: bool,
}
impl Default for Talker {
    fn default() -> Self {
        Self {
            stream: 0,
            sequence: 0,
            queue: [None; DEPTH],
            samples: [0; SAMPLES],
            cursor: SAMPLES,
            warm: WARMUP,
            hang: 0,
            previous: 0.,
            missed: true,
        }
    }
}
impl Talker {
    fn push(&mut self, p: Packet) {
        let delta = p.seq.wrapping_sub(self.sequence) as i32;
        if self.hang == 0 || self.stream != p.stream || delta >= DEPTH as i32 {
            self.stream = p.stream;
            self.sequence = p.seq;
            self.warm = WARMUP;
            self.previous = 0.;
            self.cursor = SAMPLES;
            self.missed = true;
            self.queue.fill(None);
        } else if delta < 0 {
            // A first packet slightly out of order can still be inserted.
            if self.warm == 0 || delta < -2 {
                return;
            }
            self.sequence = p.seq;
        }
        let slot = &mut self.queue[p.seq as usize % DEPTH];
        if slot.is_some_and(|(n, _)| n == p.seq) {
            return;
        }
        *slot = Some((p.seq, p.block));
        self.hang = HANG;
    }
    fn sample(&mut self) -> f32 {
        if self.hang == 0 {
            return 0.;
        }
        self.hang -= 1;
        if self.warm > 0 {
            self.warm -= 1;
            return 0.;
        }
        if self.cursor == SAMPLES {
            let n = self.sequence;
            self.sequence = self.sequence.wrapping_add(1);
            self.cursor = 0;
            let block = self.queue[n as usize % DEPTH]
                .take()
                .filter(|(seq, _)| *seq == n)
                .and_then(|(_, b)| b.decode());
            if let Some(pcm) = block {
                self.samples = pcm;
                if self.missed {
                    for (i, s) in self.samples.iter_mut().take(32).enumerate() {
                        *s = (*s as i32 * i as i32 / 32) as i16;
                    }
                }
                self.missed = false;
            } else {
                self.missed = true;
            }
        }
        let sample = if self.missed {
            self.previous * 0.87
        } else {
            self.samples[self.cursor] as f32 / 32768.
        };
        self.cursor += 1;
        self.previous = sample;
        sample
    }
}
pub struct Playout {
    shared: Arc<Shared>,
    epoch: u32,
    rx: Receiver<Envelope>,
    peers: Box<[Talker]>,
    active: u16,
}
pub fn channel() -> (Output, Playout) {
    let shared = Arc::new(Shared::default());
    let (tx, rx) = sync_channel(48);
    let out = Output {
        shared: shared.clone(),
        tx,
    };
    let peers = (0..PLAYERS).map(|_| Talker::default()).collect();
    (
        out,
        Playout {
            shared,
            epoch: 0,
            rx,
            peers,
            active: 0,
        },
    )
}
impl Playout {
    /// Call once per device buffer.
    pub fn poll(&mut self) {
        let epoch = self.shared.epoch.load(Ordering::Acquire);
        let muted = self.shared.muted.load(Ordering::Acquire);
        for (i, p) in self.peers.iter_mut().enumerate() {
            if epoch != self.epoch || (muted >> i) & 1 != 0 {
                p.hang = 0;
                self.active &= !(1 << i);
            }
        }
        self.epoch = epoch;
        for (current, packet) in self.rx.try_iter().take(48) {
            if current == epoch && (muted >> packet.sender) & 1 == 0 {
                let peer = &mut self.peers[packet.sender as usize];
                peer.push(packet);
                self.active |= 1 << packet.sender;
            }
        }
        self.shared.active.store(self.active, Ordering::Release);
    }
    /// One mono sample at 16 kHz, resampled by the device mixer.
    pub fn sample(&mut self) -> f32 {
        let mut value = 0.;
        let mut bits = self.active;
        while bits != 0 {
            let i = bits.trailing_zeros() as usize;
            let peer = &mut self.peers[i];
            value += peer.sample();
            if peer.hang == 0 {
                self.active &= !(1 << i);
            }
            bits &= bits - 1;
        }
        value.clamp(-1., 1.)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn packet(seq: u32, level: i16) -> Packet {
        Packet {
            sender: 2,
            stream: 5,
            seq,
            block: Block::encode(&[level; SAMPLES]),
        }
    }
    fn finish(p: &mut Playout, n: usize) -> f32 {
        let mut last = 0.;
        for _ in 0..n {
            last = p.sample();
        }
        last
    }
    #[test]
    fn loss_duplicate_reorder_and_wrap() {
        let (out, mut p) = channel();
        for (n, x) in [(0, -14000), (u32::MAX, 18000), (2, 19000), (0, 8000)] {
            assert!(out.push(packet(n, x)));
        }
        p.poll();
        assert_eq!(out.active(), 4);
        assert_eq!(finish(&mut p, WARMUP), 0.);
        assert!(finish(&mut p, SAMPLES) > 0.5);
        assert!(finish(&mut p, SAMPLES) < -0.4);
        assert!(finish(&mut p, SAMPLES).abs() < 1e-6);
        assert!(finish(&mut p, SAMPLES) > 0.5);
        finish(&mut p, HANG);
        p.poll();
        assert_eq!(out.active(), 0);
    }
    #[test]
    fn only_full_queues_count_as_overflows() {
        let (out, mut p) = channel();
        for seq in 0..48 {
            assert!(out.push(packet(seq, 1200)));
        }
        assert!(!out.push(packet(48, 1200)));
        out.toggle_mute(2);
        assert!(!out.push(packet(49, 1200)));
        p.poll();
        assert_eq!(out.overflows(), 1);
        assert_eq!(out.active(), 0);
    }
    #[test]
    fn old_audio_does_not_cross_session_or_mute() {
        let (out, mut p) = channel();
        out.push(packet(9, 25000));
        out.reset();
        p.poll();
        assert_eq!(out.active(), 0);
        assert!(out.push(packet(1, 10000)));
        p.poll();
        assert!(finish(&mut p, WARMUP + 60) > 0.25);
        out.toggle_mute(2);
        out.flush();
        assert!(out.muted(2));
        assert!(!out.push(packet(2, 10000)));
        p.poll();
        assert_eq!(out.active(), 0);
        assert_eq!(p.sample(), 0.);
        out.toggle_mute(2);
        p.poll();
        assert_eq!(p.sample(), 0.);
        assert!(!out.push(Packet {
            sender: 255,
            ..packet(0, 1)
        }));
    }
}
