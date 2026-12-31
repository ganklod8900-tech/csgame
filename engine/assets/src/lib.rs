//! CPU-side binary glTF, streaming and dependency tracking. No graphics dependency.
pub mod material;
pub mod places;
pub mod surface;
use anyhow::{Context, Result, ensure};
use bytemuck::{Pod, Zeroable};
use glam::{Mat4, Vec3};
use material::{Material, Materials, Region};
use std::{
    path::{Path, PathBuf},
    time::SystemTime,
};
use tide_animation::Rig;

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable, Debug)]
pub struct Vertex {
    pub position: [f32; 3],
    pub normal: [f32; 3],
    pub uv: [f32; 2],
    pub color: [f32; 4],
    pub surface: [f32; 4],
    pub joints: [u16; 4],
    pub weights: [f32; 4],
}
pub struct Model {
    pub vertices: Vec<Vertex>,
    pub indices: Vec<u32>,
    pub opaque: u32,
    pub rig: Rig,
    pub regions: Vec<Region>,
    pub min: Vec3,
    pub max: Vec3,
}
impl Model {
    pub fn load(p: impl AsRef<Path>) -> Result<Self> {
        let p = p.as_ref();
        let bytes = std::fs::read(p).with_context(|| p.display().to_string())?;
        let cache = p
            .parent()
            .filter(|p| p.ends_with("models"))
            .and_then(|m| m.parent())
            .and_then(|a| {
                let motion = a
                    .join("animations")
                    .join(p.file_stem()?)
                    .with_extension("motion");
                let data = std::fs::read(motion).ok()?;
                tide_animation::unbake(&data, tide_animation::fingerprint(&bytes))
            });
        let mut model =
            Self::from_bytes(&bytes, cache).with_context(|| format!("decoding {}", p.display()))?;
        if let Some(root) = p
            .ancestors()
            .skip(1)
            .take(4)
            .find(|d| d.join("config").is_dir())
        {
            let overrides = Materials::load(&root.join("config/materials.json"))?;
            if !overrides.0.is_empty() {
                overrides.apply(&mut model)
            }
        }
        Ok(model)
    }
    pub fn decode(bytes: &[u8]) -> Result<Self> {
        Self::from_bytes(bytes, None)
    }
    fn from_bytes(bytes: &[u8], cache: Option<Vec<tide_animation::Clip>>) -> Result<Self> {
        let doc = gltf::Gltf::from_slice(bytes)?;
        let blob = doc.blob.as_deref().context("expected a GLB buffer")?;
        ensure!(
            doc.buffers().len() == 1 && doc.buffers().all(|b| b.length() <= blob.len()),
            "Use one embedded binary buffer"
        );
        let mut rig = Rig::read_with_cache(&doc, blob, cache)?;
        let mut vertices = vec![];
        let mut regions = vec![];
        let mut indices = vec![];
        let mut glass = vec![];
        let mut min = Vec3::splat(f32::INFINITY);
        let mut max = -min;
        let rest = rig.rest_pose();
        for node in doc.nodes() {
            let Some(mesh) = node.mesh() else { continue };
            let joint_start = rig.bindings.len();
            if let Some(skin) = node.skin() {
                let inv = skin.reader(|_| Some(blob)).read_inverse_bind_matrices();
                let mut inv = inv.map(|m| m.map(|v| Mat4::from_cols_array_2d(&v)));
                for j in skin.joints() {
                    rig.bindings.push((
                        j.index(),
                        inv.as_mut()
                            .and_then(|m| m.next())
                            .unwrap_or(Mat4::IDENTITY),
                    ))
                }
            }
            ensure!(
                rig.bindings.len() < u16::MAX as usize,
                "Skin exceeds joint limit"
            );
            for prim in mesh.primitives() {
                ensure!(
                    prim.mode() == gltf::mesh::Mode::Triangles,
                    "Triangulate before export"
                );
                let m = prim.material();
                let pbr = m.pbr_metallic_roughness();
                let color = pbr.base_color_factor();
                let emit = Vec3::from(m.emissive_factor()).max_element();
                let layer = m
                    .name()
                    .and_then(|n| n.rsplit_once('#'))
                    .and_then(|(_, s)| s.parse::<u8>().ok())
                    .unwrap_or(0)
                    .min(6);
                let surface = [
                    pbr.roughness_factor(),
                    pbr.metallic_factor(),
                    layer as f32,
                    emit,
                ];
                let r = prim.reader(|_| Some(blob));
                let mut normals = r.read_normals().context("mesh has no normals")?;
                let mut uv = r.read_tex_coords(0).map(|s| s.into_f32());
                let mut paint = r.read_colors(0).map(|c| c.into_rgba_f32());
                let mut tint = paint.as_ref().map(|_| Vec::new());
                let mut transparent = color[3] < 0.999;
                let mut weights = r.read_weights(0).map(|s| s.into_f32());
                let mut joints = r.read_joints(0).map(|s| s.into_u16());
                let base = vertices.len() as u32;
                for position in r.read_positions().context("mesh has no positions")? {
                    let normal = normals.next().context("normal count")?;
                    let world = rest.world[node.index()].transform_point3(position.into());
                    ensure!(
                        world.is_finite() && Vec3::from(normal).is_finite(),
                        "nonfinite vertex"
                    );
                    min = min.min(world);
                    max = max.max(world);
                    let tex = uv.as_mut().and_then(|i| i.next()).unwrap_or_default();
                    let (joint, weight) = if let (Some(j), Some(w)) = (&mut joints, &mut weights) {
                        let ids = j.next().context("joints count")?;
                        ensure!(
                            ids.iter()
                                .all(|i| joint_start + (*i as usize) < rig.bindings.len()),
                            "skin index"
                        );
                        (
                            ids.map(|id| id + joint_start as u16),
                            w.next().context("weights count")?,
                        )
                    } else {
                        ([node.index() as u16; 4], [1., 0., 0., 0.])
                    };
                    let mut shaded = color;
                    if let (Some(paint), Some(tint)) = (&mut paint, &mut tint) {
                        let factor = paint.next().context("vertex colour count")?;
                        ensure!(
                            factor.iter().all(|c| (0.0..=1.).contains(c)),
                            "Invalid glTF vertex colour"
                        );
                        tint.push([factor[0], factor[1], factor[2]]);
                        for (channel, k) in shaded.iter_mut().zip(factor) {
                            *channel *= k;
                        }
                        transparent |= shaded[3] < 0.999;
                    }
                    vertices.push(Vertex {
                        position,
                        normal,
                        uv: tex,
                        color: shaded,
                        surface,
                        joints: joint,
                        weights: weight,
                    });
                }
                ensure!(
                    paint.is_none_or(|mut c| c.next().is_none()),
                    "Excess glTF vertex colours"
                );
                regions.push(Region {
                    tint: tint.map(Into::into),
                    name: m.name().unwrap_or("unassigned").to_owned(),
                    vertices: base as usize..vertices.len(),
                    source: Material {
                        color: [color[0], color[1], color[2]],
                        roughness: surface[0],
                        metallic: surface[1],
                        emission: emit,
                        layer,
                    },
                });
                let dst = if transparent {
                    &mut glass
                } else {
                    &mut indices
                };
                let count = vertices.len() as u32 - base;
                if let Some(stream) = r.read_indices() {
                    for i in stream.into_u32() {
                        ensure!(i < count, "index out of primitive");
                        dst.push(i + base)
                    }
                } else {
                    dst.extend(base..base + count)
                }
            }
        }
        let opaque = indices.len() as u32;
        indices.extend(glass);
        ensure!(
            !indices.is_empty() && indices.len().is_multiple_of(3),
            "empty or nontriangular model"
        );
        Ok(Self {
            vertices,
            indices,
            opaque,
            regions,
            rig,
            min,
            max,
        })
    }
}
pub fn load_many(files: &[PathBuf]) -> Result<Vec<Model>> {
    tide_core::jobs::batch(files, |p| Model::load(p))
}

