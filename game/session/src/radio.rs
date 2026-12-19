//! Match-scoped radio. Speech goes directly between the device and socket
//! threads. A slow render frame cannot hold up either of them.
use crate::connection::Connection;
use anyhow::Result;
use std::sync::{
    Arc,
    atomic::{AtomicU8, AtomicU32, Ordering},
};
use tide_voice::{Input, Output, Pending, Source};

const OFF: u8 = u8::MAX;
#[derive(Default)]
struct Counters {
    sent: AtomicU32,
    received: AtomicU32,
}
#[derive(Clone, Copy, Debug)]
pub struct RadioStats {
    pub sent: u32,
    pub received: u32,
    pub capture_overflows: u32,
    pub playback_overflows: u32,
}
#[derive(Clone)]
pub struct Radio {
    playback_baseline: u32,
    input: Input,
    pub output: Output,
    slot: Arc<AtomicU8>,
    counters: Arc<Counters>,
}
pub(super) struct Relay {
    input: Pending,
    output: Output,
    slot: Arc<AtomicU8>,
    counters: Arc<Counters>,
    last: Option<usize>,
}
impl Radio {
    pub(super) fn connect(output: Output) -> (Self, Relay) {
        output.reset();
        let (tx, rx) = tide_voice::uplink();
        let counters = Arc::new(Counters::default());
        let slot = Arc::new(AtomicU8::new(OFF));
        (
            Self {
                counters: counters.clone(),
                playback_baseline: output.overflows(),
                input: tx,
                output: output.clone(),
                slot: slot.clone(),
            },
            Relay {
                counters,
                input: rx,
                output,
                slot,
                last: None,
            },
        )
    }
    /// Datagrams at the session boundary, before any local mute filtering.
    /// Overflow counts exclude muted speakers and deliberate PTT revocations.
    pub fn stats(&self) -> RadioStats {
        RadioStats {
            sent: self.counters.sent.load(Ordering::Relaxed),
            received: self.counters.received.load(Ordering::Relaxed),
            capture_overflows: self.input.overflows(),
            playback_overflows: self.output.overflows().wrapping_sub(self.playback_baseline),
        }
    }
    /// Reject a key press from the previous render frame after a slot
    /// change. A newly opened source is invalidated on every transition.
    pub fn begin(&self, id: usize) -> Option<Source> {
        if id >= 10 || self.slot.load(Ordering::Acquire) as usize != id {
            return None;
        }
        let source = self.input.open();
        if self.slot.load(Ordering::Acquire) as usize != id {
            source.revoke();
            return None;
        }
        Some(source)
    }
}
impl Relay {
    pub(super) fn tick(&mut self, c: &mut Connection) -> Result<()> {
        let desired =
            c.id.filter(|_| c.frame.is_some() && c.rules.mode != bw_modes::Mode::Deathmatch);
        let slot = desired.map_or(OFF, |id| id as u8);
        if self.slot.load(Ordering::Acquire) != slot {
            self.slot.store(OFF, Ordering::Release);
            self.input.invalidate();
            if let Some(id) = desired {
                if self.last.is_some_and(|last| last != id) {
                    self.output.reset();
                } else {
                    self.output.flush();
                }
                self.last = Some(id);
            } else {
                self.output.flush();
            }
            c.take_radio().for_each(drop);
            self.slot.store(slot, Ordering::Release);
            return Ok(());
        }
        for block in self.input.frames() {
            if c.voice(block)? {
                self.counters.sent.fetch_add(1, Ordering::Relaxed);
            }
        }
        for packet in c.take_radio() {
            self.counters.received.fetch_add(1, Ordering::Relaxed);
            self.output.push(packet);
        }
        Ok(())
    }
}
impl Drop for Relay {
    fn drop(&mut self) {
        self.slot.store(OFF, Ordering::Release);
        self.input.invalidate();
        self.output.reset();
    }
}
