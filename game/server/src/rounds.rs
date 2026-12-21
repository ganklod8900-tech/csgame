//! Attribution uses the phase *entering* the simulation step. A reset belongs
//! to the intermission it finished. The first tick of a rematch belongs to the
//! new match even if it was requested while dispatching a packet.
use super::Metrics;
use bw_modes::{Phase, Reason, Status};
use serde::Serialize;
use std::collections::VecDeque;

// A full 99-round half on each side fits in the bounded report. No recording,
// names or addresses are required to account for a round.
const RETAIN: usize = 198;
const BINS: usize = 65_536;

#[derive(Clone, Debug, Default, Serialize)]
pub struct Round {
    pub match_id: u32,
    pub round: u16,
    pub attack: u8,
    pub score: [u16; 2],
    pub reason: Option<Reason>,
    pub site: Option<u8>,
    pub first_tick: u32,
    pub last_tick: u32,
    pub ticks: u32,
    pub buy_ticks: u32,
    pub live_ticks: u32,
    pub armed_ticks: u32,
    pub end_ticks: u32,
    pub received: u64,
    pub sent: u64,
    pub bytes: u64,
    pub rejected: u64,
    pub joins: u64,
    pub snapshots: u64,
    pub max_batch: u32,
    pub late_starts: u32,
    pub discarded_ticks: u64,
    pub over_budget: u32,
    pub receive_us: u64,
    pub simulation_us: u64,
    pub replication_us: u64,
    pub mean_tick_us: f64,
    pub peak_tick: u32,
    pub max_tick_us: u32,
    pub p50_us: Option<u32>,
    pub p95_us: Option<u32>,
    pub p99_us: Option<u32>,
    pub overflow_samples: u32,
}

#[derive(Clone, Serialize)]
pub struct Timeline {
    pub waiting_ticks: u64,
    pub final_ticks: u64,
    pub archived_ticks: u64,
    pub archived_rounds: u64,
    pub rounds: VecDeque<Round>,
}
// Keep the shutdown log short even after hours of rematches. The complete
// report, including every retained round, goes to the metrics file.
impl std::fmt::Debug for Timeline {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Timeline")
            .field("waiting_ticks", &self.waiting_ticks)
            .field("final_ticks", &self.final_ticks)
            .field("archived_rounds", &self.archived_rounds)
            .field("retained_rounds", &self.rounds.len())
            .finish()
    }
}
impl Default for Timeline {
    fn default() -> Self {
        Self {
            waiting_ticks: 0,
            final_ticks: 0,
            archived_ticks: 0,
            archived_rounds: 0,
            rounds: VecDeque::with_capacity(RETAIN),
        }
    }
}

#[derive(Default)]
struct Counters {
    received: u64,
    sent: u64,
    bytes: u64,
    rejected: u64,
    joins: u64,
    snapshots: u64,
    late_starts: u32,
    discarded_ticks: u64,
    over_budget: u32,
    receive_us: u64,
    simulation_us: u64,
    replication_us: u64,
}
impl From<&Metrics> for Counters {
    fn from(m: &Metrics) -> Self {
        Self {
            received: m.received,
            sent: m.sent,
            bytes: m.bytes,
            rejected: m.rejected,
            joins: m.joins,
            snapshots: m.snapshots,
            late_starts: m.late_starts,
            discarded_ticks: m.discarded_ticks,
            over_budget: m.over_budget,
            receive_us: m.receive_us,
            simulation_us: m.simulation_us,
            replication_us: m.replication_us,
        }
    }
}

/// A fixed microsecond histogram avoids allocating or sorting a round of ticks
/// on the game thread. Percentiles outside its domain are reported as null.
struct Times {
    counts: Box<[u32]>,
    used: usize,
}
impl Default for Times {
    fn default() -> Self {
        Self {
            counts: vec![0; BINS].into_boxed_slice(),
            used: 0,
        }
    }
}
impl Times {
    fn add(&mut self, us: u32, r: &mut Round) {
        let i = us as usize;
        if i < BINS {
            self.counts[i] += 1;
            self.used = self.used.max(i + 1);
        } else {
            r.overflow_samples += 1;
        }
    }
    fn finish(&mut self, r: &mut Round) {
        let mut n = 0;
        let cut = |pct: u32| (r.ticks - 1) * pct / 100;
        for (i, count) in self.counts[..self.used].iter_mut().enumerate() {
            n += std::mem::take(count);
            for (p, dst) in [
                (50, &mut r.p50_us),
                (95, &mut r.p95_us),
                (99, &mut r.p99_us),
            ] {
                if dst.is_none() && n > cut(p) {
                    *dst = Some(i as u32);
                }
            }
        }
        self.used = 0;
    }
}