mod stream;
pub use stream::Stream;

pub struct Watch {
    pub file: PathBuf,
    pub last: Option<SystemTime>,
}
impl Watch {
    pub fn new(file: PathBuf) -> Self {
        let last = file.metadata().and_then(|m| m.modified()).ok();
        Self { file, last }
    }
    pub fn changed(&mut self) -> bool {
        let now = match self.file.metadata().and_then(|m| m.modified()) {
            Ok(time) => time,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
                return self.last.take().is_some();
            }
            Err(_) => return false,
        };
        if self.last == Some(now) {
            return false;
        }
        self.last = Some(now);
        true
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    use tide_animation::Sample;
    #[test]
    fn restoring_materials_preserves_baked_vertex_colours() -> Result<()> {
        let mut model = Model::load("../../assets/models/rift.glb")?;
        let data = &model.regions;
        let (region, index) = data
            .iter()
            .find_map(|r| {
                let i = r.tint.as_ref()?.iter().position(|rgb| rgb[0] < 0.65)?;
                Some((r.clone(), i))
            })
            .expect("Rift must have baked contact shading");
        let i = region.vertices.start + index;
        let original = model.vertices[i].color;
        let shade = region.tint.as_ref().unwrap()[index];
        let mut materials = Materials::default();
        let mut fresh = region.source;
        fresh.color = [0.8, 0.5, 0.25];
        materials.0.insert(region.name.clone(), fresh);
        for _ in 0..3 {
            materials.apply(&mut model);
            let color = model.vertices[i].color;
            assert_eq!(
                color,
                [0.8 * shade[0], 0.5 * shade[1], 0.25 * shade[2], original[3]]
            );
        }
        Materials::default().apply(&mut model);
        assert_eq!(model.vertices[i].color, original);
        Ok(())
    }
    #[test]
    fn reload_moves_magazine() {
        let gun = Model::load("../../assets/models/rift.glb").unwrap();
        let rig = &gun.rig;
        assert!(rig.clips.len() >= 11);
        let id = rig.node("Magazine").unwrap();
        let mut p = rig.rest_pose();
        let pos = p.world[id].transform_point3(Vec3::ZERO);
        p.evaluate(rig, Sample::once("Reload", 0.78).into(), Mat4::IDENTITY);
        assert!(pos.distance(p.world[id].transform_point3(Vec3::ZERO)) > 0.3);
        p.evaluate(rig, Sample::once("Reload", 2.).into(), Mat4::IDENTITY);
        assert!(pos.distance(p.world[id].transform_point3(Vec3::ZERO)) < 0.001)
    }
    #[test]
    fn layout() {
        let m = Model::load("../../assets/maps/caldera.glb").unwrap();
        assert!(m.indices.len() > 100_000 && m.opaque < m.indices.len() as u32)
    }
    #[test]
    fn malformed() {
        assert!(Model::decode(b"glTF").is_err())
    }
}
