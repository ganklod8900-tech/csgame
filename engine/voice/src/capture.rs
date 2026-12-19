//! Push-to-talk lease shared by UI, input and network threads. Closing a
//! lease invalidates both an old device callback and any unsent audio.
use crate::Block;
use std::sync::{
    Arc,
    atomic::{AtomicU64, Ordering},
    mpsc::{self, Receiver, SyncSender},
};

#[derive(Clone)]
pub struct Input {
    epoch: Arc<AtomicU64>,
    tx: SyncSender<(u64, Block)>,
}
#[derive(Clone)]
pub struct Source {
    input: Input,
    epoch: u64,
}
pub struct Pending {
    epoch: Arc<AtomicU64>,
    rx: Receiver<(u64, Block)>,
}
pub fn uplink() -> (Input, Pending) {
    let (tx, rx) = mpsc::sync_channel(4);
    let epoch = Arc::new(AtomicU64::new(0));
    (
        Input {
            tx,
            epoch: epoch.clone(),
        },
        Pending { epoch, rx },
    )
}
impl Input {
    pub fn open(&self) -> Source {
        let epoch = self.epoch.fetch_add(1, Ordering::AcqRel).wrapping_add(1);
        Source {
            input: self.clone(),
            epoch,
        }
    }
    pub fn close(&self) {
        self.epoch.fetch_add(1, Ordering::AcqRel);
    }
}
impl Source {
    pub fn active(&self) -> bool {
        self.epoch == self.input.epoch.load(Ordering::Acquire)
    }
    /// Revocation of a stale device cannot end a newer key press.
    pub fn revoke(&self) {
        let _ = self.input.epoch.compare_exchange(
            self.epoch,
            self.epoch.wrapping_add(1),
            Ordering::AcqRel,
            Ordering::Acquire,
        );
    }
    pub fn push(&self, block: Block) -> bool {
        self.active() && self.input.tx.try_send((self.epoch, block)).is_ok()
    }
}
impl Pending {
    pub fn frames(&self) -> impl Iterator<Item = Block> + '_ {
        self.rx.try_iter().take(4).filter_map(|(epoch, block)| {
            (epoch == self.epoch.load(Ordering::Acquire)).then_some(block)
        })
    }
    pub fn invalidate(&self) {
        self.epoch.fetch_add(1, Ordering::AcqRel);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn releasing_key_cancels_waiting_and_future_audio() {
        let (key, rx) = uplink();
        let source = key.open();
        for _ in 0..4 {
            assert!(source.push(Block::default()));
        }
        assert!(!source.push(Block::default()));
        key.close();
        assert!(!source.push(Block::default()));
        assert_eq!(rx.frames().count(), 0);
        let next = key.open();
        source.revoke();
        assert!(next.push(Block::default()));
        assert!(!source.active());
        assert_eq!(rx.frames().count(), 1);
        rx.invalidate();
        assert!(!next.active());
    }
}
