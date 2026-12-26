//! Bounded producer/consumer for background decoding. Only the newest
//! request for a handle can publish, regardless of worker completion order.
use anyhow::Result;
use std::{collections::VecDeque, sync::mpsc};
type Load<T> = Box<dyn FnOnce() -> Result<T> + Send + 'static>;
type Reply<T> = (usize, u64, Result<T>);
const MAX_ACTIVE: usize = 8;

pub struct Stream<T> {
    tx: mpsc::Sender<Reply<T>>,
    rx: mpsc::Receiver<Reply<T>>,
    versions: Vec<u64>,
    waiting: VecDeque<(usize, Load<T>)>,
    active: usize,
}
impl<T: Send + 'static> Stream<T> {
    pub fn new(size: usize) -> Self {
        let (tx, rx) = mpsc::channel();
        Self {
            tx,
            rx,
            versions: vec![0; size],
            waiting: VecDeque::with_capacity(size),
            active: 0,
        }
    }
    /// A lazily loaded model receives its own hot-reload slot.
    pub fn register(&mut self) -> usize {
        let id = self.versions.len();
        self.versions.push(0);
        id
    }
    /// A handle has been rebound to another file. A previous export may
    /// finish on a worker but must never overwrite the newly selected map.
    pub fn invalidate(&mut self, id: usize) {
        if let Some(version) = self.versions.get_mut(id) {
            *version = version.wrapping_add(1);
            self.waiting.retain(|(slot, _)| *slot != id);
        }
    }
    /// At most one queued request per handle plus eight in-flight jobs.
    /// Jobs that completed but haven't been uploaded still occupy a slot.
    pub fn request(&mut self, id: usize, job: impl FnOnce() -> Result<T> + Send + 'static) -> bool {
        let Some(version) = self.versions.get_mut(id) else {
            return false;
        };
        *version = version.wrapping_add(1);
        if let Some((_, old)) = self.waiting.iter_mut().find(|(k, _)| *k == id) {
            *old = Box::new(job);
        } else {
            self.waiting.push_back((id, Box::new(job)));
        }
        self.schedule();
        true
    }
    fn schedule(&mut self) {
        while self.active < MAX_ACTIVE {
            let Some((id, job)) = self.waiting.pop_front() else {
                break;
            };
            self.active += 1;
            let version = self.versions[id];
            let tx = self.tx.clone();
            tide_core::jobs::submit(move || {
                let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(job))
                    .unwrap_or_else(|_| Err(anyhow::anyhow!("resource loader panicked")));
                let _ = tx.send((id, version, result));
            });
        }
    }
    pub fn pending(&self) -> usize {
        self.active + self.waiting.len()
    }
    /// Normal rendering never waits on a worker.
    pub fn poll(&mut self) -> Option<(usize, Result<T>)> {
        self.next(false)
    }
    /// Drain a load during an explicit prewarm, e.g. for a benchmark.
    pub fn wait_one(&mut self) -> Option<(usize, Result<T>)> {
        self.next(true)
    }
    fn next(&mut self, block: bool) -> Option<(usize, Result<T>)> {
        while self.active > 0 {
            let (id, version, result) = if block {
                self.rx.recv().ok()?
            } else {
                self.rx.try_recv().ok()?
            };
            self.active -= 1;
            self.schedule();
            if self.versions[id] == version {
                return Some((id, result));
            }
        }
        None
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn changing_maps_discards_old_jobs_and_keeps_lazy_slots() {
        let mut stream = Stream::new(12);
        for i in 0..12 {
            assert!(stream.request(i, move || Ok(i)));
        }
        stream.invalidate(0);
        stream.invalidate(11);
        let lazy = stream.register();
        assert_eq!(lazy, 12);
        assert!(stream.request(lazy, || Ok(99)));
        let mut data = Vec::new();
        while let Some((_, value)) = stream.wait_one() {
            data.push(value.unwrap());
        }
        data.sort();
        assert_eq!(data, [1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 99]);
    }
    #[test]
    fn long_batch_deduplicates_queued_and_discards_in_flight_stale_results() {
        let mut jobs = Stream::new(40);
        for id in 0..40 {
            assert!(jobs.request(id, move || Ok(id)));
        }
        assert!(!jobs.request(100, || Ok(0)));
        for rev in 1..=100 {
            assert!(jobs.request(39, move || Ok(39 + rev)));
        }
        assert_eq!(jobs.pending(), 40);
        assert!(jobs.request(0, || Ok(88)));
        let mut seen = [None; 40];
        while let Some((id, x)) = jobs.wait_one() {
            assert_eq!(seen[id].replace(x.unwrap()), None);
        }
        assert_eq!(jobs.pending(), 0);
        for (id, value) in seen.into_iter().enumerate() {
            assert_eq!(
                value,
                Some(match id {
                    0 => 88,
                    39 => 139,
                    _ => id,
                })
            );
        }
    }
}
