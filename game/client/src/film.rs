//! Bounded-memory export of a local replay. Each submitted video frame
//! consumes exactly RATE/fps audio samples before the next simulation step.
use anyhow::{Context, Result, ensure};
use std::{
    fs::{self, File},
    io::{BufWriter, Write},
    path::{Path, PathBuf},
    process::{Child, Command, Stdio},
    time::{SystemTime, UNIX_EPOCH},
};
use tide_audio::{Offline, RATE};
use tide_renderer::Readback;

pub struct Film {
    output: PathBuf,
    work: Work,
    child: Option<Child>,
    audio: Option<BufWriter<File>>,
    sink: Offline,
    samples: Vec<[f32; 2]>,
    pcm: Vec<u8>,
    rgba: Vec<u8>,
    size: (u32, u32),
    frames: u32,
    fps: u32,
    master: bool,
}

// Every intermediate path belongs to this invocation. Do not follow named
// directories or overwrite a user's movie on cancellation or encoder failure.
struct Work(PathBuf);
impl Drop for Work {
    fn drop(&mut self) {
        for name in ["picture.mp4", "sound.raw", "mix.mp4", "mix.mov"] {
            let _ = fs::remove_file(self.0.join(name));
        }
        let _ = fs::remove_dir(&self.0);
    }
}
fn encoder() -> Command {
    let mut cmd =
        Command::new(std::env::var_os("BREAKWATER_FFMPEG").unwrap_or_else(|| "ffmpeg".into()));
    cmd.args(["-hide_banner", "-nostdin", "-v", "error", "-n"]);
    cmd
}
pub fn validate(path: &Path, size: (u32, u32), fps: u32, frames: u32) -> Result<()> {
    ensure!(
        path.extension()
            .is_some_and(|e| e.eq_ignore_ascii_case("mp4") || e.eq_ignore_ascii_case("mov")),
        "--movie requires an .mp4 or .mov file"
    );
    ensure!(
        !path.try_exists()?,
        "Movie already exists: {}",
        path.display()
    );
    ensure!(
        matches!(fps, 24 | 25 | 30 | 48 | 50 | 60),
        "--fps must be 24, 25, 30, 48, 50 or 60"
    );
    ensure!(
        size.0.is_multiple_of(2) && size.1.is_multiple_of(2),
        "Both dimensions must be even for H.264 4:2:0"
    );
    ensure!(frames > 0, "--movie requires a positive --frames count");
    Ok(())
}
impl Film {
    pub fn begin(path: &Path, size: (u32, u32), fps: u32, sink: Offline) -> Result<Self> {
        let output = std::path::absolute(path)?;
        let parent = output.parent().context("Invalid video path")?;
        fs::create_dir_all(parent)?;
        let serial = SystemTime::now().duration_since(UNIX_EPOCH)?.as_nanos();
        let folder = parent.join(format!(".tide-film-{}-{serial}", std::process::id()));
        fs::create_dir(&folder)?;
        let work = Work(folder);
        let audio = BufWriter::new(File::create_new(work.0.join("sound.raw"))?);
        let master = output
            .extension()
            .is_some_and(|e| e.eq_ignore_ascii_case("mov"));
        // Adjacent edit masters may have different GOP lengths, even a
        // single frame. Keep decode and presentation timestamps identical
        // at every cut so stream-copy concatenation retains a constant rate.
        let ordering: &[&str] = if master { &["-bf", "0"] } else { &[] };
        let child = encoder()
            .args([
                "-f",
                "rawvideo",
                "-pix_fmt",
                "rgba",
                "-s:v",
                &format!("{}x{}", size.0, size.1),
                "-r",
                &fps.to_string(),
                "-i",
                "pipe:0",
                "-an",
                "-c:v",
                "libx264",
                "-threads",
                "2",
                "-preset",
                "fast",
                "-crf",
                "17",
                // Specify the RGB-to-video conversion even below HD so
                // players can recover the intended colours at every size.
                "-vf",
                "scale=iw:ih:out_color_matrix=bt709:out_range=tv,format=yuv420p",
                "-colorspace",
                "bt709",
                "-color_primaries",
                "bt709",
                "-color_trc",
                "bt709",
                "-color_range",
                "tv",
            ])
            .args(ordering)
            .arg(work.0.join("picture.mp4"))
            .stdin(Stdio::piped())
            .spawn()
            .context("Install FFmpeg with libx264 or set BREAKWATER_FFMPEG for --movie")?;
        let count = (RATE / fps) as usize;
        Ok(Self {
            output,
            work,
            child: Some(child),
            audio: Some(audio),
            sink,
            samples: vec![[0.; 2]; count],
            pcm: Vec::with_capacity(count * 8),
            rgba: vec![],
            size,
            frames: 0,
            fps,
            master,
        })
    }
    pub fn target(&mut self) -> Readback<'_> {
        Readback::Rgba {
            pixels: &mut self.rgba,
            size: self.size,
        }
    }
    pub fn submit(&mut self) -> Result<()> {
        ensure!(
            self.rgba.len() == self.size.0 as usize * self.size.1 as usize * 4,
            "Incomplete video frame"
        );
        self.child
            .as_mut()
            .and_then(|child| child.stdin.as_mut())
            .context("Video encoder already closed")?
            .write_all(&self.rgba)
            .context("FFmpeg could not encode replay frames")?;
        self.sink.fill(&mut self.samples);
        self.pcm.clear();
        for channel in self.samples.as_flattened() {
            self.pcm.extend_from_slice(&channel.to_le_bytes());
        }
        self.audio
            .as_mut()
            .context("Audio track already closed")?
            .write_all(&self.pcm)?;
        self.frames += 1;
        if self.frames.is_multiple_of(self.fps) {
            tracing::info!(
                frames = self.frames,
                seconds = self.frames / self.fps,
                "exported replay"
            );
        }
        Ok(())
    }
    pub fn finish(mut self, expected: u32) -> Result<()> {
        ensure!(
            expected == self.frames,
            "Export ended before the selected frame count"
        );
        let mut writer = self.audio.take().context("No audio track")?;
        writer.flush()?;
        drop(writer);
        let child = self.child.as_mut().context("No video process")?;
        drop(child.stdin.take());
        let status = child.wait()?;
        self.child = None;
        ensure!(
            status.success(),
            "FFmpeg video process exited with {status}"
        );
        // An edit master has sample-exact sound without AAC encoder
        // priming. Repeated cuts can then be combined without padding.
        let master = self.master;
        let completed = self.work.0.join(if master { "mix.mov" } else { "mix.mp4" });
        let audio: &[&str] = if master {
            &["-c:a", "pcm_f32le"]
        } else {
            // Leave headroom for AAC overshoot on simultaneous shots. Compensate
            // limiter look-ahead so the first shot keeps its original timestamp.
            &[
                "-af",
                "volume=-1.5dB,alimiter=limit=0.59:attack=5:release=65:level=false:latency=true",
                "-c:a",
                "aac",
                "-b:a",
                "192k",
            ]
        };
        let mux = encoder()
            .arg("-i")
            .arg(self.work.0.join("picture.mp4"))
            .args(["-f", "f32le", "-ar", &RATE.to_string(), "-ac", "2", "-i"])
            .arg(self.work.0.join("sound.raw"))
            .args(["-map", "0:v:0", "-map", "1:a:0", "-c:v", "copy"])
            .args(audio)
            .args([
                // FFmpeg 7 may discard primaries and transfer on the raw
                // input path. Stamp the matching VUI on the final bitstream.
                "-bsf:v",
                "h264_metadata=colour_primaries=1:transfer_characteristics=1:matrix_coefficients=1",
                "-movie_timescale",
                "48000",
                "-movflags",
                "+faststart",
            ])
            .arg(&completed)
            .status()?;
        ensure!(mux.success(), "FFmpeg audio mux exited with {mux}");
        // Publish only a file which was completely encoded. Use create_new on
        // filesystems without hard links (e.g. an external exFAT drive).
        if let Err(err) = fs::hard_link(&completed, &self.output) {
            if err.kind() == std::io::ErrorKind::AlreadyExists {
                return Err(err.into());
            }
            let mut input = File::open(&completed)?;
            let mut out = File::create_new(&self.output)?;
            if let Err(err) = std::io::copy(&mut input, &mut out).and_then(|_| out.flush()) {
                drop(out);
                let _ = fs::remove_file(&self.output);
                return Err(err.into());
            }
        }
        tracing::info!(file=%self.output.display(),frames=self.frames,fps=self.fps,samples=u64::from(self.frames)*u64::from(RATE/self.fps),"movie ready");
        Ok(())
    }
}
impl Drop for Film {
    fn drop(&mut self) {
        self.audio.take();
        if let Some(child) = &mut self.child {
            drop(child.stdin.take());
            let _ = child.kill();
            let _ = child.wait();
        }
    }
}
#[test]
fn validates_timing_and_protects_existing_files() {
    let path = std::env::temp_dir().join(format!("tide-test-{}.mp4", std::process::id()));
    for fps in [24, 25, 30, 48, 50, 60] {
        assert!(validate(&path, (1280, 720), fps, 100).is_ok());
        assert_eq!(RATE % fps, 0);
    }
    assert!(validate(&path.with_extension("mov"), (1280, 720), 30, 100).is_ok());
    assert!(validate(&path.with_extension("mkv"), (1280, 720), 30, 100).is_err());
    assert!(validate(&path, (1281, 720), 30, 100).is_err());
    assert!(validate(&path, (1280, 720), 29, 100).is_err());
    assert!(validate(&path, (1280, 720), 30, 0).is_err());
    let file = File::create_new(&path).unwrap();
    assert!(validate(&path, (1280, 720), 30, 100).is_err());
    drop(file);
    fs::remove_file(&path).unwrap();
}
