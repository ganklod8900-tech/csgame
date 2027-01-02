//! Compute compaction for large rigid environments. Any unsupported device,
//! animated environment or repeated mesh uses the regular indexed draw path.
use super::{
    resources::{buf, buffer, group, layout, tex},
    scene::Mesh,
};
use bytemuck::{Pod, Zeroable};
use glam::{Mat4, Vec3};
use std::{collections::BTreeMap, sync::mpsc};
use tide_assets::Model;
use wgpu::{util::DeviceExt, *};

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
struct Cell {
    lo: [f32; 3],
    first: u32,
    hi: [f32; 3],
    count: u32,
}
struct Bucket {
    min: Vec3,
    max: Vec3,
    indices: Vec<u32>,
}
struct Sections {
    cells: Vec<Cell>,
    walls: Vec<u32>,
}
const WIDE: [i32; 3] = [i32::MIN; 3];
const SPARSE_INDICES: usize = 10 * 3;
const BATCH_INDICES: usize = 24 * 3;
const MAX_EDGE: f32 = 40.;

/// Only merge adjacent ranges of the canonical index stream. Skipping ahead to
/// a nearby box can reorder coplanar triangles, changing depth ties and shadows.
/// A wide or dense box always ends the current batch.
fn merge_sparse(groups: BTreeMap<[i32; 3], Bucket>) -> Vec<Bucket> {
    let mut result: Vec<Bucket> = Vec::with_capacity(groups.len());
    let mut can_extend = false;
    for (key, b) in groups {
        if key == WIDE || b.indices.len() > SPARSE_INDICES {
            can_extend = false;
            result.push(b);
            continue;
        }
        if can_extend && let Some(batch) = result.last_mut() {
            let min = batch.min.min(b.min);
            let max = batch.max.max(b.max);
            if batch.indices.len() + b.indices.len() <= BATCH_INDICES
                && (max - min).max_element() <= MAX_EDGE
            {
                batch.min = min;
                batch.max = max;
                batch.indices.extend(b.indices);
                continue;
            }
        }
        can_extend = true;
        result.push(b);
    }
    result
}

fn split(model: &mut Model) -> Option<Sections> {
    // Opt in per process until the pixel comparisons pass on real adapters.
    let merge = std::env::var("TIDE_MERGE_SPARSE_CELLS").as_deref() == Ok("1");
    partition(model, merge)
}

fn partition(model: &mut Model, merge: bool) -> Option<Sections> {
    if model.opaque < 75_000
        || model.rig.nodes.is_empty()
        || !model.rig.clips.is_empty()
        || model.rig.bindings.len() != model.rig.nodes.len()
        || model
            .rig
            .nodes
            .iter()
            .any(|node| node.rest.matrix() != Mat4::IDENTITY)
        || model
            .rig
            .bindings
            .iter()
            .any(|(_, inverse)| *inverse != Mat4::IDENTITY)
    {
        return None;
    }
    let mut groups = BTreeMap::new();
    let mut walls = vec![];
    for tri in model.indices[..model.opaque as usize].as_chunks::<3>().0 {
        let [a, b, c] = tri.map(|id| Vec3::from(model.vertices[id as usize].position));
        let min = a.min(b).min(c);
        let max = a.max(b).max(c);
        let center = (a + b + c) / 3.;
        let bucket = if (max - min).max_element() > 12. {
            WIDE
        } else {
            (center / 4.5).floor().as_ivec3().to_array()
        };
        let cell = groups.entry(bucket).or_insert_with(|| Bucket {
            min,
            max,
            indices: vec![],
        });
        cell.min = cell.min.min(min);
        cell.max = cell.max.max(max);
        cell.indices.extend(tri);
        if (b - a).cross(c - a).length_squared() > 1.8 {
            walls.extend(tri);
        }
    }
    if merge {
        pack(model, walls, merge_sparse(groups).into_iter())
    } else {
        pack(model, walls, groups.into_values())
    }
}

