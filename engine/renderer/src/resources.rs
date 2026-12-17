use anyhow::{Context, Result, ensure};
use glam::Vec3;
use image::{RgbaImage, imageops::FilterType};
use rayon::prelude::*;
use std::path::Path;
use wgpu::*;

pub fn color(device: &Device, label: &str, w: u32, h: u32, format: TextureFormat) -> TextureView {
    texture(
        device,
        label,
        w,
        h,
        1,
        1,
        format,
        TextureUsages::RENDER_ATTACHMENT | TextureUsages::TEXTURE_BINDING,
    )
    .create_view(&Default::default())
}
#[allow(clippy::too_many_arguments)]
fn texture(
    device: &Device,
    label: &str,
    w: u32,
    h: u32,
    layers: u32,
    mips: u32,
    format: TextureFormat,
    usage: TextureUsages,
) -> Texture {
    device.create_texture(&TextureDescriptor {
        label: Some(label),
        size: Extent3d {
            width: w,
            height: h,
            depth_or_array_layers: layers,
        },
        mip_level_count: mips,
        sample_count: 1,
        dimension: TextureDimension::D2,
        format,
        usage,
        view_formats: &[],
    })
}
pub fn upload(q: &Queue, tex: &Texture, i: u32, level: u32, pixels: &RgbaImage) {
    let (width, height) = pixels.dimensions();
    q.write_texture(
        TexelCopyTextureInfo {
            texture: tex,
            mip_level: level,
            origin: Origin3d { x: 0, y: 0, z: i },
            aspect: TextureAspect::All,
        },
        pixels.as_raw(),
        TexelCopyBufferLayout {
            offset: 0,
            bytes_per_row: Some(4 * width),
            rows_per_image: Some(height),
        },
        Extent3d {
            width,
            height,
            depth_or_array_layers: 1,
        },
    )
}

pub fn load_layers(root: &Path, prefix: &str) -> Result<Vec<RgbaImage>> {
    (0..7usize)
        .into_par_iter()
        .map(|i| {
            let path = root.join(format!("textures/{prefix}_{i}.png"));
            let img = image::open(&path)
                .with_context(|| path.display().to_string())?
                .to_rgba8();
            ensure!(img.dimensions() == (512, 512), "Expected 512x512 texture");
            Ok(img)
        })
        .collect()
}
fn array(device: &Device, q: &Queue, images: Vec<RgbaImage>, name: &str) -> TextureView {
    let (w, h) = images[0].dimensions();
    let mips = 1 + w.ilog2();
    let tex = texture(
        device,
        name,
        w,
        h,
        images.len() as u32,
        mips,
        TextureFormat::Rgba8Unorm,
        TextureUsages::TEXTURE_BINDING | TextureUsages::COPY_DST,
    );
    for (i, mut pix) in images.into_iter().enumerate() {
        for level in 0..mips {
            upload(q, &tex, i as u32, level, &pix);
            if level < mips - 1 {
                pix = image::imageops::resize(
                    &pix,
                    (w >> (level + 1)).max(1),
                    (h >> (level + 1)).max(1),
                    FilterType::Triangle,
                )
            }
        }
    }
    tex.create_view(&Default::default())
}
fn probe(device: &Device, q: &Queue) -> TextureView {
    // Prefiltered sky / coastline directional radiance probe. +X,-X,+Y,-Y,+Z,-Z.
    let n = 64;
    let tex = texture(
        device,
        "Shore probe",
        n,
        n,
        6,
        7,
        TextureFormat::Rgba8Unorm,
        TextureUsages::TEXTURE_BINDING | TextureUsages::COPY_DST,
    );
    for face in 0..6 {
        for level in 0..7 {
            let width = n >> level;
            let img = RgbaImage::from_fn(width, width, |x, y| {
                let u = (x as f32 + 0.5) * 2. / width as f32 - 1.;
                let v = (y as f32 + 0.5) * 2. / width as f32 - 1.;
                let d = Vec3::from(match face {
                    0 => [1., -v, -u],
                    1 => [-1., -v, u],
                    2 => [u, 1., v],
                    3 => [u, -1., -v],
                    4 => [u, -v, 1.],
                    _ => [-u, -v, -1.],
                })
                .normalize();
                let haze = Vec3::new(0.88, 0.91, 0.97);
                let zenith = Vec3::new(0.118, 0.39, 0.78);
                let ground = Vec3::new(0.238, 0.211, 0.185);
                let environment = if d.y >= 0. {
                    haze.lerp(zenith, d.y.sqrt())
                } else {
                    ground.lerp(haze, (-18. * d.y.abs()).exp() * 0.52)
                };
                let sky = environment.lerp(Vec3::new(0.37, 0.42, 0.49), level as f32 / 7.);
                let rgb = (sky * 255.).as_uvec3();
                image::Rgba([rgb.x as u8, rgb.y as u8, rgb.z as u8, 255])
            });
            upload(q, &tex, face, level, &img)
        }
    }
    tex.create_view(&TextureViewDescriptor {
        dimension: Some(TextureViewDimension::Cube),
        ..Default::default()
    })
}

