//! Analytic two-link chains for arm and leg contacts. Solves in world space,
//! then converts the rotations back to the local glTF hierarchy.
use super::{Pose, Rig, elbow};
use glam::{Mat4, Quat, Vec3};
#[derive(Clone, Copy, Debug)]
pub struct Chain {
    pub upper: usize,
    pub middle: usize,
    pub end: usize,
}
impl Rig {
    pub fn chain(&self, tip: &str) -> Option<Chain> {
        let end = self.node(tip)?;
        let middle = self.nodes[end].parent?;
        let upper = self.nodes[middle].parent?;
        Some(Chain { upper, middle, end })
    }
}
#[derive(Clone, Copy)]
pub struct Goal {
    pub position: Vec3,
    /// World-space bend direction, relative to the first joint.
    pub pole: Vec3,
    pub orientation: Option<Quat>,
    pub weight: f32,
}
fn rotation(m: Mat4) -> Quat {
    m.to_scale_rotation_translation().1.normalize()
}
impl Pose {
    pub fn turn(&mut self, rig: &Rig, root: Mat4, id: usize, delta: Quat) {
        let basis = rotation(self.world[id]);
        let local = &mut self.local[id].rotation;
        *local = (*local * basis.conjugate() * delta * basis).normalize();
        self.propagate(rig, root);
    }
    /// Applies a reachable contact and returns the residual distance to the requested point.
    pub fn solve(&mut self, rig: &Rig, root: Mat4, c: Chain, g: Goal) -> Option<f32> {
        let Chain { upper, middle, end } = c;
        if !g.position.is_finite()
            || !g.pole.is_finite()
            || !g.weight.is_finite()
            || rig.nodes.get(end)?.parent != Some(middle)
            || rig.nodes.get(middle)?.parent != Some(upper)
            || self.world.len() != rig.nodes.len()
            || g.orientation.is_some_and(|q| !q.is_normalized())
        {
            return None;
        }
        let [a, b, d] = [upper, middle, end].map(|i| self.world[i].w_axis.truncate());
        let weight = g.weight.clamp(0., 1.);
        if weight == 0. {
            return Some(d.distance(g.position));
        }
        let ab = b.distance(a);
        let bd = d.distance(b);
        if ab.min(bd) < 0.0001 {
            return None;
        }
        let desired = g.position - a;
        let axis = desired
            .try_normalize()
            .or_else(|| (d - a).try_normalize())
            .unwrap_or(Vec3::NEG_Z);
        let target = a + axis * desired.length().clamp((ab - bd).abs() + 1e-5, ab + bd);
        let bend = elbow(a, target, g.pole, ab, bd);
        let hand = rotation(self.world[end]);
        let before = [upper, middle, end].map(|i| self.local[i].rotation);
        self.turn(
            rig,
            root,
            upper,
            Quat::from_rotation_arc((b - a).normalize(), (bend - a).normalize()),
        );
        let forearm = self.world[end].w_axis.truncate() - self.world[middle].w_axis.truncate();
        self.turn(
            rig,
            root,
            middle,
            Quat::from_rotation_arc(forearm.normalize(), (target - bend).normalize()),
        );
        let correction = g.orientation.unwrap_or(hand) * rotation(self.world[end]).conjugate();
        self.turn(rig, root, end, correction);
        if weight < 1. {
            for (id, initial) in [upper, middle, end].into_iter().zip(before) {
                self.local[id].rotation =
                    initial.slerp(self.local[id].rotation, weight).normalize();
            }
            self.propagate(rig, root);
        }
        Some(self.world[end].w_axis.truncate().distance(g.position))
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Local, Node};
    fn arm() -> Rig {
        let nodes = ["Shoulder", "Elbow", "Wrist"]
            .into_iter()
            .enumerate()
            .map(|(i, name)| Node {
                name: name.into(),
                parent: i.checked_sub(1),
                rest: Local {
                    translation: if i == 0 { Vec3::ZERO } else { Vec3::X },
                    rotation: Quat::IDENTITY,
                    scale: Vec3::ONE,
                },
            })
            .collect();
        Rig {
            nodes,
            clips: vec![],
            order: vec![0, 1, 2],
            bindings: vec![],
        }
    }
    #[test]
    fn grip_tracks_a_rotated_rig_without_stretching() {
        let rig = arm();
        let mut pose = rig.rest_pose();
        let root =
            Mat4::from_rotation_translation(Quat::from_rotation_y(1.7), Vec3::new(1., 3., -2.));
        let c = rig.chain("Wrist").unwrap();
        for reach in [1.2, 0., 8.] {
            pose.propagate(&rig, root);
            let goal = Goal {
                position: root.transform_point3(Vec3::Z * reach),
                pole: Vec3::NEG_Y,
                orientation: Some(Quat::from_rotation_x(0.49)),
                weight: 1.,
            };
            let error = pose.solve(&rig, root, c, goal).unwrap();
            assert!((error - (reach - 2.).max(0.)).abs() < 0.0001);
            for i in 1..=2 {
                assert!(
                    (pose.world[i].w_axis.distance(pose.world[i - 1].w_axis) - 1.).abs() < 0.0001
                );
            }
            assert!(rotation(pose.world[2]).dot(goal.orientation.unwrap()).abs() > 0.99999);
        }
    }
}
