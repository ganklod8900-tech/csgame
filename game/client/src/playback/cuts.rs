//! A shot list references presentation times from one trusted local replay.
//! Clock, camera and POV can change at a cut, but the encoder never restarts.
use super::{Lens, Pose, capture::Capture};
use anyhow::{Context, Result, ensure};
use serde::Deserialize;
use std::{
    collections::VecDeque,
    fs::File,
    io::{BufReader, Read},
    path::Path,
};

#[derive(Deserialize, Clone, Copy)]
#[serde(deny_unknown_fields)]
pub struct Cut {
    pub seek: f32,
    pub frames: u32,
    #[serde(default)]
    pub camera: Lens,
    pub pov: Option<usize>,
    pub pose: Option<Pose>,
    pub to_pose: Option<Pose>,
    #[serde(default)]
    pub clean: bool,
}

pub struct Sequence {
    cuts: Vec<Cut>,
    pub frames: u32,
}

impl Sequence {
    pub fn load(path: &Path) -> Result<Self> {
        let mut bytes = Vec::new();
        BufReader::new(File::open(path)?)
            .take(262145)
            .read_to_end(&mut bytes)?;
        ensure!(bytes.len() <= 262144, "Shot list exceeds 256 KiB");
        Self::parse(&bytes).with_context(|| format!("Invalid shot list: {}", path.display()))
    }
    fn parse(bytes: &[u8]) -> Result<Self> {
        let cuts: Vec<Cut> = serde_json::from_slice(bytes)?;
        ensure!((1..=1024).contains(&cuts.len()), "Supply 1 to 1024 shots");
        let mut frames = 0_u32;
        for (i, shot) in cuts.iter().enumerate() {
            let n = i + 1;
            ensure!(
                shot.seek.is_finite() && shot.seek >= 0. && shot.frames > 0,
                "Invalid timing in shot {n}"
            );
            ensure!(
                shot.pov.is_none_or(|slot| (1..=10).contains(&slot)),
                "Invalid POV in shot {n}"
            );
            ensure!(
                shot.pose.is_none() || shot.camera == Lens::Free,
                "Shot {n} needs a free camera"
            );
            ensure!(
                shot.to_pose.is_none() || (shot.pose.is_some() && shot.frames >= 2),
                "Shot {n} needs a start pose and two or more frames"
            );
            frames = frames.checked_add(shot.frames).context("Too many frames")?;
        }
        Ok(Self { cuts, frames })
    }
}

