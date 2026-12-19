//! The device is opened on its own thread only for an explicit key hold.
//! The main thread can close the transmit gate before CPAL tears down the
//! stream. There are no files, network calls or allocations in the input callback.
use anyhow::{Context, Result, ensure};
use cpal::{
    FromSample, SizedSample,
    traits::{DeviceTrait, HostTrait, StreamTrait},
};
use std::{
    sync::{
        Arc,
        atomic::{AtomicU8, Ordering},
        mpsc,
    },
    thread::{self, JoinHandle},
};
use tide_voice::{Block, Pcm, RATE, SAMPLES, Source};

struct Convert {
    source_hz: u32,
    phase: u32,
    sum: f32,
    last: f32,
    dc: f32,
    count: usize,
    pcm: Pcm,
}
impl Convert {
    fn new(source_hz: u32) -> Self {
        Self {
            source_hz,
            phase: 0,
            sum: 0.,
            last: 0.,
            dc: 0.,
            count: 0,
            pcm: [0; SAMPLES],
        }
    }
    fn write<T: SizedSample>(&mut self, samples: &[T], channels: usize, source: &Source)
    where
        f32: FromSample<T>,
    {
        if !source.active() {
            return;
        }
        for frame in samples.chunks_exact(channels) {
            let mono = frame
                .iter()
                .map(|s| cpal::Sample::to_sample::<f32>(*s))
                .sum::<f32>()
                / channels as f32;
            let sample = if mono.is_finite() {
                mono.clamp(-1., 1.)
            } else {
                0.
            };
            // Area conversion supports non-integral rates such as 44.1 kHz.
            let mut remaining = RATE;
            while remaining > 0 {
                let used = remaining.min(self.source_hz - self.phase);
                self.sum += sample * used as f32;
                self.phase += used;
                remaining -= used;
                if self.phase != self.source_hz {
                    continue;
                }
                let avg = self.sum / self.source_hz as f32;
                self.sum = 0.;
                self.phase = 0;
                // Single-pole DC blocker, about 70 Hz.
                self.dc = avg - self.last + 0.973 * self.dc;
                self.last = avg;
                self.pcm[self.count] = (self.dc.clamp(-1., 1.) * 32767.) as i16;
                self.count += 1;
                if self.count == SAMPLES {
                    self.count = 0;
                    if self.pcm.iter().any(|v| v.unsigned_abs() >= 30) {
                        source.push(Block::encode(&self.pcm));
                    }
                }
            }
        }
    }
}

const OPENING: u8 = 0;
const TALKING: u8 = 1;
const FAILED: u8 = 2;

fn capture<T: SizedSample>(
    device: &cpal::Device,
    config: &cpal::StreamConfig,
    source: Source,
    status: Arc<AtomicU8>,
) -> Result<cpal::Stream>
where
    f32: FromSample<T>,
{
    let mut converter = Convert::new(config.sample_rate.0);
    let channels = config.channels as usize;
    Ok(device.build_input_stream(
        config,
        move |data: &[T], _| converter.write(data, channels, &source),
        move |err| {
            status.store(FAILED, Ordering::Release);
            tracing::warn!("microphone: {err}");
        },
        None,
    )?)
}
fn open(source: Source, status: Arc<AtomicU8>) -> Result<cpal::Stream> {
    let device = cpal::default_host()
        .default_input_device()
        .context("No input device")?;
    let format = device.default_input_config()?;
    let config = format.config();
    ensure!(
        config.channels > 0 && (8000..=384000).contains(&config.sample_rate.0),
        "Unsupported input"
    );
    ensure!(source.active(), "Key released during device initialization");
    let stream = match format.sample_format() {
        cpal::SampleFormat::F32 => capture::<f32>(&device, &config, source, status),
        cpal::SampleFormat::I16 => capture::<i16>(&device, &config, source, status),
        cpal::SampleFormat::U16 => capture::<u16>(&device, &config, source, status),
        cpal::SampleFormat::I32 => capture::<i32>(&device, &config, source, status),
        cpal::SampleFormat::F64 => capture::<f64>(&device, &config, source, status),
        other => anyhow::bail!("Unsupported input format {other:?}"),
    }?;
    stream.play()?;
    Ok(stream)
}

