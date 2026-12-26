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
const MOUNTAIN: &[Cut] = &[
    Cut {
        from: [-24.4, 1.64, 2.7],
        to: [-21.3, 1.72, 4.8],
        at: [-16., 2.18, -0.68],
    },
    Cut {
        from: [-12.42, 1.83, -19.6],
        to: [-4.43, 2.5, -20.25],
        at: [4.3, 2.94, -20.5],
    },
    Cut {
        from: [-9.58, 1.82, 18.66],
        to: [-3.9, 2., 17.87],
        at: [5., 2.25, 20.29],
    },
    Cut {
        from: [6.52, 3.22, -17.57],
        to: [2.83, 3.21, -15.8],
        at: [-7.36, 6.3, -26.75],
    },
    Cut {
        from: [-37., 21., -39.],
        to: [-23., 10., -32.],
        at: [1., 3., -12.],
    },
    Cut {
        from: [24., 50., 31.],
        to: [-23., 53., 47.],
        at: [0., 0., 0.],
    },
    Cut {
        from: [-7., 1.64, -4.98],
        to: [0.1, 1.68, -6.5],
        at: [6., 2.69, -3.48],
    },
    Cut {
        from: [17., 3., 26.7],
        to: [13., 8.66, 31.8],
        at: [-18., 8., 37.],
    },
];
pub fn sample(venue: bw_shared::Venue, frame: u32) -> Camera {
    let shots = match venue {
        bw_shared::Venue::Caldera => SHOTS,
        bw_shared::Venue::Fjell => MOUNTAIN,
    };
    let shot = &shots[(frame as usize / 180) % shots.len()];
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
    for venue in bw_shared::Venue::ALL {
        for frame in 0..SHOTS.len().max(MOUNTAIN.len()) as u32 * 180 {
            let cam = sample(venue, frame);
            assert!(cam.look.valid() && cam.vp(16. / 9.).inverse().is_finite());
        }
    }
}
