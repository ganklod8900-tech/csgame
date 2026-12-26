use bytemuck::{Pod, Zeroable};
use glam::{Mat4, Vec3, Vec4, Vec4Swizzles};
use std::sync::Arc;
use tide_animation::{Blend, Pose, Rig};
use tide_assets::Model;
use tide_core::Camera;
use wgpu::util::DeviceExt;
use wgpu::{Buffer, BufferUsages, Device, IndexFormat, RenderPass};

#[derive(Clone, Copy, Default, Debug)]
pub struct PointLight {
    pub center: Vec3,
    pub color: Vec3,
    pub radius: f32,
}
#[derive(Clone)]
pub struct Draw<'a> {
    pub id: usize,
    pub matrix: Mat4,
    pub animation: Blend<'a>,
    prepared: Option<Arc<Pose>>,
    pub tint: Vec4,
    pub first_person: bool,
    pub unlit: bool,
    pub casts: bool,
}
impl<'a> Draw<'a> {
    pub fn new(id: usize, matrix: Mat4) -> Self {
        Self {
            id,
            matrix,
            animation: Default::default(),
            prepared: None,
            tint: Vec4::ONE,
            first_person: false,
            unlit: false,
            casts: true,
        }
    }
    pub fn tint(mut self, c: Vec4) -> Self {
        self.tint = c;
        self
    }
    pub fn animation(mut self, clip: impl Into<Blend<'a>>) -> Self {
        self.animation = clip.into();
        self
    }
    /// Submit the same solved world-space pose used by attachments and effects.
    pub fn posed(mut self, pose: &Arc<Pose>) -> Self {
        self.prepared = Some(Arc::clone(pose));
        self
    }
    pub fn first(mut self) -> Self {
        self.first_person = true;
        self.casts = false;
        self
    }
    pub fn emissive(mut self) -> Self {
        self.unlit = true;
        self.casts = false;
        self
    }
}
pub struct Scene<'a> {
    pub camera: Camera,
    pub time: f32,
    pub draws: Vec<Draw<'a>>,
    pub lights: Vec<PointLight>,
    pub smoke: Vec<Vec4>,
    pub sun: Vec3,
    /// Optional slice of the world-space diffuse visibility atlas.
    pub lightmap: Option<usize>,
    /// Aerial perspective strength. Independent of gameplay smoke.
    pub haze: f32,
}
impl<'a> Scene<'a> {
    pub fn new(camera: Camera, time: f32) -> Self {
        Self {
            camera,
            time,
            draws: Vec::with_capacity(64),
            lights: Vec::with_capacity(32),
            smoke: vec![],
            sun: Vec3::new(-0.54, 0.84, 0.39).normalize(),
            haze: 1.,
            lightmap: None,
        }
    }
}
#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
pub struct Object {
    info: [u32; 4],
    tint: Vec4,
}
#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
pub struct LightGrid {
    light: [[Vec4; 2]; 32],
    mask: [u32; 1024],
}
impl LightGrid {
    pub fn build(lights: &mut [PointLight], eye: Vec3) -> Self {
        let mut grid = Self::zeroed();
        if lights.len() > 32 {
            lights.select_nth_unstable_by(31, |a, b| {
                a.center
                    .distance_squared(eye)
                    .total_cmp(&b.center.distance_squared(eye))
            });
        }
        let cell = |w: Vec3| {
            ((w + Vec3::new(40., 0., 40.)) / 5.)
                .clamp(Vec3::ZERO, Vec3::new(15., 3., 15.))
                .as_uvec3()
        };
        for (i, l) in lights.iter().take(32).enumerate() {
            grid.light[i] = [l.center.extend(l.radius), l.color.extend(0.)];
            let lo = cell(l.center - Vec3::splat(l.radius));
            let hi = cell(l.center + Vec3::splat(l.radius));
            for y in lo.y..=hi.y {
                for z in lo.z..=hi.z {
                    for x in lo.x..=hi.x {
                        grid.mask[(x + z * 16 + y * 256) as usize] |= 1 << i;
                    }
                }
            }
        }
        grid
    }
}
#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
pub struct Frame {
    pub vp: Mat4,
    inv: Mat4,
    pub near_light: Mat4,
    pub far_light: Mat4,
    eye_time: Vec4,
    sun: Vec4,
    options: Vec4,
    params: Vec4,
    fog: [Vec4; 8],
}
impl Frame {
    pub fn new(
        scene: &Scene<'_>,
        width: u32,
        height: u32,
        quality: &super::Settings,
        srgb: bool,
    ) -> Self {
        let vp = scene.camera.vp(width as f32 / height as f32);
        let sun = scene.sun.normalize();
        let eye = scene.camera.eye;
        let light = |center: Vec3, r: f32| {
            let view = Mat4::look_at_rh(sun * 115., Vec3::ZERO, Vec3::Y);
            let pixel = 2. * r / quality.preset.shadow_size() as f32;
            let center = (view.transform_point3(center) / pixel).round() * pixel;
            Mat4::orthographic_rh(
                center.x - r,
                center.x + r,
                center.y - r,
                center.y + r,
                2.,
                245.,
            ) * view
        };
        let mut fog = [Vec4::ZERO; 8];
        let count = scene.smoke.len().min(8);
        fog[..count].copy_from_slice(&scene.smoke[..count]);
        Self {
            vp,
            inv: vp.inverse(),
            near_light: light(eye + scene.camera.look.forward() * 4., 16.),
            far_light: light(Vec3::ZERO, 58.),
            eye_time: eye.extend(scene.time),
            sun: sun.extend(
                scene
                    .lightmap
                    .filter(|&i| i < tide_assets::surface::BAKES.len())
                    .map_or(-1., |i| i as f32),
            ),
            options: Vec4::new(
                quality.preset as u8 as f32,
                quality.flags() as f32,
                quality.exposure,
                if srgb { 1. } else { 0. },
            ),
            params: Vec4::new(
                width as f32,
                height as f32,
                count as f32,
                scene.haze.clamp(0., 1.),
            ),
            fog,
        }
    }
}
pub struct Mesh {
    pub visibility: Option<super::visibility::Geometry>,
    pub rig: Rig,
    pub pose: Pose,
    pub v: Buffer,
    attribute_buffer: Buffer,
    pub attributes: wgpu::BindGroup,
    pub i: Buffer,
    pub count: u32,
    pub opaque: u32,
    center: Vec3,
    radius: f32,
    pub bytes: u64,
}
impl Mesh {
    pub fn new(d: &Device, mut m: Model, layout: &wgpu::BindGroupLayout) -> Self {
        let visibility = super::visibility::Geometry::create(d, &mut m);
        let overhead = visibility.as_ref().map_or(0, |v| v.bytes);
        let (geometry, attributes) = super::vertex::encode(&m.vertices);
        let vertex = bytemuck::cast_slice(&geometry);
        let table = bytemuck::cast_slice(&attributes);
        let index = bytemuck::cast_slice(&m.indices);
        let make = |label, data, usage| {
            d.create_buffer_init(&wgpu::util::BufferInitDescriptor {
                label: Some(label),
                contents: data,
                usage,
            })
        };
        let attribute_buffer = make("Surface and skin table", table, BufferUsages::STORAGE);
        let attributes =
            super::resources::group(d, layout, &[attribute_buffer.as_entire_binding()]);
        Self {
            attributes,
            attribute_buffer,
            v: make("Vertices", vertex, BufferUsages::VERTEX),
            i: make("Triangles", index, BufferUsages::INDEX),
            count: m.indices.len() as u32,
            opaque: m.opaque,
            pose: m.rig.rest_pose(),
            rig: m.rig,
            center: (m.max + m.min) * 0.5,
            radius: m.max.distance(m.min) * 0.5,
            bytes: (vertex.len() + index.len() + table.len()) as u64 + overhead,
            visibility,
        }
    }
    pub fn rebind(&mut self, d: &Device, layout: &wgpu::BindGroupLayout) {
        self.attributes =
            super::resources::group(d, layout, &[self.attribute_buffer.as_entire_binding()]);
    }
}
pub const MAX_OBJECTS: usize = 4096;
pub const MAX_TRANSFORMS: usize = 32768;
pub struct Batch {
    pub id: usize,
    pub start: u32,
    pub end: u32,
    pub casts: bool,
    pub visible: bool,
    pub transparent: bool,
}
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Pass {
    StaticShadow,
    DynamicShadow,
    Shadow,
    Opaque { indirect: bool },
    Transparent,
}
#[derive(Default)]
pub struct Lists {
    pub objects: Vec<Object>,
    pub palette: Vec<Mat4>,
    pub batches: Vec<Batch>,
    pub culled: u32,
}
impl Lists {
    pub fn build(&mut self, scene: &mut Scene<'_>, vp: Mat4, meshes: &mut [Mesh]) {
        self.objects.clear();
        self.palette.clear();
        self.batches.clear();
        self.culled = 0;
        let planes = [
            vp.row(3) + vp.row(0),
            vp.row(3) - vp.row(0),
            vp.row(3) + vp.row(1),
            vp.row(3) - vp.row(1),
            vp.row(2),
            vp.row(3) - vp.row(2),
        ]
        .map(|p| p / p.xyz().length());
        scene
            .draws
            .sort_unstable_by_key(|d| (d.first_person, d.id, d.casts));
        for item in &scene.draws {
            let Some(mesh) = meshes.get_mut(item.id) else {
                continue;
            };
            if self.objects.len() >= MAX_OBJECTS
                || self.palette.len() + mesh.rig.bindings.len() > MAX_TRANSFORMS
            {
                break;
            }
            let center = item.matrix.transform_point3(mesh.center);
            let radius = mesh.radius
                * item
                    .matrix
                    .x_axis
                    .length()
                    .max(item.matrix.y_axis.length())
                    .max(item.matrix.z_axis.length());
            let visible =
                item.first_person || planes.iter().all(|p| p.dot(center.extend(1.)) >= -radius);
            if !visible {
                self.culled += 1;
                if !item.casts {
                    continue;
                }
            }
            let transparent = item.tint.w < 0.999;
            let index = self.objects.len() as u32;
            self.objects.push(Object {
                info: [
                    self.palette.len() as u32,
                    item.first_person as u32,
                    item.unlit as u32,
                    0,
                ],
                tint: item.tint,
            });
            if let Some(pose) = item
                .prepared
                .as_ref()
                .filter(|p| p.world.len() == mesh.rig.nodes.len())
            {
                pose.palette(&mesh.rig, &mut self.palette);
            } else {
                mesh.pose.evaluate(&mesh.rig, item.animation, item.matrix);
                mesh.pose.palette(&mesh.rig, &mut self.palette);
            }
            if let Some(prev) = self.batches.last_mut().filter(|b| {
                b.id == item.id
                    && b.casts == item.casts
                    && b.visible == visible
                    && b.transparent == transparent
            }) {
                prev.end += 1
            } else {
                self.batches.push(Batch {
                    id: item.id,
                    start: index,
                    end: index + 1,
                    casts: item.casts,
                    visible,
                    transparent,
                })
            }
        }
    }
    /// The prepass and shadow cache consume one untransformed rigid level instance.
    /// Extra instances or a non-trivial pose must use the general path.
    pub fn environment(&self, meshes: &[Mesh]) -> Option<usize> {
        let b = self.batches.first()?;
        let m = &meshes[b.id];
        (b.visible
            && b.casts
            && b.start == 0
            && b.end == 1
            && !b.transparent
            && m.opaque >= 75_000
            && !m.rig.bindings.is_empty()
            && m.rig.bindings.len() == m.rig.nodes.len()
            && m.rig.clips.is_empty()
            // Blender keeps editable building, mountain and ground layers.
            // The prepass uses their vertices in world space. Check the
            // entire uploaded palette, including external pose overrides.
            && self.palette.get(..m.rig.bindings.len()).is_some_and(|group|
                group.iter().all(|matrix| *matrix == Mat4::IDENTITY))
            && self.objects[0].info[1] == 0)
            .then_some(b.id)
    }
    pub fn draw(&self, meshes: &[Mesh], pass: &mut RenderPass<'_>, kind: Pass) -> u32 {
        let mut calls = 0;
        let alpha = kind == Pass::Transparent;
        let indirect = matches!(kind, Pass::Opaque { indirect: true });
        for b in &self.batches {
            if !match kind {
                Pass::StaticShadow => b.casts && b.start == 0,
                Pass::DynamicShadow => b.casts && b.start != 0,
                Pass::Shadow => b.casts,
                _ => b.visible,
            } {
                continue;
            }
            let m = &meshes[b.id];
            let split = if b.transparent { 0 } else { m.opaque };
            let r = if alpha { split..m.count } else { 0..split };
            if r.is_empty() {
                continue;
            }
            pass.set_bind_group(2, &m.attributes, &[]);
            pass.set_vertex_buffer(0, m.v.slice(..));
            pass.set_index_buffer(m.i.slice(..), IndexFormat::Uint32);
            if indirect
                && b.start == 0
                && b.end == 1
                && let Some(g) = &m.visibility
            {
                pass.multi_draw_indexed_indirect_count(&g.args, 0, &g.totals, 0, g.capacity);
            } else {
                pass.draw_indexed(r, 0, b.start..b.end);
            }
            calls += 1
        }
        calls
    }
}