fn pack(
    model: &mut Model,
    walls: Vec<u32>,
    groups: impl ExactSizeIterator<Item = Bucket>,
) -> Option<Sections> {
    if walls.is_empty() || groups.len() < 2 || groups.len() > 65000 {
        return None;
    }
    let mut cells = Vec::with_capacity(groups.len());
    let mut dst = 0;
    for b in groups {
        let end = dst + b.indices.len();
        model.indices[dst..end].copy_from_slice(&b.indices);
        cells.push(Cell {
            lo: b.min.to_array(),
            first: dst as u32,
            hi: b.max.to_array(),
            count: b.indices.len() as u32,
        });
        dst = end;
    }
    debug_assert_eq!(dst, model.opaque as usize);
    Some(Sections { cells, walls })
}
pub struct Geometry {
    pub args: Buffer,
    pub totals: Buffer,
    boxes: Buffer,
    walls: Buffer,
    pub capacity: u32,
    wall_count: u32,
    pub bytes: u64,
    pub group: Option<BindGroup>,
}
impl Geometry {
    pub fn create(device: &Device, model: &mut Model) -> Option<Self> {
        if !device
            .features()
            .contains(Features::MULTI_DRAW_INDIRECT_COUNT)
        {
            return None;
        }
        let parts = split(model)?;
        let make = |name, bytes: &[u8], usage| {
            device.create_buffer_init(&util::BufferInitDescriptor {
                label: Some(name),
                contents: bytes,
                usage,
            })
        };
        let cells = parts.cells.len() as u32;
        let boxes = make(
            "Cell bounds",
            bytemuck::cast_slice(&parts.cells),
            BufferUsages::STORAGE,
        );
        let walls = make(
            "Occluders",
            bytemuck::cast_slice(&parts.walls),
            BufferUsages::INDEX,
        );
        let usage = BufferUsages::STORAGE | BufferUsages::INDIRECT;
        let args = buffer(device, "Draws", cells as u64 * 20, usage);
        let totals = buffer(
            device,
            "Draw totals",
            12 + 4 * u64::from(cells.div_ceil(32)),
            usage | BufferUsages::COPY_SRC,
        );
        let bytes = walls.size() + boxes.size() + args.size() + totals.size();
        tracing::info!(
            cells,
            triangles = parts.walls.len() / 3,
            "GPU visibility partitions"
        );
        Some(Self {
            args,
            totals,
            boxes,
            walls,
            bytes,
            capacity: cells,
            wall_count: parts.walls.len() as u32,
            group: None,
        })
    }
}
pub struct Culling {
    layout: BindGroupLayout,
    reduce: ComputePipeline,
    compact: ComputePipeline,
    emit: ComputePipeline,
    readback: Buffer,
    rx: Option<mpsc::Receiver<bool>>,
    pub last: [u32; 3],
}
impl Culling {
    pub fn new(device: &Device) -> Option<Self> {
        if !device
            .features()
            .contains(Features::MULTI_DRAW_INDIRECT_COUNT)
        {
            return None;
        }
        let compute = ShaderStages::COMPUTE;
        let rw = BindingType::Buffer {
            ty: BufferBindingType::Storage { read_only: false },
            has_dynamic_offset: false,
            min_binding_size: None,
        };
        let layout = layout(
            device,
            "Cell visibility",
            &[
                (compute, buf(true)),
                (compute, tex(TextureViewDimension::D2, true)),
                (compute, rw),
                (compute, buf(false)),
                (compute, rw),
                (compute, rw),
            ],
        );
        let module = device.create_shader_module(include_wgsl!("../../../shaders/visibility.wgsl"));
        let desc = device.create_pipeline_layout(&PipelineLayoutDescriptor {
            label: Some("Static visibility"),
            bind_group_layouts: &[&layout],
            push_constant_ranges: &[],
        });
        let pipe = |name| {
            device.create_compute_pipeline(&ComputePipelineDescriptor {
                label: Some(name),
                layout: Some(&desc),
                module: &module,
                entry_point: Some(name),
                compilation_options: Default::default(),
                cache: None,
            })
        };
        let readback = buffer(device, "Culling counters", 12, BufferUsages::MAP_READ);
        Some(Self {
            layout,
            reduce: pipe("reduce"),
            compact: pipe("compact"),
            emit: pipe("emit_draws"),
            last: [0; 3],
            rx: None,
            readback,
        })
    }
    pub fn poll(&mut self) {
        if let Some(ok) = self.rx.as_ref().and_then(|r| r.try_recv().ok()) {
            self.rx = None;
            if ok {
                {
                    let v = self.readback.slice(..).get_mapped_range();
                    self.last = bytemuck::pod_read_unaligned(&v);
                }
                self.readback.unmap();
            }
        }
    }
    pub fn schedule(&mut self) {
        if self.rx.is_none() {
            let (tx, rx) = mpsc::channel();
            self.readback.slice(..).map_async(MapMode::Read, move |v| {
                let _ = tx.send(v.is_ok());
            });
            self.rx = Some(rx);
        }
    }
    pub fn encode(
        &self,
        device: &Device,
        encoder: &mut CommandEncoder,
        mesh: &mut Mesh,
        ctx: Task<'_>,
    ) {
        let geo = mesh
            .visibility
            .as_mut()
            .expect("geometry selected before pass");
        let x = ctx.width.div_ceil(16);
        let y = ctx.height.div_ceil(16);
        let bind = geo.group.get_or_insert_with(|| {
            let tiles = buffer(
                device,
                "Farthest depth per tile",
                u64::from(x) * u64::from(y) * 4,
                BufferUsages::STORAGE,
            );
            group(
                device,
                &self.layout,
                &[
                    ctx.frame.as_entire_binding(),
                    BindingResource::TextureView(ctx.depth),
                    tiles.as_entire_binding(),
                    geo.boxes.as_entire_binding(),
                    geo.args.as_entire_binding(),
                    geo.totals.as_entire_binding(),
                ],
            )
        });
        {
            let mut p = encoder.begin_render_pass(&RenderPassDescriptor {
                label: Some("Large occluder depth"),
                color_attachments: &[],
                depth_stencil_attachment: Some(super::depth_attachment(ctx.depth)),
                timestamp_writes: None,
                occlusion_query_set: None,
            });
            p.set_pipeline(ctx.prepass);
            p.set_bind_group(0, ctx.transforms, &[]);
            p.set_bind_group(1, ctx.depth_maps, &[]);
            p.set_bind_group(2, &mesh.attributes, &[]);
            p.set_vertex_buffer(0, mesh.v.slice(..));
            p.set_vertex_buffer(1, ctx.instances.slice(..));
            p.set_index_buffer(geo.walls.slice(..), IndexFormat::Uint32);
            p.draw_indexed(0..geo.wall_count, 0, 0..1);
        }
        encoder.clear_buffer(&geo.totals, 0, None);
        for (name, pipe, width, height) in [
            ("Depth tiles", &self.reduce, x, y),
            ("Visibility", &self.compact, geo.capacity.div_ceil(64), 1),
            ("Stable draws", &self.emit, geo.capacity.div_ceil(2048), 1),
        ] {
            let mut p = encoder.begin_compute_pass(&ComputePassDescriptor {
                label: Some(name),
                timestamp_writes: None,
            });
            p.set_pipeline(pipe);
            p.set_bind_group(0, &*bind, &[]);
            p.dispatch_workgroups(width, height, 1);
        }
        if self.rx.is_none() {
            encoder.copy_buffer_to_buffer(&geo.totals, 0, &self.readback, 0, 12);
        }
    }
}
pub struct Task<'a> {
    pub frame: &'a Buffer,
    pub transforms: &'a BindGroup,
    pub instances: &'a Buffer,
    pub depth_maps: &'a BindGroup,
    pub depth: &'a TextureView,
    pub prepass: &'a RenderPipeline,
    pub width: u32,
    pub height: u32,
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn partitions_keep_the_complete_index_stream() {
        for name in ["caldera", "fjell"] {
            let map = Model::load(format!("../../assets/maps/{name}.glb")).unwrap();
            verify_partitions(map);
        }
    }

    fn bucket(start: u32, triangles: u32, x: f32) -> Bucket {
        Bucket {
            min: Vec3::new(x, 1., 2.),
            max: Vec3::new(x + 1., 2., 3.),
            indices: (start..start + triangles * 3).collect(),
        }
    }

    #[test]
    fn grouping_never_moves_ranges_across_dense_or_wide_boxes() {
        let cells = merge_sparse(BTreeMap::from([
            (WIDE, bucket(0, 1, -100.)),
            ([-4, 0, 0], bucket(3, 2, -17.)),
            ([-3, 0, 0], bucket(9, 11, -12.)),
            ([-1, 0, 0], bucket(42, 3, -3.)),
            ([0, 0, 0], bucket(51, 4, 1.)),
        ]));
        assert_eq!(cells.len(), 4);
        assert_eq!(cells[0].indices, [0, 1, 2]);
        assert_eq!(cells[1].min.x, -17.);
        assert_eq!(cells[1].max.x, -16.);
        assert_eq!(cells[1].indices, (3..9).collect::<Vec<_>>());
        assert_eq!(cells[2].indices, (9..42).collect::<Vec<_>>());
        assert_eq!(cells[3].min.x, -3.);
        assert_eq!(cells[3].max.x, 2.);
        assert_eq!(cells[3].indices, (42..63).collect::<Vec<_>>());
    }

    #[test]
    fn grouping_starts_another_batch_at_the_triangle_and_extent_limits() {
        let cells = merge_sparse(
            (0..8)
                .map(|i| {
                    let x = if i == 7 { 50. } else { i as f32 };
                    ([0, i / 3, i % 3], bucket(i as u32 * 12, 4, x))
                })
                .collect(),
        );
        assert_eq!(cells.len(), 3);
        assert_eq!(cells[0].indices.len(), BATCH_INDICES);
        assert_eq!(cells[1].indices.len(), 12);
        assert_eq!(cells[2].indices.len(), 12);
        assert_eq!(cells[2].max.x, 51.);
    }

    #[test]
    fn individual_layer_transforms_disable_static_partitioning() {
        let mut map = Model::load("../../assets/maps/fjell.glb").unwrap();
        assert!(map.rig.nodes.len() > 1);
        map.rig.nodes[1].rest.translation.x = 0.25;
        assert!(partition(&mut map, false).is_none());
        assert!(partition(&mut map, true).is_none());
    }

    fn verify_partitions(mut map: Model) {
        let mut original = map.indices.clone();
        let fine = partition(&mut map, false).unwrap();
        let canonical = map.indices.clone();
        map.indices.copy_from_slice(&original);
        let s = partition(&mut map, true).unwrap();
        assert!(
            map.indices == canonical,
            "sparse batching changed draw order"
        );
        assert_eq!(fine.walls, s.walls);
        assert!(s.cells.len() * 2 < fine.cells.len());
        assert!(s.cells.len() > 50);
        assert_eq!(s.cells.iter().map(|c| c.count).sum::<u32>(), map.opaque);
        for cell in s.cells {
            let lo = Vec3::from(cell.lo);
            let hi = Vec3::from(cell.hi);
            for &id in &map.indices[cell.first as usize..(cell.first + cell.count) as usize] {
                let p = Vec3::from(map.vertices[id as usize].position);
                assert!(p.cmpge(lo).all() && p.cmple(hi).all());
            }
        }
        assert_eq!(
            map.indices[map.opaque as usize..],
            original[map.opaque as usize..]
        );
        // Compare oriented triangles, including multiplicity. Sorting individual
        // indices would miss changes to winding or triangle connectivity.
        let before = original.as_chunks_mut::<3>().0;
        let after = map.indices.as_chunks_mut::<3>().0;
        before.sort_unstable();
        after.sort_unstable();
        assert_eq!(before, after);
    }
}
