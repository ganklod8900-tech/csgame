//! Positions and times for offline cameras. Use the frame number instead of
//! accumulating dt so arbitrary render stalls cannot affect any timestamp.
use anyhow::{Context, Result, ensure};
use glam::Vec3;
use std::str::FromStr;
use tide_core::{Camera, Look};
#[derive(Clone, Copy, serde::Deserialize)]
#[serde(try_from = "[f32; 6]")]
pub struct Pose(pub Camera);

impl FromStr for Pose {
    type Err = anyhow::Error;
    fn from_str(value: &str) -> Result<Self> {
        let nums = value
            .split(',')
            .map(|x| x.trim().parse::<f32>())
            .collect::<Result<Vec<_>, _>>()?;
        let values: [f32; 6] = nums
            .try_into()
            .ok()
            .context("Pose format: X,Y,Z,YAW,PITCH,FOV (metres, degrees)")?;
        Self::try_from(values)
    }
}
impl TryFrom<[f32; 6]> for Pose {
    type Error = anyhow::Error;
    fn try_from([x, y, z, yaw, pitch, fov]: [f32; 6]) -> Result<Self> {
        ensure!(
            x.abs() <= 70. && z.abs() <= 70. && (0.16..=55.).contains(&y),
            "Camera outside the free flight volume"
        );
        ensure!(
            yaw.abs() <= 360. && pitch.abs() <= 88. && (20.0..=92.0).contains(&fov),
            "Camera angle or FOV out of range"
        );
        let mut look = Look {
            yaw: yaw.to_radians(),
            pitch: pitch.to_radians(),
        };
        look.clamp();
        Ok(Self(Camera {
            eye: Vec3::new(x, y, z),
            look,
            fov_y: fov.to_radians(),
        }))
    }
}
impl Pose {
    fn blend(self, end: Self, s: f32) -> Camera {
        let a = self.0;
        let b = end.0;
        let t = s * s * (3. - 2. * s);
        let mut turn = Look {
            yaw: b.look.yaw - a.look.yaw,
            pitch: 0.,
        };
        turn.clamp();
        let mut look = Look {
            yaw: a.look.yaw + t * turn.yaw,
            pitch: a.look.pitch + t * (b.look.pitch - a.look.pitch),
        };
        look.clamp();
        Camera {
            eye: a.eye.lerp(b.eye, t),
            look,
            fov_y: a.fov_y + t * (b.fov_y - a.fov_y),
        }
    }
}
pub struct Capture {
    start: f64,
    frames: u32,
    rate: u32,
    frame: u32,
    rail: Option<(Pose, Pose)>,
}
impl Capture {
    pub fn first(&self) -> bool {
        self.frame == 0
    }
    pub fn finished(&self) -> bool {
        self.frame == self.frames
    }
    pub fn new(
        start: f32,
        end: f32,
        frames: u32,
        rate: u32,
        rail: Option<(Pose, Pose)>,
    ) -> Result<Self> {
        ensure!(frames > 0 && rate > 0, "Empty time range");
        let start = f64::from(start);
        let last = start + f64::from(frames - 1) / f64::from(rate);
        ensure!(
            last <= f64::from(end) + 0.000001,
            "Requested frame at {last:.4}s exceeds replay duration {end:.4}s"
        );
        Ok(Self {
            start,
            frames,
            rate,
            frame: 0,
            rail,
        })
    }
    pub fn next(&mut self) -> (f32, f32, Option<Camera>) {
        let index = self.frame;
        self.frame += 1;
        let t = (self.start + f64::from(index) / f64::from(self.rate)) as f32;
        let dt = if index == 0 {
            0.
        } else {
            1. / self.rate as f32
        };
        let camera = self
            .rail
            .map(|(a, b)| a.blend(b, index as f32 / (self.frames - 1).max(1) as f32));
        (t, dt, camera)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn shortest_yaw_arc_hits_both_endpoints_and_rejects_invalid_pose() {
        let a = "0,3,0,176,-20,60".parse().unwrap();
        let b = "2,7,0,-176,10,42".parse().unwrap();
        let mut pass = Capture::new(2., 4., 3, 30, Some((a, b))).unwrap();
        let first = pass.next().2.unwrap();
        let mid = pass.next().2.unwrap();
        let end = pass.next().2.unwrap();
        assert_eq!(first.eye, a.0.eye);
        assert_eq!(end.eye, b.0.eye);
        assert!(end.look.forward().distance(b.0.look.forward()) < 0.00001);
        assert_eq!(mid.eye, Vec3::new(1., 5., 0.));
        assert!((mid.look.yaw.abs().to_degrees() - 180.).abs() < 0.0001);
        for value in [
            "NaN,1,1,0,0,55",
            "0,3,0,inf,1,60",
            "0,3,0,0,0",
            "0,-1,0,0,0,60",
            "0,3,0,0,89,60",
            "0,3,0,0,0,220",
        ] {
            assert!(value.parse::<Pose>().is_err());
        }
    }
    #[test]
    fn clock_has_no_accumulated_drift_or_duplicated_tail() {
        assert!(Capture::new(3., 4., 26, 24, None).is_err());
        let mut pass = Capture::new(13.75, 3613.75, 216001, 60, None).unwrap();
        assert_eq!(pass.next().1, 0.);
        for i in 1..=216000 {
            let (time, dt, _) = pass.next();
            assert_eq!(time, (13.75 + f64::from(i) / 60.) as f32);
            assert_eq!(dt, 1. / 60.);
        }
    }
}
