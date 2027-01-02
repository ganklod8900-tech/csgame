//! Lossless GPU geometry stream. Blender emits a lot of vertices sharing
//! exactly the same material and rigid or blended skin weights. Mesh-local
//! integer references let us store these groups once, without quantizing UVs,
//! positions, HDR emission, colours, normals or any animation data.
use bytemuck::{Pod, Zeroable};
use std::collections::HashMap;
use tide_assets::Vertex;
use wgpu::{VertexAttribute, VertexBufferLayout, VertexStepMode};

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
pub(super) struct Geometry {
    position: [f32; 3],
    normal: [f32; 3],
    uv: [f32; 2],
    attributes: u32,
}

// Four 16-byte WGSL vectors. Joints in the source asset are 16-bit.
#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
pub(super) struct Attributes {
    base: [f32; 4],
    pbr: [f32; 4],
    joints: [u32; 4],
    weights: [f32; 4],
}

pub(super) fn layout() -> VertexBufferLayout<'static> {
    const ATTRIBUTES: [VertexAttribute; 4] = wgpu::vertex_attr_array![
        0 => Float32x3, 1 => Float32x3, 2 => Float32x2, 3 => Uint32
    ];
    VertexBufferLayout {
        array_stride: size_of::<Geometry>() as u64,
        step_mode: VertexStepMode::Vertex,
        attributes: &ATTRIBUTES,
    }
}

/// Feed the palette base and flags with the same hardware instance step
/// as the draw. No emulated shader instance ID or integer base fixup.
pub(super) fn instances() -> VertexBufferLayout<'static> {
    const ATTRIBUTES: [VertexAttribute; 2] =
        wgpu::vertex_attr_array![4 => Uint32x4, 5 => Float32x4];
    VertexBufferLayout {
        array_stride: size_of::<super::Object>() as u64,
        step_mode: VertexStepMode::Instance,
        attributes: &ATTRIBUTES,
    }
}

pub(super) fn encode(vertices: &[Vertex]) -> (Vec<Geometry>, Vec<Attributes>) {
    let mut lookup = HashMap::new();
    let mut table = Vec::new();
    let mut stream = Vec::with_capacity(vertices.len());
    let mut last = None;
    let mut index = 0;
    for v in vertices {
        let data = Attributes {
            base: v.color,
            pbr: v.surface,
            joints: v.joints.map(u32::from),
            weights: v.weights,
        };
        // Bit equality preserves signed zero. Runs of a single material
        // dominate the static map and do not need repeated hashing.
        let key: [u32; 16] = bytemuck::cast(data);
        if last != Some(key) {
            index = *lookup.entry(key).or_insert_with(|| {
                let ix = table.len() as u32;
                table.push(data);
                ix
            });
            last = Some(key);
        }
        stream.push(Geometry {
            position: v.position,
            normal: v.normal,
            uv: v.uv,
            attributes: index,
        });
    }
    (stream, table)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::Path;
    use tide_assets::Model;

    #[test]
    fn exact_round_trip_for_map_characters_and_viewmodels() -> anyhow::Result<()> {
        assert_eq!(size_of::<Geometry>(), 36);
        assert_eq!(size_of::<Attributes>(), 64);
        let root = Path::new("../../assets");
        let mut before = 0;
        let mut after = 0;
        for asset in [
            "maps/caldera.glb",
            "models/aster.glb",
            "models/rift.glb",
            "models/cinder.glb",
            "models/sounder.glb",
        ] {
            let model = Model::load(root.join(asset))?;
            let (stream, table) = encode(&model.vertices);
            assert_eq!(stream.len(), model.vertices.len());
            for (v, g) in model.vertices.iter().zip(&stream) {
                let a = table[g.attributes as usize];
                let reconstructed = Vertex {
                    position: g.position,
                    normal: g.normal,
                    uv: g.uv,
                    color: a.base,
                    surface: a.pbr,
                    joints: a.joints.map(|v| v as u16),
                    weights: a.weights,
                };
                assert_eq!(bytemuck::bytes_of(v), bytemuck::bytes_of(&reconstructed));
            }
            before += size_of_val(model.vertices.as_slice());
            after += size_of_val(stream.as_slice()) + size_of_val(table.as_slice());
        }
        assert!(after < before, "{before} -> {after}");
        Ok(())
    }
}
