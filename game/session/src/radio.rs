//! Match-scoped radio. Speech goes directly between the device and socket
//! threads. A slow render frame cannot hold up either of them.
use crate::connection::Connection;
use anyhow::Result;
use std::sync::{
    Arc,
    atomic::{AtomicU8, Ordering},
};
use tide_voice::{Input, Output, Pending, Source};

const OFF: u8 = u8::MAX;
#[derive(Clone)]
pub struct Radio {
    input: Input,
    pub output: Output,
    slot: Arc<AtomicU8>,
}
pub(super) struct Relay {
    input: Pending,
    output: Output,
    slot: Arc<AtomicU8>,
    last: Option<usize>,
}
impl Radio {
    pub(super) fn connect(output: Output) -> (Self, Relay) {
        output.reset();
        let (tx, rx) = tide_voice::uplink();
        let slot = Arc::new(AtomicU8::new(OFF));
        (
            Self {
                input: tx,
                output: output.clone(),
                slot: slot.clone(),
            },
            Relay {
                input: rx,
                output,
                slot,
                last: None,
            },
        )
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
            c.voice(block)?;
        }
        for packet in c.take_radio() {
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