pub(super) struct Capture {
    match_id: u32,
    current: Option<Round>,
    before: Counters,
    times: Times,
    recent: [u32; 4],
    cursor: usize,
    stride: usize,
}
impl Capture {
    pub fn new(hz: u16) -> Self {
        debug_assert!(matches!(hz, 64 | 128));
        Self {
            match_id: 1,
            current: None,
            before: Counters::default(),
            times: Times::default(),
            recent: [0; 4],
            cursor: 0,
            stride: usize::from(hz / 32),
        }
    }
    /// Snapshots are generated at 32 Hz. Report the worst completed tick in
    /// the preceding interval, including the previously sent snapshot itself.
    pub fn peak_us(&self) -> u32 {
        self.recent[..self.stride]
            .iter()
            .copied()
            .max()
            .unwrap_or(0)
    }
    pub fn rematch(&mut self, m: &mut Metrics) {
        self.finish(m);
        self.match_id = self.match_id.saturating_add(1);
    }
    pub fn tick(&mut self, m: &mut Metrics, us: u32, before: Status, after: Status, waiting: bool) {
        self.recent[self.cursor] = us;
        self.cursor = (self.cursor + 1) % self.stride;
        let prev = std::mem::replace(&mut self.before, Counters::from(&*m));
        let batch = (m.snapshots - prev.snapshots) as u32;
        m.max_batch = m.max_batch.max(batch);
        if before.phase == Phase::Final {
            m.timeline.final_ticks += 1;
            return;
        }
        if waiting {
            m.timeline.waiting_ticks += 1;
            return;
        }
        let r = self.current.get_or_insert_with(|| Round {
            match_id: self.match_id,
            round: before.round,
            attack: before.attack,
            first_tick: m.ticks,
            ..Round::default()
        });
        debug_assert_eq!(r.round, before.round);
        match before.phase {
            Phase::Buy => r.buy_ticks += 1,
            Phase::Live => r.live_ticks += 1,
            Phase::Armed => {
                r.armed_ticks += 1;
                r.site = Some(before.site);
            }
            Phase::End => r.end_ticks += 1,
            Phase::Final => unreachable!(),
        }
        // Never replace the final round's result with a match-level draw.
        let status = if before.phase == Phase::End {
            before
        } else {
            after
        };
        if status.phase == Phase::Armed {
            r.site = Some(status.site);
        }
        r.reason = status.reason;
        r.score = status.score;
        r.received += m.received - prev.received;
        r.sent += m.sent - prev.sent;
        r.bytes += m.bytes - prev.bytes;
        r.rejected += m.rejected - prev.rejected;
        r.joins += m.joins - prev.joins;
        r.snapshots += u64::from(batch);
        r.max_batch = r.max_batch.max(batch);
        r.late_starts += m.late_starts - prev.late_starts;
        r.discarded_ticks += m.discarded_ticks - prev.discarded_ticks;
        r.over_budget += m.over_budget - prev.over_budget;
        r.receive_us += m.receive_us - prev.receive_us;
        r.simulation_us += m.simulation_us - prev.simulation_us;
        r.replication_us += m.replication_us - prev.replication_us;
        r.ticks += 1;
        r.last_tick = m.ticks;
        r.mean_tick_us += (f64::from(us) - r.mean_tick_us) / f64::from(r.ticks);
        if r.ticks == 1 || us > r.max_tick_us {
            r.peak_tick = m.ticks;
            r.max_tick_us = us;
        }
        self.times.add(us, r);
        if before.round != after.round || after.phase == Phase::Final {
            self.finish(m);
        }
    }
    pub fn finish(&mut self, m: &mut Metrics) {
        if let Some(mut r) = self.current.take() {
            self.times.finish(&mut r);
            let log = &mut m.timeline;
            if log.rounds.len() == RETAIN {
                let dropped = log.rounds.pop_front().unwrap();
                log.archived_ticks += u64::from(dropped.ticks);
                log.archived_rounds += 1;
            }
            log.rounds.push_back(r);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use bw_modes::{Mode, Rules};

    fn observe(c: &mut Capture, m: &mut Metrics, before: Status, after: Status, cost: u32) {
        m.ticks += 1;
        m.received += 2;
        m.snapshots += 3;
        m.bytes += 470;
        c.tick(m, cost, before, after, false);
    }
    #[test]
    fn every_completed_tick_is_visible_to_a_32_hz_client() {
        let status = Status::start(Rules::default());
        for hz in [64u16, 128] {
            let stride = usize::from(hz / 32);
            for offset in 0..stride {
                let mut c = Capture::new(hz);
                let mut m = Metrics::default();
                for i in 0..stride * 3 {
                    if i % stride == 0 {
                        assert_eq!(
                            c.peak_us(),
                            match i / stride {
                                0 => 0,
                                1 => 10_000,
                                _ => 31,
                            }
                        );
                    }
                    observe(
                        &mut c,
                        &mut m,
                        status,
                        status,
                        if i == offset { 10_000 } else { 31 },
                    );
                }
            }
        }
    }

    #[test]
    fn round_reports_preserve_stages_stalls_and_draws() {
        let mut c = Capture::new(128);
        let mut m = Metrics {
            ticks: 1,
            received: 6,
            ..Metrics::default()
        };
        let buy = Status::start(Rules::default());
        c.tick(&mut m, 999, buy, buy, true);
        assert_eq!(m.timeline.waiting_ticks, 1);
        let live = Status {
            phase: Phase::Live,
            ..buy
        };
        let armed = Status {
            phase: Phase::Armed,
            site: 1,
            ..live
        };
        let end = Status {
            phase: Phase::End,
            reason: Some(Reason::Detonated),
            score: [1, 0],
            ..armed
        };
        let next = Status {
            round: 2,
            score: [1, 0],
            attack: 1,
            ..buy
        };
        observe(&mut c, &mut m, buy, live, 20);
        observe(&mut c, &mut m, live, armed, 80);
        observe(&mut c, &mut m, armed, end, 30);
        observe(&mut c, &mut m, end, next, 10);
        let r = &m.timeline.rounds[0];
        assert_eq!(
            (r.first_tick, r.last_tick, r.ticks, r.peak_tick),
            (2, 5, 4, 3)
        );
        assert_eq!(
            (r.buy_ticks, r.live_ticks, r.armed_ticks, r.end_ticks),
            (1, 1, 1, 1)
        );
        assert_eq!(
            (r.received, r.snapshots, r.bytes, r.max_batch),
            (8, 12, 1880, 3)
        );
        assert_eq!(
            (r.mean_tick_us, r.p50_us, r.p99_us),
            (35., Some(20), Some(30))
        );
        assert_eq!(
            (r.score, r.reason, r.site),
            ([1, 0], Some(Reason::Detonated), Some(1))
        );
        let draw = Status {
            reason: Some(Reason::Timeout),
            phase: Phase::End,
            score: [1, 1],
            ..next
        };
        let result = Status {
            phase: Phase::Final,
            reason: Some(Reason::Draw),
            ..draw
        };
        observe(&mut c, &mut m, next, draw, 17);
        observe(&mut c, &mut m, draw, result, 17);
        observe(&mut c, &mut m, result, result, 95_000);
        assert_eq!(m.timeline.final_ticks, 1);
        let r = &m.timeline.rounds[1];
        assert_eq!(
            (r.p95_us, r.score, r.reason, r.attack),
            (Some(17), [1, 1], Some(Reason::Timeout), 1)
        );
        c.rematch(&mut m);
        observe(&mut c, &mut m, buy, live, 80_000);
        c.finish(&mut m);
        c.finish(&mut m);
        assert_eq!(m.timeline.rounds.len(), 3);
        let r = &m.timeline.rounds[2];
        assert_eq!(
            (r.match_id, r.reason, r.p99_us, r.overflow_samples),
            (2, None, None, 1)
        );
        assert_eq!((r.max_tick_us, r.first_tick), (80_000, 9));
    }

    #[test]
    fn complete_round_quantiles_include_old_ticks_and_reuse_counts() {
        let mut c = Capture::new(128);
        let mut m = Metrics::default();
        let buy = Status::start(Rules::default());
        for i in 0..30_000 {
            observe(
                &mut c,
                &mut m,
                buy,
                buy,
                if i < 10_000 { 7_000 } else { 40 },
            );
        }
        c.finish(&mut m);
        let r = &m.timeline.rounds[0];
        assert_eq!(
            (r.p50_us, r.p95_us, r.p99_us),
            (Some(40), Some(7000), Some(7000))
        );
        assert_eq!(r.ticks, 30_000);
        for x in 0..100 {
            observe(&mut c, &mut m, buy, buy, x);
        }
        c.finish(&mut m);
        let r = &m.timeline.rounds[1];
        assert_eq!(
            (r.p50_us, r.p95_us, r.p99_us),
            (Some(49), Some(94), Some(98))
        );
    }

    #[test]
    fn repeated_deathmatch_reports_have_bounded_storage() {
        let mut c = Capture::new(64);
        let mut m = Metrics::default();
        let start = Status::start(Rules {
            mode: Mode::Deathmatch,
            ..Rules::default()
        });
        let end = Status {
            phase: Phase::Final,
            reason: Some(Reason::Score),
            ..start
        };
        let reserved = m.timeline.rounds.capacity();
        for _ in 0..RETAIN + 5 {
            observe(&mut c, &mut m, start, end, 10);
            c.rematch(&mut m);
        }
        assert_eq!(m.timeline.rounds.capacity(), reserved);
        assert_eq!(m.timeline.rounds.len(), RETAIN);
        assert_eq!(m.timeline.rounds[0].match_id, 6);
        assert_eq!(m.timeline.rounds[0].reason, Some(Reason::Score));
        assert_eq!(
            (m.timeline.archived_rounds, m.timeline.archived_ticks),
            (5, 5)
        );
        assert_eq!(
            m.timeline.rounds.iter().map(|r| r.ticks).sum::<u32>() as u64
                + m.timeline.archived_ticks,
            u64::from(m.ticks)
        );
    }
}
