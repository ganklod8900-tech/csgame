use super::resources::*;
use wgpu::*;
pub const HDR: TextureFormat = TextureFormat::Rgba16Float;
pub const AUX: TextureFormat = TextureFormat::Rgba8Unorm;
pub const DEPTH: TextureFormat = TextureFormat::Depth32Float;
pub struct Pipelines {
    pub global: BindGroupLayout,
    pub maps: BindGroupLayout,
    pub attributes: BindGroupLayout,
    pub depth_maps: BindGroup,
    pub post: BindGroupLayout,
    pub solid: RenderPipeline,
    pub prepass: RenderPipeline,
    pub sky: RenderPipeline,
    pub alpha: RenderPipeline,
    pub shadows: [RenderPipeline; 2],
    pub resolve: RenderPipeline,
}
fn pipeline_layout(device: &Device, layouts: &[&BindGroupLayout]) -> PipelineLayout {
    device.create_pipeline_layout(&PipelineLayoutDescriptor {
        label: Some("Tide"),
        bind_group_layouts: layouts,
        push_constant_ranges: &[],
    })
}
impl Pipelines {
    pub fn new(d: &Device, output: TextureFormat, src: &crate::shader::Source) -> Self {
        use ShaderStages as St;
        use TextureViewDimension::*;
        let f = St::FRAGMENT;
        let sampler = BindingType::Sampler(SamplerBindingType::Filtering);
        let global = layout(
            d,
            "Transforms and cluster grid",
            &[
                (St::VERTEX_FRAGMENT, buf(true)),
                (St::VERTEX, buf(false)),
                (St::VERTEX, buf(false)),
                (f, buf(false)),
            ],
        );
        let maps = layout(
            d,
            "PBR atlas",
            &[
                (f, tex(D2Array, false)),
                (f, tex(D2Array, false)),
                (f, tex(D2Array, false)),
                (f, tex(Cube, false)),
                (f, tex(D2Array, true)),
                (f, sampler),
                (f, BindingType::Sampler(SamplerBindingType::Comparison)),
                (f, tex(D2, false)),
            ],
        );
        let post = layout(
            d,
            "HDR inputs",
            &[
                (f, buf(true)),
                (f, tex(D2, false)),
                (f, tex(D2, false)),
                (f, tex(D2, true)),
                (f, sampler),
            ],
        );
        let [forward, resolve_shader] = src.modules(d);
        // Group 2 holds per-mesh data in both passes. Depth-only rendering
        // must not sample the shadow array while writing into it.
        let attributes = layout(d, "Vertex attributes", &[(St::VERTEX, buf(false))]);
        let no_maps = layout(d, "Depth-only pass", &[]);
        let depth_maps = group(d, &no_maps, &[]);
        let shadow_layout = pipeline_layout(d, &[&global, &no_maps, &attributes]);
        let draw_layout = pipeline_layout(d, &[&global, &maps, &attributes]);
        let sky_layout = pipeline_layout(d, &[&global, &maps]);
        let post_layout = pipeline_layout(d, &[&post]);
        let create = |entry: &str, alpha: bool| {
            let shadow = entry != "vertex";
            let targets = [
                Some(ColorTargetState {
                    format: HDR,
                    blend: alpha.then_some(BlendState::ALPHA_BLENDING),
                    write_mask: ColorWrites::ALL,
                }),
                Some(ColorTargetState {
                    format: AUX,
                    blend: None,
                    write_mask: if alpha {
                        ColorWrites::empty()
                    } else {
                        ColorWrites::ALL
                    },
                }),
            ];
            let bias = if shadow && entry != "prepass" {
                DepthBiasState {
                    constant: 2,
                    slope_scale: 1.85,
                    clamp: 0.,
                }
            } else {
                DepthBiasState::default()
            };
            d.create_render_pipeline(&RenderPipelineDescriptor {
                label: Some(entry),
                layout: Some(if shadow { &shadow_layout } else { &draw_layout }),
                vertex: VertexState {
                    module: &forward,
                    entry_point: Some(entry),
                    compilation_options: Default::default(),
                    buffers: &[super::vertex::layout()],
                },
                fragment: (!shadow).then_some(FragmentState {
                    module: &forward,
                    entry_point: Some("fragment"),
                    compilation_options: Default::default(),
                    targets: &targets,
                }),
                primitive: PrimitiveState {
                    cull_mode: None,
                    ..Default::default()
                },
                depth_stencil: Some(DepthStencilState {
                    format: DEPTH,
                    depth_write_enabled: !alpha,
                    depth_compare: CompareFunction::LessEqual,
                    stencil: Default::default(),
                    bias,
                }),
                multisample: Default::default(),
                multiview: None,
                cache: None,
            })
        };
        let solid = create("vertex", false);
        let alpha = create("vertex", true);
        let shadows = [create("shadow_near", false), create("shadow_far", false)];
        // Far-depth triangle shades uncovered pixels only, before blending
        // glass, smoke and the full-frame AA resolve.
        let sky = d.create_render_pipeline(&RenderPipelineDescriptor {
            label: Some("Coastal atmosphere"),
            layout: Some(&sky_layout),
            vertex: VertexState {
                module: &forward,
                entry_point: Some("horizon"),
                compilation_options: Default::default(),
                buffers: &[],
            },
            fragment: Some(FragmentState {
                module: &forward,
                entry_point: Some("atmosphere"),
                compilation_options: Default::default(),
                targets: &[Some(HDR.into()), Some(AUX.into())],
            }),
            primitive: PrimitiveState::default(),
            depth_stencil: Some(DepthStencilState {
                format: DEPTH,
                depth_write_enabled: false,
                depth_compare: CompareFunction::Equal,
                stencil: Default::default(),
                bias: Default::default(),
            }),
            multisample: Default::default(),
            multiview: None,
            cache: None,
        });
        let resolve = d.create_render_pipeline(&RenderPipelineDescriptor {
            label: Some("Tone mapping"),
            layout: Some(&post_layout),
            vertex: VertexState {
                module: &resolve_shader,
                entry_point: Some("vertex"),
                compilation_options: Default::default(),
                buffers: &[],
            },
            fragment: Some(FragmentState {
                module: &resolve_shader,
                entry_point: Some("fragment"),
                compilation_options: Default::default(),
                targets: &[Some(output.into())],
            }),
            primitive: Default::default(),
            depth_stencil: None,
            multisample: Default::default(),
            multiview: None,
            cache: None,
        });
        Self {
            global,
            maps,
            depth_maps,
            attributes,
            post,
            solid,
            prepass: create("prepass", false),
            sky,
            alpha,
            shadows,
            resolve,
        }
    }
}
pub struct Targets {
    pub hdr: TextureView,
    pub aux: TextureView,
    pub depth: TextureView,
    pub group: BindGroup,
}
impl Targets {
    pub fn new(device: &Device, pipelines: &Pipelines, w: u32, h: u32, uniform: &Buffer) -> Self {
        let hdr = color(device, "Radiance", w, h, HDR);
        let aux = color(device, "Normal and roughness", w, h, AUX);
        let depth = color(device, "Main depth", w, h, DEPTH);
        let sampler = device.create_sampler(&SamplerDescriptor {
            mag_filter: FilterMode::Linear,
            min_filter: FilterMode::Linear,
            ..Default::default()
        });
        use BindingResource as R;
        let group = group(
            device,
            &pipelines.post,
            &[
                uniform.as_entire_binding(),
                R::TextureView(&hdr),
                R::TextureView(&aux),
                R::TextureView(&depth),
                R::Sampler(&sampler),
            ],
        );
        Self {
            hdr,
            aux,
            depth,
            group,
        }
    }
}
pub fn materials(
    device: &Device,
    pipelines: &Pipelines,
    textures: &Textures,
    shadow: &Shadows,
) -> BindGroup {
    use BindingResource as R;
    group(
        device,
        &pipelines.maps,
        &[
            R::TextureView(&textures.surfaces.views[0]),
            R::TextureView(&textures.surfaces.views[1]),
            R::TextureView(&textures.surfaces.views[2]),
            R::TextureView(&textures.ibl),
            R::TextureView(&shadow.view),
            R::Sampler(&textures.sampler),
            R::Sampler(&textures.pcf),
            R::TextureView(&textures.surfaces.views[3]),
        ],
    )
}
