//! Rolling frame times. Tail FPS uses the reciprocal of mean slowest frame time.
mod thread;
use serde::Serialize;
pub use thread::thread_cpu_time;
#[derive(Debug, Default, Clone, Copy, Serialize)]
pub struct Report {
    pub frames: usize,
    pub fps: f32,
    pub low_1: Option<f32>,
    pub low_01: Option<f32>,
    pub mean_ms: f32,
    /// Elapsed time spent in the update and render calls, including waits.
    pub cpu_ms: f32,
    /// Scheduled CPU time of the render thread. Worker threads are excluded.
    pub thread_ms: Option<f32>,
    pub gpu_ms: Option<f32>,
    pub ram_mib: Option<u64>,
}
#[derive(Debug, Clone, Copy, Serialize)]
pub struct Sample {
    pub frame: f32,
    pub cpu: f32,
    pub thread: Option<f32>,
    pub gpu: Option<f32>,
}
pub const WINDOW: usize = 2400;
pub struct Profiler {
    samples: Vec<Sample>,
    cursor: usize,
    work: Vec<f32>,
    pub report: Report,
    seconds: f32,
}
impl Default for Profiler {
    fn default() -> Self {
        Self {
            samples: Vec::with_capacity(WINDOW),
            cursor: 0,
            work: Vec::with_capacity(WINDOW),
            report: Report::default(),
            seconds: 0.,
        }
    }
}
fn measured_mean(values: impl Iterator<Item = f32>) -> Option<f32> {
    let (count, total) = values.fold((0, 0.), |(n, sum), v| (n + 1, sum + v));
    (count > 0).then(|| total / count as f32)
}
impl Profiler {
    pub fn record(&mut self, dt: f32, cpu_ms: f32, gpu_ms: Option<f32>) {
        self.record_measured(dt, cpu_ms, gpu_ms, None);
    }
    pub fn record_measured(
        &mut self,
        dt: f32,
        cpu_ms: f32,
        gpu_ms: Option<f32>,
        thread_ms: Option<f32>,
    ) {
        let frame = dt * 1000.;
        if !frame.is_finite() || frame <= 0. || !cpu_ms.is_finite() {
            return;
        }
        let sample = Sample {
            frame,
            cpu: cpu_ms.max(0.),
            thread: thread_ms.filter(|ms| ms.is_finite() && *ms >= 0.),
            gpu: gpu_ms.filter(|ms| ms.is_finite() && *ms >= 0.),
        };
        if self.samples.len() < WINDOW {
            self.samples.push(sample);
        } else {
            self.samples[self.cursor] = sample;
            self.cursor = (self.cursor + 1) % WINDOW;
        }
        self.seconds += dt;
        if self.seconds >= 0.4 || self.samples.len() == 1 {
            self.report = self.summary();
            // The HUD responds quickly when workload changes. Tail metrics and the
            // benchmark export use the complete window.
            let last = self.samples().rev().take(90);
            let (count, sum) = last.fold((0, 0.), |(n, total), s| (n + 1, total + s.frame));
            self.report.fps = 1000. * count as f32 / sum;
            self.report.ram_mib = resident();
            self.seconds = 0.;
        }
    }
    pub fn samples(&self) -> impl DoubleEndedIterator<Item = Sample> + '_ {
        self.samples[self.cursor..]
            .iter()
            .chain(&self.samples[..self.cursor])
            .copied()
    }
    pub fn summary(&mut self) -> Report {
        self.work.clear();
        self.work.extend(self.samples.iter().map(|s| s.frame));
        let cpu = self.samples.iter().map(|s| s.cpu).sum::<f32>();
        self.work.sort_unstable_by(|a, b| b.total_cmp(a));
        let n = self.work.len();
        if n == 0 {
            return Report::default();
        }
        let mean = |count: usize| self.work[..count].iter().sum::<f32>() / count as f32;
        let tail = |size: usize| (n >= size).then(|| 1000. / mean(n.div_ceil(size)));
        Report {
            frames: n,
            cpu_ms: cpu / n as f32,
            thread_ms: measured_mean(self.samples.iter().filter_map(|s| s.thread)),
            gpu_ms: measured_mean(self.samples.iter().filter_map(|s| s.gpu)),
            fps: 1000. / mean(n),
            mean_ms: mean(n),
            low_1: tail(100),
            low_01: tail(1000),
            ..self.report
        }
    }
}
#[cfg(target_os = "linux")]
fn resident() -> Option<u64> {
    let s = std::fs::read_to_string("/proc/self/status").ok()?;
    Some(
        s.lines()
            .find(|l| l.starts_with("VmRSS:"))?
            .split_whitespace()
            .nth(1)?
            .parse::<u64>()
            .ok()?
            / 1024,
    )
}
#[cfg(target_os = "windows")]
fn resident() -> Option<u64> {
    #[repr(C)]
    #[derive(Default)]
    struct Counters {
        size: u32,
        page_faults: u32,
        peak: usize,
        working_set: usize,
        other: [usize; 6],
    }
    #[link(name = "psapi")]
    unsafe extern "system" {
        fn GetProcessMemoryInfo(handle: isize, info: *mut Counters, len: u32) -> i32;
    }
    let len = std::mem::size_of::<Counters>() as u32;
    let mut c = Counters {
        size: len,
        ..Default::default()
    };
    // SAFETY: -1 is the current process pseudo-handle and c has the Windows ABI layout.
    (unsafe { GetProcessMemoryInfo(-1, &mut c, len) } != 0)
        .then_some(c.working_set as u64 / 1_048_576)
}
#[cfg(not(any(target_os = "windows", target_os = "linux")))]
fn resident() -> Option<u64> {
    None
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn thread_cost_is_independent_of_wall_time_and_gpu_availability() {
        let mut p = Profiler::default();
        let initial = (p.samples.capacity(), p.work.capacity());
        p.record_measured(0.008, 7., None, Some(0.));
        p.record_measured(0.008, 7., Some(4.), Some(2.));
        p.record_measured(0.008, 7., Some(-1.), Some(f32::NAN));
        p.record(f32::INFINITY, 9., None);
        p.record(0.01, f32::INFINITY, None);
        let r = p.summary();
        assert_eq!(r.frames, 3);
        assert_eq!(r.cpu_ms, 7.);
        assert_eq!(r.thread_ms, Some(1.));
        assert_eq!(r.gpu_ms, Some(4.));
        for _ in 0..WINDOW {
            p.record(0.012, 5., None);
        }
        assert_eq!(p.summary().thread_ms, None);
        assert_eq!((p.samples.capacity(), p.work.capacity()), initial);
    }
    #[test]
    fn ordered_and_optional_samples() {
        let mut p = Profiler::default();
        for i in 0..WINDOW + 1 {
            p.record(0.01, i as f32, (i == 0).then_some(19.));
        }
        assert_eq!(p.samples().next().unwrap().cpu, 1.);
        assert_eq!(p.samples().next_back().unwrap().cpu, WINDOW as f32);
        assert_eq!(p.summary().gpu_ms, None);
        p.record(0.01, 0., Some(8.));
        p.record(0.01, 2., Some(10.));
        assert_eq!(p.summary().gpu_ms, Some(9.));
    }
    #[test]
    fn slow_tail() {
        let mut p = Profiler::default();
        for _ in 0..999 {
            p.record(0.01, 1., None)
        }
        p.record(0.05, 1., None);
        let r = p.summary();
        assert_eq!(r.low_01, Some(20.));
        assert!(r.low_1.unwrap() > 70.);
    }
}
