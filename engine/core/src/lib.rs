//! Fixed-rate simulation clock and a right-handed, Y-up first-person camera.
pub mod jobs;
use glam::{Mat4, Quat, Vec3};
use serde::{Deserialize, Serialize};
#[derive(Debug, Clone, Copy, Default, Serialize, Deserialize)]
pub struct Look {
    pub yaw: f32,
    pub pitch: f32,
}
impl Look {
    pub fn rotation(self) -> Quat {
        Quat::from_rotation_y(-self.yaw) * Quat::from_rotation_x(self.pitch)
    }
    pub fn forward(self) -> Vec3 {
        self.rotation() * Vec3::NEG_Z
    }
    pub fn aim(d: Vec3) -> Self {
        Self {
            yaw: d.x.atan2(-d.z),
            pitch: d.y.atan2(d.x.hypot(d.z)),
        }
    }
    pub fn clamp(&mut self) {
        self.yaw = (self.yaw + std::f32::consts::PI).rem_euclid(std::f32::consts::TAU)
            - std::f32::consts::PI;
        self.pitch = self.pitch.clamp(-1.54, 1.54);
    }
    pub fn valid(self) -> bool {
        self.pitch.abs() <= 1.55 && self.yaw.abs() <= 3.15
    }
}
#[derive(Clone, Copy, Debug)]
pub struct Camera {
    pub eye: Vec3,
    pub look: Look,
    pub fov_y: f32,
}
impl Camera {
    pub fn view(self) -> Mat4 {
        Mat4::from_rotation_translation(self.look.rotation(), self.eye).inverse()
    }
    pub fn vp(self, aspect: f32) -> Mat4 {
        Mat4::perspective_rh(self.fov_y, aspect, 0.045, 410.) * self.view()
    }
}
pub struct Clock {
    pub dt: f64,
    remaining: f64,
}
impl Clock {
    pub fn new(hz: u16) -> Self {
        assert!(hz > 0);
        Self {
            dt: 1. / hz as f64,
            remaining: 0.,
        }
    }
    pub fn advance(&mut self, seconds: f64) -> usize {
        self.remaining += seconds.clamp(0., 0.25);
        let steps = (self.remaining / self.dt).floor();
        self.remaining -= steps * self.dt;
        steps as usize
    }
    pub fn fraction(&self) -> f32 {
        (self.remaining / self.dt) as f32
    }
}
pub fn asset_dir() -> std::path::PathBuf {
    if let Some(path) = std::env::var_os("BREAKWATER_ASSETS") {
        return path.into();
    }
    if let Some(p) = std::env::current_exe()
        .ok()
        .and_then(|p| p.parent().map(|p| p.join("assets")))
        .filter(|p| p.is_dir())
    {
        return p;
    }
    "assets".into()
}
pub fn atomic_save<T: Serialize>(file: &std::path::Path, data: &T) -> anyhow::Result<()> {
    if let Some(parent) = file.parent() {
        std::fs::create_dir_all(parent)?
    }
    let temp = file.with_extension("tmp");
    std::fs::write(&temp, serde_json::to_vec_pretty(data)?)?;
    std::fs::rename(temp, file)?;
    Ok(())
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn variable_render_rate() {
        let mut c = Clock::new(128);
        let count: usize = (0..240).map(|_| c.advance(1. / 240.)).sum();
        assert!(count == 128 || count == 127 && c.fraction() > 0.999)
    }
    #[test]
    fn round_trip() {
        let d = Vec3::new(1., 0.1, -3.).normalize();
        assert!(d.distance(Look::aim(d).forward()) < 0.00001)
    }
}
