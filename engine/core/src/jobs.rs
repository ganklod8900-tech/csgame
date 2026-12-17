//! A bounded worker count leaves a logical CPU available for the main loop.
//! Stateful simulation stays on the authority thread, independent jobs can fan out.
use rayon::prelude::*;
use std::sync::{
    OnceLock,
    atomic::{AtomicUsize, Ordering},
};
static POOL: OnceLock<rayon::ThreadPool> = OnceLock::new();
static PENDING: AtomicUsize = AtomicUsize::new(0);

fn workers() -> &'static rayon::ThreadPool {
    POOL.get_or_init(|| {
        let available = std::thread::available_parallelism().map_or(1, usize::from);
        let count = available.saturating_sub(1).clamp(1, 12);
        tracing::debug!(count, "initializing background job pool");
        rayon::ThreadPoolBuilder::new()
            .num_threads(count)
            .thread_name(|n| format!("tide-job-{n}"))
            .build()
            .expect("unable to start job pool")
    })
}
pub fn pending() -> usize {
    PENDING.load(Ordering::Relaxed)
}
pub fn submit(job: impl FnOnce() + Send + 'static) {
    PENDING.fetch_add(1, Ordering::Relaxed);
    workers().spawn_fifo(move || {
        if std::panic::catch_unwind(std::panic::AssertUnwindSafe(job)).is_err() {
            tracing::error!("worker panicked");
        }
        PENDING.fetch_sub(1, Ordering::Relaxed);
    });
}
pub fn batch<A: Sync, B: Send, E: Send>(
    data: &[A],
    job: impl Fn(&A) -> Result<B, E> + Send + Sync,
) -> Result<Vec<B>, E> {
    workers().install(|| data.par_iter().map(job).collect())
}
pub fn join<A: Send, B: Send>(
    a: impl FnOnce() -> A + Send,
    b: impl FnOnce() -> B + Send,
) -> (A, B) {
    workers().install(|| rayon::join(a, b))
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn indexed_batches_preserve_order() {
        let data: Vec<usize> = (0..1200).collect();
        let products = batch(&data, |n| Ok::<_, ()>(n * n)).unwrap();
        assert!(products.into_iter().enumerate().all(|(i, x)| x == i * i))
    }
}
