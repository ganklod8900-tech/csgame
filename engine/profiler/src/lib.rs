//! Rolling frame times. Tail FPS uses the reciprocal of mean slowest frame time.
use serde::Serialize;
#[derive(Debug, Default, Clone, Copy, Serialize)]
pub struct Report {
    pub frames: usize,
    pub fps: f32,
    pub low_1: Option<f32>,
    pub low_01: Option<f32>,
    pub mean_ms: f32,
    pub cpu_ms: f32,
    pub gpu_ms: Option<f32>,
    pub ram_mib: Option<u64>,
}
#[derive(Default)]
pub struct Profiler {
    samples: Vec<f32>,
    cursor: usize,
    work: Vec<f32>,
    pub report: Report,
    seconds: f32,
    cpu: f32,
    updates: u32,
}
impl Profiler {
    pub fn record(&mut self, dt: f32, cpu_ms: f32, gpu_ms: Option<f32>) {
        if !dt.is_finite() || dt <= 0. {
            return;
        }
        if self.samples.len() < 2400 {
            self.samples.push(dt * 1000.)
        } else {
            self.samples[self.cursor] = dt * 1000.;
            self.cursor = (self.cursor + 1) % 2400
        }
        self.seconds += dt;
        self.cpu += cpu_ms;
        self.updates += 1;
        if self.seconds >= 0.4 || self.samples.len() == 1 {
            self.report = self.summary();
            self.report.fps = self.updates as f32 / self.seconds;
            self.report.cpu_ms = self.cpu / self.updates as f32;
            self.report.gpu_ms = gpu_ms;
            self.report.ram_mib = resident();
            self.seconds = 0.;
            self.cpu = 0.;
            self.updates = 0;
        }
    }
    pub fn summary(&mut self) -> Report {
        self.work.clone_from(&self.samples);
        self.work.sort_unstable_by(|a, b| b.total_cmp(a));
        let n = self.work.len();
        if n == 0 {
            return Report::default();
        }
        let mean = |count: usize| self.work[..count].iter().sum::<f32>() / count as f32;
        let tail = |size: usize| (n >= size).then(|| 1000. / mean(n.div_ceil(size)));
        Report {
            frames: n,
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