pub struct Queue(VecDeque<(Cut, Capture)>);
impl Queue {
    pub fn new(args: &crate::Args, end: f32) -> Result<Self> {
        let one = [Cut {
            seek: args.seek.unwrap_or(0.),
            frames: args.frames,
            camera: args.lens.unwrap_or_default(),
            pov: args.pov,
            pose: args.pose,
            to_pose: args.to_pose,
            clean: args.clean,
        }];
        let cuts = args
            .sequence
            .as_ref()
            .map_or(one.as_slice(), |list| list.cuts.as_slice());
        let mut queue = VecDeque::with_capacity(cuts.len());
        for (i, shot) in cuts.iter().copied().enumerate() {
            let capture = Capture::new(
                shot.seek,
                end,
                shot.frames,
                args.rate(),
                shot.pose.zip(shot.to_pose),
            )
            .with_context(|| format!("Shot {}", i + 1))?;
            queue.push_back((shot, capture));
        }
        Ok(Self(queue))
    }
    pub fn next(&mut self) -> Result<(Option<Cut>, f32, f32, Option<tide_core::Camera>)> {
        let (shot, capture) = self.0.front_mut().context("All shots have been rendered")?;
        let begin = capture.first().then_some(*shot);
        let (time, dt, camera) = capture.next();
        if capture.finished() {
            self.0.pop_front();
        }
        Ok((begin, time, dt, camera))
    }
}
#[test]
fn cuts_seek_backward_without_losing_a_frame_and_validate_all_ranges_first() {
    let data=br#"[{"seek":6,"frames":2,"pov":3},{"seek":1,"frames":1,"camera":"map"},{"seek":3,"frames":2,"camera":"free","pose":[0,8,0,150,-10,56],"to_pose":[-1,9,3,90,-4,44],"clean":true}]"#;
    let list = Sequence::parse(data).unwrap();
    assert_eq!(list.frames, 5);
    let args = crate::Args {
        sequence: Some(list),
        fps: Some(25),
        ..Default::default()
    };
    assert!(Queue::new(&args, 6.).is_err());
    let mut play = Queue::new(&args, 7.).unwrap();
    for (i, t) in [6., 6.04, 1., 3., 3.04].into_iter().enumerate() {
        let (cut, time, dt, pose) = play.next().unwrap();
        assert_eq!(cut.is_some(), matches!(i, 0 | 2 | 3));
        assert_eq!(time, t);
        assert_eq!(dt == 0., cut.is_some());
        assert_eq!(pose.is_some(), i >= 3);
    }
    assert!(play.next().is_err());
    for bad in [
        "[]",
        r#"[{"seek":1,"frames":1,"pov":0}]"#,
        r#"[{"seek":1,"frames":0}]"#,
        r#"[{"seek":-1,"frames":3}]"#,
        r#"[{"seek":1,"frames":1,"camera":"player","pose":[0,6,0,3,3,60]}]"#,
        r#"[{"seek":1,"frames":3,"camra":"free"}]"#,
    ] {
        assert!(Sequence::parse(bad.as_bytes()).is_err());
    }
}

#[test]
fn riptide_uses_valid_cameras_and_contains_both_console_actions() -> Result<()> {
    validate_showcase("riptide", "riptide", bw_shared::Venue::Caldera, 696)
}

#[test]
fn northbound_uses_the_fjell_recording_and_covers_both_console_actions() -> Result<()> {
    validate_showcase("fjell", "northbound", bw_shared::Venue::Fjell, 744)
}

#[cfg(test)]
fn validate_showcase(tape: &str, film: &str, venue: bw_shared::Venue, frames: u32) -> Result<()> {
    use bw_shared::{
        Level,
        replay::{Reader, Timeline},
    };
    let root = Path::new("../../");
    let path = root.join(format!("replays/{tape}.replay"));
    let assets = root.join("assets");
    assert_eq!(Reader::venue(&path, &assets)?, venue);
    let level = Level::load_at(&assets, venue)?;
    let mut timeline = Timeline::open(&path, &level)?;
    let list = Sequence::load(&root.join(format!("replays/{film}.shots.json")))?;
    assert_eq!(list.frames, frames);
    let count = list.frames;
    let args = crate::Args {
        sequence: Some(list),
        fps: Some(24),
        ..Default::default()
    };
    let mut play = Queue::new(&args, timeline.duration())?;
    let mut actions = [false; 2];
    let mut shot = None;
    let mut shots = 0;
    for _ in 0..count {
        let (cut, t, _, pose) = play.next()?;
        if cut.is_some() {
            shot = cut;
            shots += 1;
        }
        let point = shot.unwrap();
        let frame = timeline.frame(t, cut.is_some(), |_| {})?;
        if let Some(pov) = point.pov {
            let actor = &frame.players[pov - 1];
            assert!(actor.bot && !actor.name.is_empty(), "POV {pov} at {t}");
            if point.camera == Lens::Player && frame.status.actor == Some(actor.id) {
                actions[usize::from(frame.status.device.is_some())] = true;
            }
        }
        if let Some(pose) = pose.or(point.pose.map(|p| p.0)) {
            for solid in &level.world.map.solids {
                let near = pose.eye.clamp(solid.min(), solid.max());
                assert!(
                    near.distance(pose.eye) > 0.15,
                    "camera intersects a solid at {t}"
                );
            }
        }
    }
    assert!(play.next().is_err());
    assert_eq!(actions, [true, true]);
    assert!(shots > 4 && count > 240);
    Ok(())
}
