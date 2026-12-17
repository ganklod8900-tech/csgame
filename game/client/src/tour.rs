//! Deterministic cuts for renderer regression tests. Each dolly runs for 180 frames.
use glam::Vec3;
use tide_core::{Camera, Look};
struct Cut {
    from: [f32; 3],
    to: [f32; 3],
    at: [f32; 3],
}
const SHOTS: &[Cut] = &[
    Cut {
        from: [-1.4, 1.62, 27.],
        to: [1.5, 1.62, 20.],
        at: [0., 1.9, 4.],
    },
    Cut {
        from: [-22., 1.75, 14.],
        to: [-22.7, 2.9, 1.],
        at: [-21., 2.4, -8.],
    },
    Cut {
        from: [25.6, 2.75, -16.5],
        to: [19.2, 2.2, -10.9],
        at: [22., 1.8, -3.],
    },
    Cut {
        from: [1.4, 1.62, -19.],
        to: [3.8, 1.62, -9.],
        at: [-1.5, 2., 0.],
    },
    Cut {
        from: [-34., 8., -14.],
        to: [-26., 11., 13.],
        at: [-11., 3., 0.],
    },
    Cut {
        from: [9., 30., 25.],
        to: [-13., 29., 21.],
        at: [-1., 1., -3.],
    },
    Cut {
        from: [-5.8, 1.35, -3.8],
        to: [-8., 1.55, 3.9],
        at: [-15., 1.6, 0.],
    },
    Cut {
        from: [-2., 1.54, 1.7],
        to: [3.5, 1.54, -2.5],
        at: [0., 4.4, -26.],
    },
];
pub fn sample(frame: u32) -> Camera {
    let shot = &SHOTS[(frame as usize / 180) % SHOTS.len()];
    let t = (frame % 180) as f32 / 179.;
    let eye = Vec3::from(shot.from).lerp(shot.to.into(), t);
    Camera {
        eye,
        look: Look::aim(Vec3::from(shot.at) - eye),
        fov_y: 68f32.to_radians(),
    }
}
#[test]
fn no_singular_views() {
    for frame in 0..SHOTS.len() as u32 * 180 {
        let cam = sample(frame);
        assert!(cam.look.valid() && cam.vp(16. / 9.).inverse().is_finite());
    }
}