pub struct Textures {
    pub albedo: TextureView,
    pub detail: TextureView,
    pub baked: TextureView,
    pub ibl: TextureView,
    pub sampler: Sampler,
    pub pcf: Sampler,
}
impl Textures {
    pub fn new(device: &Device, q: &Queue, root: &Path) -> Result<Self> {
        let (alb, detail) = rayon::join(
            || load_layers(root, "albedo"),
            || load_layers(root, "detail"),
        );
        let light = match image::open(root.join("textures/caldera_light.png")) {
            Ok(l) => l.to_rgba8(),
            Err(_) => RgbaImage::from_pixel(1, 1, image::Rgba([255; 4])),
        };
        let sampler = device.create_sampler(&SamplerDescriptor {
            label: Some("Trilinear"),
            address_mode_u: AddressMode::Repeat,
            address_mode_v: AddressMode::Repeat,
            mag_filter: FilterMode::Linear,
            min_filter: FilterMode::Linear,
            mipmap_filter: FilterMode::Linear,
            anisotropy_clamp: 4,
            ..Default::default()
        });
        let pcf = device.create_sampler(&SamplerDescriptor {
            label: Some("Sun PCF"),
            compare: Some(CompareFunction::LessEqual),
            mag_filter: FilterMode::Linear,
            min_filter: FilterMode::Linear,
            ..Default::default()
        });
        Ok(Self {
            albedo: array(device, q, alb?, "Albedo"),
            detail: array(device, q, detail?, "Packed NM/R/M"),
            baked: array(device, q, vec![light], "Baked sky visibility"),
            ibl: probe(device, q),
            sampler,
            pcf,
        })
    }
}
pub struct DepthArray {
    pub tex: Texture,
    pub slices: [TextureView; 2],
}
impl DepthArray {
    fn new(device: &Device, size: u32, usage: TextureUsages) -> Self {
        let tex = texture(
            device,
            "Sun cascades",
            size,
            size,
            2,
            1,
            TextureFormat::Depth32Float,
            TextureUsages::RENDER_ATTACHMENT | usage,
        );
        let slices = std::array::from_fn(|i| {
            tex.create_view(&TextureViewDescriptor {
                dimension: Some(TextureViewDimension::D2),
                base_array_layer: i as u32,
                array_layer_count: Some(1),
                ..Default::default()
            })
        });
        Self { tex, slices }
    }
}
pub struct ShadowCache {
    pub depth: DepthArray,
    pub keys: [Option<(usize, glam::Mat4)>; 2],
}
pub struct Shadows {
    pub output: DepthArray,
    pub cache: Option<ShadowCache>,
    pub view: TextureView,
    pub size: u32,
}
impl Shadows {
    pub fn new(device: &Device, size: u32) -> Self {
        let output = DepthArray::new(
            device,
            size,
            TextureUsages::TEXTURE_BINDING | TextureUsages::COPY_DST,
        );
        let view = output.tex.create_view(&Default::default());
        Self {
            output,
            cache: None,
            view,
            size,
        }
    }
    pub fn cache(&mut self, device: &Device) -> &mut ShadowCache {
        self.cache.get_or_insert_with(|| ShadowCache {
            depth: DepthArray::new(device, self.size, TextureUsages::COPY_SRC),
            keys: [None; 2],
        })
    }
    pub fn invalidate(&mut self, id: usize) {
        if let Some(cache) = &mut self.cache {
            for k in &mut cache.keys {
                if k.is_some_and(|(mesh, _)| mesh == id) {
                    *k = None;
                }
            }
        }
    }
}
pub fn group(
    device: &Device,
    layout: &BindGroupLayout,
    items: &[BindingResource<'_>],
) -> BindGroup {
    let entries: Vec<_> = items
        .iter()
        .cloned()
        .enumerate()
        .map(|(i, resource)| BindGroupEntry {
            binding: i as u32,
            resource,
        })
        .collect();
    device.create_bind_group(&BindGroupDescriptor {
        label: Some("Tide resources"),
        layout,
        entries: &entries,
    })
}
pub fn layout(
    device: &Device,
    label: &str,
    entries: &[(ShaderStages, BindingType)],
) -> BindGroupLayout {
    let entries = entries
        .iter()
        .enumerate()
        .map(|(i, (visibility, ty))| BindGroupLayoutEntry {
            binding: i as u32,
            visibility: *visibility,
            ty: *ty,
            count: None,
        })
        .collect::<Vec<_>>();
    device.create_bind_group_layout(&BindGroupLayoutDescriptor {
        label: Some(label),
        entries: &entries,
    })
}
pub fn tex(dimension: TextureViewDimension, depth: bool) -> BindingType {
    BindingType::Texture {
        sample_type: if depth {
            TextureSampleType::Depth
        } else {
            TextureSampleType::Float { filterable: true }
        },
        view_dimension: dimension,
        multisampled: false,
    }
}
pub fn buf(uniform: bool) -> BindingType {
    BindingType::Buffer {
        ty: if uniform {
            BufferBindingType::Uniform
        } else {
            BufferBindingType::Storage { read_only: true }
        },
        has_dynamic_offset: false,
        min_binding_size: None,
    }
}
pub fn buffer(device: &Device, label: &str, bytes: u64, usage: BufferUsages) -> Buffer {
    device.create_buffer(&BufferDescriptor {
        label: Some(label),
        size: bytes,
        usage: usage | BufferUsages::COPY_DST,
        mapped_at_creation: false,
    })
}
