//! The receiver is a presentation of the authoritative use channel. A replay
//! seek, cancellation or operator change needs no local timer or completion RPC.
use crate::content::{Assets, animated};
use bw_modes::{Phase, Status};
use glam::{Mat4, Quat, Vec3};
use std::sync::Arc;
use tide_animation::{Goal, Pose, Rig, Sample};
use tide_renderer::{Draw, Scene};

#[derive(Clone, Copy)]
pub struct Link(Sample<'static>);

impl Link {
    pub fn active(status: Status, player: u8) -> Option<Self> {
        if status.actor != Some(player) || !status.progress.is_finite() {
            return None;
        }
        let clip = match status.phase {
            Phase::Live => "Pair",
            Phase::Armed => "Reset",
            _ => return None,
        };
        Some(Self(Sample::once(clip, 3. * status.progress.clamp(0., 1.))))
    }
    pub fn first(self, scene: &mut Scene<'static>, assets: &Assets) {
        let camera = scene.camera;
        let rot = camera.look.rotation();
        // Keep the screen readable at different vertical FOVs, without
        // changing the scene projection or the player's simulated aim.
        let scale = (0.71 / (camera.fov_y * 0.5).tan()).clamp(0.75, 1.65);
        let anchor = Vec3::new(0., -0.139, -0.46 * scale);
        let matrix = Mat4::from_rotation_translation(
            rot * Quat::from_rotation_x(-0.295),
            camera.eye + rot * anchor,
        );
        scene
            .draws
            .push(Draw::new(assets.link[0], matrix).animation(self.0).first());
    }
    pub(crate) fn place<'a>(
        self,
        rig: &Rig,
        slot: &'a mut Option<Arc<Pose>>,
        body: &Rig,
        suit: &mut Pose,
        base: Mat4,
    ) -> (Mat4, &'a Arc<Pose>) {
        let chest = body
            .node("Chest")
            .map(|joint| suit.world[joint].w_axis.y - base.w_axis.y)
            .unwrap_or(1.223);
        let transform = base
            * Mat4::from_rotation_translation(
                Quat::from_rotation_x(-0.48),
                Vec3::new(0., chest + 0.038, -0.409),
            );
        let panel = animated(slot, rig, self.0.into(), transform);
        for (hand, socket, sign) in [
            ("Hand.L", "Socket.Left", -1.),
            ("Hand.R", "Socket.Right", 1.),
        ] {
            if let (Some(chain), Some(contact)) = (body.chain(hand), rig.node(socket)) {
                let target = panel.world[contact].w_axis.truncate();
                suit.solve(
                    body,
                    base,
                    chain,
                    Goal {
                        position: target,
                        pole: base.transform_vector3(Vec3::new(0.54 * sign, -1., 0.25)),
                        orientation: None,
                        weight: 1.,
                    },
                );
            }
        }
        (transform, panel)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use tide_assets::Model;

    fn load(name: &str) -> Rig {
        Model::load(format!("../../assets/models/{name}.glb"))
            .unwrap()
            .rig
    }

    #[test]
    fn only_the_announced_actor_uses_a_panel() {
        let mut s = Status {
            phase: Phase::Live,
            actor: Some(4),
            progress: 0.58,
            ..Status::default()
        };
        let sample = Link::active(s, 4).unwrap().0;
        assert_eq!(sample.name, "Pair");
        assert!((sample.seconds - 1.74).abs() < 1e-5);
        assert!(Link::active(s, 3).is_none());
        s.phase = Phase::Armed;
        assert_eq!(Link::active(s, 4).unwrap().0.name, "Reset");
        s.actor = None;
        assert!(Link::active(s, 4).is_none());
        s.actor = Some(4);
        s.phase = Phase::End;
        assert!(Link::active(s, 4).is_none());
    }

    #[test]
    fn every_grip_stays_within_reach_for_both_states_and_lods() {
        let panel = load("link_world");
        let mut slot = None;
        for path in ["sounder", "sounder_lod", "cinder", "cinder_lod"] {
            let rig = load(path);
            let mut pose = rig.rest_pose();
            let base = Mat4::from_rotation_translation(
                Quat::from_rotation_y(-1.31),
                Vec3::new(3., 1.26, -8.),
            );
            let mut worst = 0_f32;
            for action in ["Pair", "Reset"] {
                for stance in ["Idle", "Crouch"] {
                    for f in 0..=90 {
                        let t = f as f32 / 30.;
                        pose.evaluate(&rig, Sample::repeat(stance, t).into(), base);
                        let link = Link(Sample::once(action, t));
                        let (_, console) = link.place(&panel, &mut slot, &rig, &mut pose, base);
                        for (hand, grip) in [("Hand.R", "Socket.Right"), ("Hand.L", "Socket.Left")]
                        {
                            let a = pose.world[rig.node(hand).unwrap()].w_axis.truncate();
                            let b = console.world[panel.node(grip).unwrap()].w_axis.truncate();
                            assert!(a.is_finite() && b.is_finite());
                            worst = worst.max(a.distance(b));
                        }
                    }
                }
            }
            assert!(worst < 0.006, "{path} grip distance {worst} m");
        }
    }

    #[test]
    fn first_person_and_world_display_the_same_progress_after_a_seek() {
        let hands = load("link");
        let prop = load("link_world");
        let mut fp = hands.rest_pose();
        let mut tp = prop.rest_pose();
        for clip in ["Pair", "Reset"] {
            assert!((hands.clip(clip).unwrap().duration - 3.).abs() < 0.0001);
            for f in [84, 3, 44, 18, 22, 10, 29, 81] {
                let action = Sample::once(clip, f as f32 / 30.);
                fp.evaluate(&hands, action.into(), Mat4::IDENTITY);
                tp.evaluate(&prop, action.into(), Mat4::IDENTITY);
                for name in [
                    "Socket.Left",
                    "Socket.Right",
                    "Sweep",
                    "Acknowledge.L",
                    "Acknowledge.R",
                    "Pair.05",
                    "Reset.08",
                ] {
                    let a = fp.world[hands.node(name).unwrap()];
                    let b = tp.world[prop.node(name).unwrap()];
                    assert!(a.abs_diff_eq(b, 0.001), "{clip} at {f} on {name}");
                }
                let inverse = fp.world[hands.node("Console").unwrap()].inverse();
                for label in ["Pair", "Reset"] {
                    let count = (0..12)
                        .filter(|i| {
                            let bar = fp.world[hands.node(&format!("{label}.{i:02}")).unwrap()];
                            (inverse * bar).w_axis.z > 0.0264
                        })
                        .count();
                    if clip != label || f == 3 {
                        assert_eq!(count, 0, "{label} lit at {f} on {clip}");
                    } else if f >= 81 {
                        assert_eq!(count, 12);
                    } else if f == 44 {
                        assert!((5..=7).contains(&count));
                    }
                }
            }
        }
    }
}