struct Request {
    source: Source,
    status: Arc<AtomicU8>,
}
struct Worker {
    tx: mpsc::Sender<Option<Request>>,
    join: JoinHandle<()>,
}
impl Worker {
    fn new() -> std::io::Result<Self> {
        let (tx, rx) = mpsc::channel::<Option<Request>>();
        let join = thread::Builder::new()
            .name("radio-input".into())
            .spawn(move || {
                let mut stream: Option<(cpal::Stream, Source)> = None;
                loop {
                    // Invalidation by the socket thread also closes the
                    // device when rendering is stalled or minimized.
                    let request = if let Some((_, lease)) = &stream {
                        match rx.recv_timeout(std::time::Duration::from_millis(25)) {
                            Ok(request) => request,
                            Err(mpsc::RecvTimeoutError::Timeout) if lease.active() => continue,
                            Err(mpsc::RecvTimeoutError::Timeout) => None,
                            Err(mpsc::RecvTimeoutError::Disconnected) => break,
                        }
                    } else if let Ok(request) = rx.recv() {
                        request
                    } else {
                        break;
                    };
                    drop(stream.take());
                    let Some(r) = request else {
                        continue;
                    };
                    if !r.source.active() {
                        continue;
                    }
                    match open(r.source.clone(), r.status.clone()) {
                        Ok(s) => {
                            stream = Some((s, r.source));
                            let _ = r.status.compare_exchange(
                                OPENING,
                                TALKING,
                                Ordering::AcqRel,
                                Ordering::Acquire,
                            );
                        }
                        Err(e) => {
                            tracing::warn!("microphone unavailable: {e:#}");
                            r.status.store(FAILED, Ordering::Release);
                        }
                    }
                }
            })?;
        Ok(Self { tx, join })
    }
}

#[derive(Default)]
pub struct Microphone {
    worker: Option<Worker>,
    key: Option<(Source, Arc<AtomicU8>)>,
}
impl Microphone {
    pub fn held(&self) -> bool {
        self.key.as_ref().is_some_and(|(source, _)| source.active())
    }
    pub fn transmitting(&self) -> bool {
        self.key
            .as_ref()
            .is_some_and(|(source, s)| source.active() && s.load(Ordering::Acquire) == TALKING)
    }
    pub fn failed(&self) -> bool {
        self.key
            .as_ref()
            .is_some_and(|(source, s)| source.active() && s.load(Ordering::Acquire) == FAILED)
    }
    pub fn press(&mut self, source: Source) -> Result<()> {
        self.release();
        ensure!(source.active(), "Radio source expired");
        if self.worker.is_none() {
            self.worker = Some(Worker::new()?);
        }
        let status = Arc::new(AtomicU8::new(OPENING));

        self.worker
            .as_ref()
            .unwrap()
            .tx
            .send(Some(Request {
                source: source.clone(),
                status: status.clone(),
            }))
            .map_err(|_| anyhow::anyhow!("Microphone thread stopped"))?;
        self.key = Some((source, status));
        Ok(())
    }
    pub fn release(&mut self) {
        if let Some((source, _)) = self.key.take() {
            source.revoke();
            if let Some(w) = &self.worker {
                let _ = w.tx.send(None);
            }
        }
    }
}
impl Drop for Microphone {
    fn drop(&mut self) {
        self.release();
        if let Some(w) = self.worker.take() {
            drop(w.tx);
            let _ = w.join.join();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn resampling_and_push_to_talk_without_a_device() {
        for hz in [8000, 16000, 44100, 48000, 96000] {
            let (key, queue) = tide_voice::uplink();
            let source = key.open();
            let mut converter = Convert::new(hz);
            let raw: Vec<f32> = (0..hz / 25)
                .flat_map(|i| {
                    let v = (std::f32::consts::TAU * 440. * i as f32 / hz as f32).sin();
                    [v, 0.]
                })
                .collect();
            for piece in raw.chunks(106) {
                converter.write(piece, 2, &source);
            }
            let voice: Vec<_> = queue.frames().flat_map(|p| p.decode().unwrap()).collect();
            assert_eq!(voice.len(), SAMPLES * 2);
            let peak = voice.iter().map(|s| s.unsigned_abs()).max().unwrap();
            assert!((13000..20000).contains(&peak), "{hz}: {peak}");
            key.close();
            converter.write(&raw, 2, &source);
            assert_eq!(queue.frames().count(), 0);
        }
    }
}
