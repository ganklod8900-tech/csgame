//! glTF pose graph with transform tracks, cross-fades and GPU skin palettes.
mod ik;
use anyhow::{Context, Result, bail, ensure};
use glam::{Mat4, Quat, Vec3};
use gltf::animation::{Interpolation, util::ReadOutputs};
pub use ik::{Chain, Goal};
#[derive(Clone, Copy, Debug)]
pub struct Local {
    pub translation: Vec3,
    pub rotation: Quat,
    pub scale: Vec3,
}
impl Local {
    pub fn matrix(self) -> Mat4 {
        Mat4::from_scale_rotation_translation(self.scale, self.rotation, self.translation)
    }
    fn blend(self, rhs: Self, t: f32) -> Self {
        Self {
            translation: self.translation.lerp(rhs.translation, t),
            rotation: self.rotation.slerp(rhs.rotation, t),
            scale: self.scale.lerp(rhs.scale, t),
        }
    }
}
pub struct Node {
    pub name: String,
    pub parent: Option<usize>,
    pub rest: Local,
}
#[derive(serde::Serialize, serde::Deserialize)]
pub enum Values {
    Position(Vec<Vec3>),
    Rotation(Vec<Quat>),
    Scale(Vec<Vec3>),
}
#[derive(serde::Serialize, serde::Deserialize)]
pub struct Track {
    pub node: usize,
    pub times: Vec<f32>,
    pub values: Values,
    pub step: bool,
}
impl Track {
    fn sample(&self, time: f32, locals: &mut [Local]) {
        let max = self.times.len() - 1;
        let a = self
            .times
            .partition_point(|t| *t <= time)
            .saturating_sub(1)
            .min(max);
        let b = (a + 1).min(max);
        let t = if a == b || self.step {
            0.
        } else {
            ((time - self.times[a]) / (self.times[b] - self.times[a])).clamp(0., 1.)
        };
        let dst = &mut locals[self.node];
        match &self.values {
            Values::Position(v) => dst.translation = v[a].lerp(v[b], t),
            Values::Rotation(v) => dst.rotation = v[a].slerp(v[b], t),
            Values::Scale(v) => dst.scale = v[a].lerp(v[b], t),
        }
    }
}
#[derive(serde::Serialize, serde::Deserialize)]
pub struct Clip {
    pub name: String,
    pub start: f32,
    pub duration: f32,
    pub tracks: Vec<Track>,
}
impl Clip {
    fn pose(&self, locals: &mut [Local], sample: Sample<'_>) {
        let t = self.start
            + if sample.looping {
                sample.seconds.rem_euclid(self.duration)
            } else {
                sample.seconds.clamp(0., self.duration)
            };
        for track in &self.tracks {
            track.sample(t, locals)
        }
    }
}
#[derive(Default)]
pub struct Rig {
    pub nodes: Vec<Node>,
    pub clips: Vec<Clip>,
    pub order: Vec<usize>,
    pub bindings: Vec<(usize, Mat4)>,
}
impl Rig {
    pub fn read(doc: &gltf::Document, blob: &[u8]) -> Result<Self> {
        Self::read_with_cache(doc, blob, None)
    }
    pub fn read_with_cache(
        doc: &gltf::Document,
        blob: &[u8],
        cache: Option<Vec<Clip>>,
    ) -> Result<Self> {
        let mut nodes: Vec<_> = doc
            .nodes()
            .map(|n| {
                let (t, r, s) = n.transform().decomposed();
                Node {
                    name: n.name().unwrap_or_default().into(),
                    parent: None,
                    rest: Local {
                        translation: t.into(),
                        rotation: Quat::from_array(r).normalize(),
                        scale: s.into(),
                    },
                }
            })
            .collect();
        for n in doc.nodes() {
            for ch in n.children() {
                nodes[ch.index()].parent = Some(n.index())
            }
        }
        let mut order: Vec<_> = nodes
            .iter()
            .enumerate()
            .filter_map(|(i, n)| n.parent.is_none().then_some(i))
            .collect();
        let mut cursor = 0;
        while cursor < order.len() && cursor < nodes.len() {
            let parent = order[cursor];
            order.extend(
                nodes
                    .iter()
                    .enumerate()
                    .filter_map(|(j, n)| (n.parent == Some(parent)).then_some(j)),
            );
            cursor += 1
        }
        ensure!(
            order.len() == nodes.len() && nodes.iter().all(|n| n.rest.matrix().is_finite()),
            "Invalid glTF node hierarchy"
        );
        let bindings = (0..nodes.len()).map(|i| (i, Mat4::IDENTITY)).collect();
        if let Some(clips) = cache
            && clips.len() == doc.animations().len()
            && clips.iter().all(|c| c.valid(nodes.len()))
        {
            return Ok(Self {
                nodes,
                clips,
                order,
                bindings,
            });
        }
        let mut clips = Vec::new();
        for a in doc.animations() {
            let mut tracks = Vec::new();
            let mut start = f32::INFINITY;
            let mut last = 0f32;
            for ch in a.channels() {
                let interp = ch.sampler().interpolation();
                ensure!(
                    interp != Interpolation::CubicSpline,
                    "Bake cubic splines to sample keys before export"
                );
                let reader = ch.reader(|_| Some(blob));
                let times = reader
                    .read_inputs()
                    .context("time track")?
                    .collect::<Vec<_>>();
                ensure!(
                    !times.is_empty() && times.windows(2).all(|w| w[0] < w[1]),
                    "Invalid key times"
                );
                start = start.min(times[0]);
                last = last.max(times[times.len() - 1]);
                let values = match reader.read_outputs().context("animation values")? {
                    ReadOutputs::Translations(v) => Values::Position(v.map(Vec3::from).collect()),
                    ReadOutputs::Scales(v) => Values::Scale(v.map(Vec3::from).collect()),
                    ReadOutputs::Rotations(v) => Values::Rotation(
                        v.into_f32()
                            .map(|r| Quat::from_array(r).normalize())
                            .collect(),
                    ),
                    _ => bail!("Morph tracks unsupported"),
                };
                ensure!(
                    times.len()
                        == match &values {
                            Values::Position(v) | Values::Scale(v) => v.len(),
                            Values::Rotation(v) => v.len(),
                        },
                    "Invalid key count"
                );
                tracks.push(Track {
                    node: ch.target().node().index(),
                    times,
                    values,
                    step: interp == Interpolation::Step,
                })
            }
            if !tracks.is_empty() {
                clips.push(Clip {
                    name: a.name().unwrap_or("Action").to_owned(),
                    start,
                    duration: (last - start).max(0.0001),
                    tracks,
                })
            }
        }
        ensure!(
            clips.iter().all(|c| c.valid(nodes.len())),
            "Malformed animation curves"
        );
        Ok(Self {
            nodes,
            clips,
            order,
            bindings,
        })
    }
    pub fn clip(&self, name: &str) -> Option<&Clip> {
        self.clips.iter().find(|c| c.name == name)
    }
    pub fn node(&self, name: &str) -> Option<usize> {
        self.nodes.iter().position(|n| n.name == name)
    }
    /// Bind-space socket including all parent transforms. No temporary pose allocation.
    pub fn socket(&self, name: &str) -> Option<Mat4> {
        let mut node = self.node(name)?;
        let mut world = Mat4::IDENTITY;
        for _ in 0..self.nodes.len() {
            let n = self.nodes.get(node)?;
            world = n.rest.matrix() * world;
            match n.parent {
                Some(parent) => node = parent,
                None => return Some(world),
            }
        }
        None
    }
    pub fn rest_pose(&self) -> Pose {
        let local: Vec<_> = self.nodes.iter().map(|n| n.rest).collect();
        let mut p = Pose {
            world: vec![Mat4::IDENTITY; local.len()],
            scratch: local.clone(),
            local,
        };
        p.propagate(self, Mat4::IDENTITY);
        p
    }
}
#[derive(Default, Debug, Clone, Copy)]
pub struct Sample<'a> {
    pub name: &'a str,
    pub seconds: f32,
    pub looping: bool,
}
impl<'a> Sample<'a> {
    pub fn once(name: &'a str, seconds: f32) -> Self {
        Self {
            name,
            seconds,
            looping: false,
        }
    }
    pub fn repeat(name: &'a str, seconds: f32) -> Self {
        Self {
            name,
            seconds,
            looping: true,
        }
    }
}
#[derive(Clone, Copy, Default, Debug)]
pub struct Blend<'a> {
    pub from: Sample<'a>,
    pub to: Sample<'a>,
    pub weight: f32,
}
impl<'a> From<Sample<'a>> for Blend<'a> {
    fn from(to: Sample<'a>) -> Self {
        Self {
            from: Default::default(),
            to,
            weight: 1.,
        }
    }
}
#[derive(Clone)]
pub struct Pose {
    pub local: Vec<Local>,
    scratch: Vec<Local>,
    pub world: Vec<Mat4>,
}
impl Pose {
    pub fn evaluate(&mut self, rig: &Rig, blend: Blend<'_>, root: Mat4) {
        for (t, n) in self.local.iter_mut().zip(&rig.nodes) {
            *t = n.rest
        }
        if blend.weight < 1. {
            self.scratch.copy_from_slice(&self.local);
            if let Some(clip) = rig.clip(blend.from.name) {
                clip.pose(&mut self.scratch, blend.from)
            }
        }
        if let Some(clip) = rig.clip(blend.to.name) {
            clip.pose(&mut self.local, blend.to)
        }
        if blend.weight < 1. {
            for (t, old) in self.local.iter_mut().zip(&self.scratch) {
                *t = old.blend(*t, blend.weight.max(0.))
            }
        }
        self.propagate(rig, root);
    }
    /// Apply bind-relative local changes below a joint without replacing
    /// parent motion. Uses the pose's existing scratch buffer for both clips.
    pub fn overlay(&mut self, rig: &Rig, root: Mat4, joint: usize, blend: Blend<'_>, weight: f32) {
        if joint >= rig.nodes.len() || !weight.is_finite() || weight <= 0. {
            return;
        }
        let m = blend.weight.clamp(0., 1.);
        let mut changed = false;
        for (sample, fade) in [(blend.from, 1. - m), (blend.to, m)] {
            let t = weight.min(1.) * fade;
            if t <= 0. || sample.name.is_empty() {
                continue;
            }
            let Some(clip) = rig.clip(sample.name) else {
                continue;
            };
            for (local, node) in self.scratch.iter_mut().zip(&rig.nodes) {
                *local = node.rest;
            }
            clip.pose(&mut self.scratch, sample);
            for &i in &rig.order {
                let mut branch = i;
                while branch != joint {
                    let Some(parent) = rig.nodes[branch].parent else {
                        break;
                    };
                    branch = parent;
                }
                if branch != joint {
                    continue;
                }
                let bind = rig.nodes[i].rest;
                let src = self.scratch[i];
                let dst = &mut self.local[i];
                dst.translation += (src.translation - bind.translation) * t;
                let q = bind.rotation.conjugate() * src.rotation;
                dst.rotation = (dst.rotation * Quat::IDENTITY.slerp(q, t)).normalize();
                dst.scale += (src.scale - bind.scale) * t;
            }
            changed = true;
        }
        if changed {
            self.propagate(rig, root);
        }
    }
    pub fn propagate(&mut self, rig: &Rig, root: Mat4) {
        for &id in &rig.order {
            let parent = rig.nodes[id].parent.map_or(root, |j| self.world[j]);
            self.world[id] = parent * self.local[id].matrix();
        }
    }
    pub fn palette(&self, rig: &Rig, out: &mut Vec<Mat4>) {
        out.extend(rig.bindings.iter().map(|&(id, inv)| self.world[id] * inv))
    }
}
/// Shortest-arc analytic two-link IK. The pole specifies bend side, not a target.
pub fn elbow(origin: Vec3, target: Vec3, pole: Vec3, upper: f32, lower: f32) -> Vec3 {
    let d = target - origin;
    let axis = d.try_normalize().unwrap_or(Vec3::Z);
    let distance = d
        .length()
        .clamp((upper - lower).abs() + 0.00001, upper + lower);
    let adjacent = (distance * distance + upper * upper - lower * lower) / (2. * distance);
    let normal = (pole - axis * axis.dot(pole))
        .try_normalize()
        .unwrap_or_else(|| axis.any_orthonormal_vector());
    origin + axis * adjacent + normal * (upper * upper - adjacent * adjacent).max(0.).sqrt()
}
#[derive(Default, Clone)]
pub struct Machine {
    previous: Sample<'static>,
    current: Sample<'static>,
    fade: f32,
}
impl Machine {
    pub fn set(&mut self, next: Sample<'static>, dt: f32, duration: f32) -> Blend<'static> {
        if next.name != self.current.name {
            self.previous = self.current;
            self.fade = if self.current.name.is_empty() { 1. } else { 0. }
        }
        self.current = next;
        self.previous.seconds += dt;
        self.fade = (self.fade + dt / duration.max(0.001)).min(1.);
        Blend {
            from: self.previous,
            to: self.current,
            weight: self.fade,
        }
    }
}

impl Clip {
    fn valid(&self, nodes: usize) -> bool {
        self.start.is_finite()
            && self.duration.is_finite()
            && self.duration > 0.
            && self.tracks.iter().all(|t| {
                t.node < nodes
                    && !t.times.is_empty()
                    && t.times.iter().all(|v| v.is_finite())
                    && t.times.windows(2).all(|w| w[1] > w[0])
                    && match &t.values {
                        Values::Position(v) | Values::Scale(v) => {
                            v.len() == t.times.len() && v.iter().all(|p| p.is_finite())
                        }
                        Values::Rotation(v) => {
                            v.len() == t.times.len()
                                && v.iter().all(|q| {
                                    q.is_finite() && (q.length_squared() - 1.).abs() < 1e-3
                                })
                        }
                    }
            })
    }
}
/// Keep a single key for constant NLA channels. Clip duration is independent
/// of individual channel lengths. Rebuild from GLB on version or hash mismatch.
pub fn bake(clips: &mut [Clip], source: u64) -> anyhow::Result<Vec<u8>> {
    for track in clips.iter_mut().flat_map(|c| &mut c.tracks) {
        let constant = match &track.values {
            Values::Position(v) | Values::Scale(v) => v.iter().all(|p| *p == v[0]),
            Values::Rotation(v) => v.iter().all(|q| *q == v[0]),
        };
        if constant {
            track.times.truncate(1);
            match &mut track.values {
                Values::Position(v) | Values::Scale(v) => v.truncate(1),
                Values::Rotation(v) => v.truncate(1),
            }
        }
    }
    let mut bytes = b"TIDEMOT1".to_vec();
    bytes.extend_from_slice(&source.to_le_bytes());
    let data = postcard::to_stdvec(clips)?;
    bytes.extend_from_slice(&fingerprint(&data).to_le_bytes());
    bytes.extend(data);
    Ok(bytes)
}
pub fn unbake(bytes: &[u8], source: u64) -> Option<Vec<Clip>> {
    if !bytes.starts_with(b"TIDEMOT1")
        || bytes.len() < 24
        || bytes.len() > 48_000_000
        || bytes[8..16] != source.to_le_bytes()
        || bytes[16..24] != fingerprint(&bytes[24..]).to_le_bytes()
    {
        return None;
    }
    postcard::from_bytes(&bytes[24..]).ok()
}
pub fn fingerprint(bytes: &[u8]) -> u64 {
    bytes.iter().fold(0xcbf29ce484222325u64, |hash, b| {
        (hash ^ *b as u64).wrapping_mul(0x100000001b3)
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn inverse() {
        let p = elbow(Vec3::ZERO, Vec3::X, Vec3::Z, 0.8, 0.55);
        assert!((p.length() - 0.8).abs() < 1e-5 && (p.distance(Vec3::X) - 0.55).abs() < 1e-5)
    }
    #[test]
    fn blend() {
        let mut m = Machine::default();
        m.set(Sample::repeat("Idle", 0.), 0.1, 0.2);
        assert!((m.set(Sample::once("Draw", 0.), 0.1, 0.2).weight - 0.5).abs() < 0.001)
    }
}
