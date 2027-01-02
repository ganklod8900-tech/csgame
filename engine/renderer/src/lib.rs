//! Tide renderer. Window surface, GPU scene, HDR, GUI and timing are independent of match rules.
mod memory;
mod pipelines;
mod pointer;
mod resources;
mod scene;
mod shader;
mod streaming;
pub use streaming::Residency;
mod timing;
mod vertex;
mod visibility;
use anyhow::{Context, Result, ensure};
use egui_wgpu::ScreenDescriptor;
use pipelines::*;
use resources::*;
pub use scene::{Draw, PointLight, Scene};
use scene::{Frame, LightGrid, Lists, MAX_OBJECTS, MAX_TRANSFORMS, Mesh, Object, Pass};
use serde::{Deserialize, Serialize};
use std::{mem::size_of, path::Path, sync::Arc};
use tide_assets::Model;
use timing::Timer;
use wgpu::*;
use winit::{event::WindowEvent, window::Window};

#[derive(Clone, Copy, Default, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[repr(u8)]
pub enum Preset {
    Competitive,
    Low,
    #[default]
    Medium,
    High,
    Ultra,
}
impl Preset {
    pub const ALL: [Self; 5] = [
        Self::Competitive,
        Self::Low,
        Self::Medium,
        Self::High,
        Self::Ultra,
    ];
    fn shadow_size(self) -> u32 {
        match self {
            Self::Low => 512,
            Self::Competitive | Self::Medium => 1024,
            Self::High => 2048,
            Self::Ultra => 3072,
        }
    }
}
#[derive(Clone, Copy, Debug, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct Settings {
    pub preset: Preset,
    pub vsync: bool,
    pub exposure: f32,
    pub aa: bool,
    pub ao: bool,
    pub reflections: bool,
    pub bloom: bool,
    pub gpu_culling: bool,
    pub cache_shadows: bool,
}
impl Default for Settings {
    fn default() -> Self {
        Self::preset(Preset::Medium)
    }
}
impl Settings {
    pub fn preset(preset: Preset) -> Self {
        let n = preset as u8;
        Self {
            preset,
            vsync: false,
            exposure: 0.85,
            aa: n >= 1,
            ao: n >= 2,
            reflections: n >= 3,
            bloom: n >= 3,
            gpu_culling: true,
            cache_shadows: n <= 2,
        }
    }
    fn flags(&self) -> u32 {
        self.aa as u32
            | ((self.ao as u32) << 1)
            | ((self.reflections as u32) << 2)
            | ((self.bloom as u32) << 3)
    }
}
#[derive(Clone, Copy, Default, Debug)]
pub struct Stats {
    pub calls: u32,
    pub gpu_ms: Option<f32>,
    pub culled: u32,
    pub cells: [u32; 3],
    pub cached_cascades: u8,
    pub mesh_bytes: u64,
    pub textures: Residency,
    pub local_bytes: Option<u64>,
    pub allocated_bytes: Option<u64>,
}
/// Read the final native-size framebuffer, including any UI, after rendering.
pub enum Readback<'a> {
    Image(&'a Path),
    Rgba {
        pixels: &'a mut Vec<u8>,
        size: (u32, u32),
    },
}
pub struct Graphics {
    pub window: Arc<Window>,
    pub adapter: String,
    pub settings: Settings,
    pub stats: Stats,
    surface: Surface<'static>,
    config: SurfaceConfiguration,
    device: Device,
    queue: Queue,
    pub gui: egui::Context,
    ui: egui_winit::State,
    pointer: pointer::Pointer,
    overlay: egui_wgpu::Renderer,
    pipelines: Pipelines,
    shaders: Option<shader::Live>,
    targets: Targets,
    textures: Textures,
    shadow: Shadows,
    global: BindGroup,
    maps: BindGroup,
    transforms: Buffer,
    instances: Buffer,
    frame: Buffer,
    lights: Buffer,
    meshes: Vec<Mesh>,
    lists: Lists,
    timer: Option<Timer>,
    movie_readback: Option<Buffer>,
    culling: Option<visibility::Culling>,
    memory: memory::Memory,
    last_memory_poll: Option<std::time::Instant>,
}
fn present_mode(vsync: bool) -> PresentMode {
    if vsync {
        PresentMode::AutoVsync
    } else {
        PresentMode::AutoNoVsync
    }
}

// The window integration owns zoom. Set it before egui-winit computes the
// logical screen rectangle and before any UI pass. Context::set_zoom_factor
// instead schedules a rescale of the *previous* frame's input rectangle. On
// frame zero that rectangle is unbounded, and on resize it has the old size.
fn fit_overlay(ctx: &egui::Context, scale: f32) {
    ctx.options_mut(|options| {
        options.zoom_with_keyboard = false;
        options.zoom_factor = scale;
    });
}

impl Graphics {
    /// Fit a logical UI canvas to the current physical viewport, compensating
    /// for native monitor DPI exactly once in egui-winit.
    pub fn fit_interface(&mut self, width: f32, height: f32, minimum: f32) {
        let size = self.window.inner_size();
        if size.width == 0 || size.height == 0 {
            return;
        }
        let pixels = (size.width as f32 / width)
            .min(size.height as f32 / height)
            .clamp(minimum, 1.55);
        fit_overlay(&self.gui, pixels / self.window.scale_factor() as f32);
        if let Some(motion) = self.pointer.on_scale(pixels) {
            let _ = self.ui.on_window_event(&self.window, &motion);
        }
    }

    pub fn new(window: Arc<Window>, root: &Path, settings: Settings) -> Result<Self> {
        let backends = match std::env::var("WGPU_BACKEND").as_deref() {
            Ok("vulkan") => Backends::VULKAN,
            Ok("dx12") => Backends::DX12,
            _ => Backends::DX12 | Backends::VULKAN,
        };
        let instance = Instance::new(&InstanceDescriptor {
            backends,
            ..Default::default()
        });
        let surface = instance.create_surface(window.clone())?;
        let adapter = pollster::block_on(instance.request_adapter(&RequestAdapterOptions {
            power_preference: PowerPreference::HighPerformance,
            compatible_surface: Some(&surface),
            force_fallback_adapter: false,
        }))
        .context("No compatible Vulkan or DirectX 12 adapter")?;
        let info = adapter.get_info();
        let name = format!("{} · {:?} · {}", info.name, info.backend, info.driver_info);
        tracing::info!(adapter=%name,"GPU selected");
        let (device, queue) = pollster::block_on(adapter.request_device(&DeviceDescriptor {
            label: Some("Tide"),
            required_features: adapter.features()
                & (Features::TIMESTAMP_QUERY
                    | Features::TIMESTAMP_QUERY_INSIDE_ENCODERS
                    | Features::MULTI_DRAW_INDIRECT_COUNT),
            memory_hints: MemoryHints::Performance,
            ..Default::default()
        }))?;
        let caps = surface.get_capabilities(&adapter);
        let size = window.inner_size();
        let mut config = surface
            .get_default_config(&adapter, size.width.max(1), size.height.max(1))
            .context("Unsupported swap chain")?;
        if let Some(format) = caps
            .formats
            .iter()
            .find(|&&x| matches!(x, TextureFormat::Bgra8Unorm | TextureFormat::Rgba8Unorm))
        {
            config.format = *format
        }
        config.present_mode = present_mode(settings.vsync);
        config.desired_maximum_frame_latency = 1;
        config.usage |= caps.usages & TextureUsages::COPY_SRC;
        surface.configure(&device, &config);
        let shaders = shader::Live::open();
        let pipelines = if let Some(files) = &shaders {
            let new = files
                .build(&device, config.format)
                .context("initial TIDE_SHADER_DIR build")?;
            tracing::info!("loaded development shaders");
            new
        } else {
            Pipelines::new(&device, config.format, &shader::Source::default())
        };
        let frame = buffer(
            &device,
            "Frame parameters",
            size_of::<Frame>() as u64,
            BufferUsages::UNIFORM,
        );
        let transforms = buffer(
            &device,
            "Skin palette",
            (MAX_TRANSFORMS * 64) as u64,
            BufferUsages::STORAGE,
        );
        let instances = buffer(
            &device,
            "Draw instances",
            (MAX_OBJECTS * size_of::<Object>()) as u64,
            BufferUsages::VERTEX,
        );
        let lights = buffer(
            &device,
            "Light clusters",
            size_of::<LightGrid>() as u64,
            BufferUsages::STORAGE,
        );
        let global = group(
            &device,
            &pipelines.global,
            &[
                frame.as_entire_binding(),
                transforms.as_entire_binding(),
                lights.as_entire_binding(),
            ],
        );
        let textures = Textures::new(&device, &queue, root)?;
        let shadow = Shadows::new(&device, settings.preset.shadow_size());
        let maps = materials(&device, &pipelines, &textures, &shadow);
        let targets = Targets::new(&device, &pipelines, config.width, config.height, &frame);
        let gui = egui::Context::default();
        // On software adapters a single presentation may exceed egui's
        // 800 ms click window. The pointer events are timed per UI frame.
        if info.device_type == DeviceType::Cpu {
            gui.options_mut(|o| o.input_options.max_click_duration = 3.);
        }
        let ui = egui_winit::State::new(
            gui.clone(),
            egui::ViewportId::ROOT,
            &window,
            Some(window.scale_factor() as f32),
            None,
            None,
        );
        let overlay = egui_wgpu::Renderer::new(&device, config.format, Default::default());
        let timer = Timer::new(&device, &queue);
        let culling = visibility::Culling::new(&device);
        Ok(Self {
            window,
            adapter: name,
            settings,
            stats: Default::default(),
            surface,
            config,
            device,
            queue,
            gui,
            ui,
            pointer: pointer::Pointer::default(),
            overlay,
            pipelines,
            shaders,
            movie_readback: None,
            targets,
            textures,
            shadow,
            global,
            maps,
            transforms,
            instances,
            frame,
            lights,
            meshes: vec![],
            lists: Default::default(),
            timer,
            culling,
            memory: memory::Memory::new(&info),
            last_memory_poll: None,
        })
    }
    pub fn event(&mut self, ev: &WindowEvent) -> bool {
        if let Some(motion) = self.pointer.before(&self.window, ev) {
            let _ = self.ui.on_window_event(&self.window, &motion);
        }
        self.ui.on_window_event(&self.window, ev).consumed
    }
    pub fn resize(&mut self, width: u32, height: u32) {
        if width == 0 || height == 0 {
            return;
        }
        for mesh in &mut self.meshes {
            if let Some(g) = mesh.visibility.as_mut() {
                g.group = None;
            }
        }
        self.config.width = width;
        self.config.height = height;
        self.surface.configure(&self.device, &self.config);
        self.targets = Targets::new(&self.device, &self.pipelines, width, height, &self.frame);
    }
    pub fn add(&mut self, model: Model) -> usize {
        let id = self.meshes.len();
        let m = Mesh::new(&self.device, model, &self.pipelines.attributes);
        self.stats.mesh_bytes += m.bytes;
        self.meshes.push(m);
        id
    }
    pub fn replace(&mut self, id: usize, m: Model) {
        if let Some(old) = self.meshes.get_mut(id) {
            self.shadow.invalidate(id);
            let new = Mesh::new(&self.device, m, &self.pipelines.attributes);
            self.stats.mesh_bytes = self.stats.mesh_bytes - old.bytes + new.bytes;
            *old = new;
        }
    }
    pub fn rig(&self, id: usize) -> &tide_animation::Rig {
        &self.meshes[id].rig
    }
    pub fn aspect(&self) -> f32 {
        self.config.width as f32 / self.config.height as f32
    }
    fn edit_shaders(&mut self) {
        let Some(files) = &mut self.shaders else {
            return;
        };
        if !files.changed() {
            return;
        }
        let device = &self.device;
        let cfg = &self.config;
        let next = match files.build(device, cfg.format) {
            Ok(p) => p,
            Err(e) => {
                tracing::error!("shader update rejected: {e:#}");
                return;
            }
        };
        self.global = group(
            device,
            &next.global,
            &[
                self.frame.as_entire_binding(),
                self.transforms.as_entire_binding(),
                self.lights.as_entire_binding(),
            ],
        );
        self.maps = materials(device, &next, &self.textures, &self.shadow);
        self.targets = Targets::new(device, &next, cfg.width, cfg.height, &self.frame);
        if let Some(cache) = &mut self.shadow.cache {
            cache.keys = [None; 2];
        }
        for mesh in &mut self.meshes {
            mesh.rebind(device, &next.attributes);
        }
        self.pipelines = next;
        tracing::info!("updated shading pipelines");
    }
    /// Called once by capture/benchmark paths before timing the first frame.
    pub fn prewarm(&mut self) -> Result<()> {
        self.update_textures(true)
    }
    fn update_textures(&mut self, block: bool) -> Result<()> {
        if self.textures.surfaces.step(&self.queue, block)? {
            self.maps = materials(&self.device, &self.pipelines, &self.textures, &self.shadow);
        }
        self.stats.textures = self.textures.surfaces.stats();
        Ok(())
    }
    pub fn draw(
        &mut self,
        scene: &mut Scene<'_>,
        ui: impl FnMut(&egui::Context),
        capture: Option<&Path>,
    ) -> Result<bool> {
        self.draw_to(scene, ui, capture.map(Readback::Image))
    }
    pub fn draw_to(
        &mut self,
        scene: &mut Scene<'_>,
        ui: impl FnMut(&egui::Context),
        capture: Option<Readback<'_>>,
    ) -> Result<bool> {
        self.edit_shaders();
        self.update_textures(false)?;
        let cfg = &mut self.config;
        let d = &self.device;
        let q = &self.queue;
        if cfg.present_mode != present_mode(self.settings.vsync) {
            cfg.present_mode = present_mode(self.settings.vsync);
            self.surface.configure(d, cfg)
        }
        if self.shadow.size != self.settings.preset.shadow_size() {
            self.shadow = Shadows::new(d, self.settings.preset.shadow_size());
            self.maps = materials(d, &self.pipelines, &self.textures, &self.shadow);
        }
        let output = match self.surface.get_current_texture() {
            Ok(frame) => frame,
            Err(SurfaceError::Timeout) => return Ok(false),
            Err(SurfaceError::Outdated | SurfaceError::Lost) => {
                self.surface.configure(d, cfg);
                return Ok(false);
            }
            Err(e) => return Err(e.into()),
        };
        let view = output.texture.create_view(&Default::default());
        let raw = self.ui.take_egui_input(&self.window);
        let full = self.gui.run(raw, ui);
        self.ui
            .handle_platform_output(&self.window, full.platform_output);
        let jobs = self.gui.tessellate(full.shapes, full.pixels_per_point);
        let screen = ScreenDescriptor {
            size_in_pixels: [cfg.width, cfg.height],
            pixels_per_point: full.pixels_per_point,
        };
        for (id, delta) in &full.textures_delta.set {
            self.overlay.update_texture(d, q, *id, delta)
        }
        let mut e = d.create_command_encoder(&CommandEncoderDescriptor {
            label: Some("Tide frame"),
        });
        let extra = self.overlay.update_buffers(d, q, &mut e, &jobs, &screen);
        let f = Frame::new(
            scene,
            cfg.width,
            cfg.height,
            &self.settings,
            cfg.format.is_srgb(),
        );
        self.lists.build(scene, f.vp, &mut self.meshes);
        q.write_buffer(&self.frame, 0, bytemuck::bytes_of(&f));
        q.write_buffer(
            &self.lights,
            0,
            bytemuck::bytes_of(&LightGrid::build(&mut scene.lights, scene.camera.eye)),
        );
        q.write_buffer(
            &self.transforms,
            0,
            bytemuck::cast_slice(&self.lists.palette),
        );
        q.write_buffer(
            &self.instances,
            0,
            bytemuck::cast_slice(&self.lists.objects),
        );
        let _ = d.poll(PollType::Poll);
        if let Some(timer) = &mut self.timer {
            timer.poll();
            self.stats.gpu_ms = timer.last.take();
            timer.begin(&mut e);
        }
        if self
            .last_memory_poll
            .is_none_or(|t| t.elapsed().as_secs_f32() >= 1.)
        {
            self.stats.local_bytes = self.memory.used();
            self.stats.allocated_bytes = d
                .generate_allocator_report()
                .map(|r| r.total_allocated_bytes);
            self.last_memory_poll = Some(std::time::Instant::now());
        }
        if let Some(c) = &mut self.culling {
            c.poll();
            self.stats.cells = c.last;
        }
        let mut calls = 0;
        let level = self.lists.environment(&self.meshes);
        let mut timestamps = self.timer.as_ref().and_then(|t| t.writes(true));
        self.stats.cached_cascades = 0;
        let mut sun_pass =
            |encoder: &mut CommandEncoder, layer: usize, view: &TextureView, kind: Pass| {
                let mut depth = depth_attachment(view);
                if kind == Pass::DynamicShadow {
                    depth.depth_ops.as_mut().unwrap().load = LoadOp::Load;
                }
                let mut pass = encoder.begin_render_pass(&RenderPassDescriptor {
                    label: Some("Sun shadow"),
                    color_attachments: &[],
                    depth_stencil_attachment: Some(depth),
                    timestamp_writes: timestamps.take(),
                    occlusion_query_set: None,
                });
                pass.set_pipeline(&self.pipelines.shadows[layer]);
                pass.set_bind_group(0, &self.global, &[]);
                pass.set_bind_group(1, &self.pipelines.depth_maps, &[]);
                pass.set_vertex_buffer(1, self.instances.slice(..));
                self.lists.draw(&self.meshes, &mut pass, kind)
            };
        let shadow_kind = if self.settings.cache_shadows
            && let Some(id) = level
        {
            let cache = self.shadow.cache(d);
            for (layer, matrix) in [f.near_light, f.far_light].into_iter().enumerate() {
                let key = Some((id, matrix));
                if cache.keys[layer] != key {
                    calls += sun_pass(
                        &mut e,
                        layer,
                        &cache.depth.slices[layer],
                        Pass::StaticShadow,
                    );
                    cache.keys[layer] = key;
                } else {
                    self.stats.cached_cascades += 1;
                }
            }
            let src = &self.shadow.cache.as_ref().unwrap().depth.tex;
            let dst = &self.shadow.output.tex;
            e.copy_texture_to_texture(src.as_image_copy(), dst.as_image_copy(), dst.size());
            Pass::DynamicShadow
        } else {
            if !self.settings.cache_shadows {
                self.shadow.cache = None;
            }
            Pass::Shadow
        };
        for (layer, slice) in self.shadow.output.slices.iter().enumerate() {
            calls += sun_pass(&mut e, layer, slice, shadow_kind);
        }
        let mut indirect = false;
        if self.settings.gpu_culling
            && let Some(c) = &self.culling
            && let Some(id) = level
            && self.meshes[id].visibility.is_some()
        {
            c.encode(
                d,
                &mut e,
                &mut self.meshes[id],
                visibility::Task {
                    frame: &self.frame,
                    transforms: &self.global,
                    instances: &self.instances,
                    depth_maps: &self.pipelines.depth_maps,
                    depth: &self.targets.depth,
                    prepass: &self.pipelines.prepass,
                    width: cfg.width,
                    height: cfg.height,
                },
            );
            indirect = true;
            calls += 1;
        } else {
            self.stats.cells = [0; 3];
        }
        {
            let tgt = &self.targets;
            let mut depth = depth_attachment(&tgt.depth);
            if indirect {
                depth.depth_ops.as_mut().unwrap().load = LoadOp::Load;
            }
            let mut pass = e.begin_render_pass(&RenderPassDescriptor {
                label: Some("Clustered forward"),
                color_attachments: &[
                    Some(attachment(
                        &tgt.hdr,
                        Color {
                            r: 0.52,
                            g: 0.84,
                            b: 1.,
                            a: 1.,
                        },
                    )),
                    Some(attachment(&tgt.aux, Color::BLACK)),
                ],
                depth_stencil_attachment: Some(depth),
                timestamp_writes: None,
                occlusion_query_set: None,
            });
            pass.set_bind_group(0, &self.global, &[]);
            pass.set_bind_group(1, &self.maps, &[]);
            pass.set_vertex_buffer(1, self.instances.slice(..));
            pass.set_pipeline(&self.pipelines.solid);
            calls += self
                .lists
                .draw(&self.meshes, &mut pass, Pass::Opaque { indirect });
            pass.set_pipeline(&self.pipelines.sky);
            pass.draw(0..3, 0..1);
            calls += 1;
            pass.set_pipeline(&self.pipelines.alpha);
            calls += self.lists.draw(&self.meshes, &mut pass, Pass::Transparent);
        }
        {
            let mut pass = e.begin_render_pass(&RenderPassDescriptor {
                label: Some("Post and HUD"),
                color_attachments: &[Some(attachment(&view, Color::BLACK))],
                depth_stencil_attachment: None,
                timestamp_writes: self.timer.as_ref().and_then(|t| t.writes(false)),
                occlusion_query_set: None,
            });
            pass.set_pipeline(&self.pipelines.resolve);
            pass.set_bind_group(0, &self.targets.group, &[]);
            pass.draw(0..3, 0..1);
            self.overlay
                .render(&mut pass.forget_lifetime(), &jobs, &screen);
        }
        if let Some(timer) = &self.timer {
            timer.copy(&mut e)
        }
        let pitch = (cfg.width * 4).div_ceil(256) * 256;
        let download = if capture.is_some() {
            ensure!(
                matches!(
                    cfg.format,
                    TextureFormat::Bgra8Unorm
                        | TextureFormat::Bgra8UnormSrgb
                        | TextureFormat::Rgba8Unorm
                        | TextureFormat::Rgba8UnormSrgb
                ),
                "Framebuffer capture requires RGBA8 or BGRA8"
            );
            ensure!(
                cfg.usage.contains(TextureUsages::COPY_SRC),
                "Screenshot unavailable on this swap chain"
            );
            let size = u64::from(pitch) * u64::from(cfg.height);
            let b = self
                .movie_readback
                .take()
                .filter(|b| b.size() == size)
                .unwrap_or_else(|| {
                    d.create_buffer(&BufferDescriptor {
                        label: Some("Framebuffer readback"),
                        size,
                        usage: BufferUsages::COPY_DST | BufferUsages::MAP_READ,
                        mapped_at_creation: false,
                    })
                });
            e.copy_texture_to_buffer(
                output.texture.as_image_copy(),
                TexelCopyBufferInfo {
                    buffer: &b,
                    layout: TexelCopyBufferLayout {
                        offset: 0,
                        bytes_per_row: Some(pitch),
                        rows_per_image: Some(cfg.height),
                    },
                },
                output.texture.size(),
            );
            Some(b)
        } else {
            None
        };
        q.submit(extra.into_iter().chain([e.finish()]));
        if indirect && let Some(c) = &mut self.culling {
            c.schedule()
        }
        if let Some(t) = &mut self.timer {
            t.schedule()
        }
        self.window.pre_present_notify();
        output.present();
        for id in &full.textures_delta.free {
            self.overlay.free_texture(id)
        }
        self.stats.calls = calls + 1 + jobs.len() as u32;
        self.stats.culled = self.lists.culled;
        if let (Some(target), Some(b)) = (capture, download) {
            let (tx, rx) = std::sync::mpsc::channel();
            b.slice(..).map_async(MapMode::Read, move |res| {
                let _ = tx.send(res);
            });
            d.poll(PollType::wait_indefinitely())?;
            rx.recv()??;
            let bytes = b.slice(..).get_mapped_range();
            let mut still = Vec::new();
            let (data, path) = match target {
                Readback::Image(path) => (&mut still, Some(path)),
                Readback::Rgba { pixels, size } => {
                    ensure!(
                        size == (cfg.width, cfg.height),
                        "Export resolution changed from {size:?} to {}x{}",
                        cfg.width,
                        cfg.height
                    );
                    (pixels, None)
                }
            };
            data.clear();
            data.reserve(cfg.width as usize * cfg.height as usize * 4);
            for row in bytes.chunks_exact(pitch as usize) {
                data.extend_from_slice(&row[..cfg.width as usize * 4]);
            }
            if matches!(
                cfg.format,
                TextureFormat::Bgra8Unorm | TextureFormat::Bgra8UnormSrgb
            ) {
                for px in data.as_chunks_mut::<4>().0 {
                    px.swap(0, 2)
                }
            }
            drop(bytes);
            b.unmap();
            if let Some(path) = path {
                image::save_buffer(path, data, cfg.width, cfg.height, image::ColorType::Rgba8)?;
            } else {
                self.movie_readback = Some(b);
            }
        }
        Ok(true)
    }
}
fn attachment(view: &TextureView, c: Color) -> RenderPassColorAttachment<'_> {
    RenderPassColorAttachment {
        view,
        depth_slice: None,
        resolve_target: None,
        ops: Operations {
            load: LoadOp::Clear(c),
            store: StoreOp::Store,
        },
    }
}
fn depth_attachment(view: &TextureView) -> RenderPassDepthStencilAttachment<'_> {
    RenderPassDepthStencilAttachment {
        view,
        depth_ops: Some(Operations {
            load: LoadOp::Clear(1.),
            store: StoreOp::Store,
        }),
        stencil_ops: None,
    }
}

#[cfg(test)]
mod overlay_tests {
    use super::fit_overlay;
    use egui::{Context, Pos2, RawInput, Rect, ViewportId, vec2};

    #[test]
    fn first_frame_resize_and_dpi_switch_use_current_extents() {
        let ctx = Context::default();
        for (width, height, dpi, scale) in [
            (1600., 900., 1., 1.395),
            (800., 450., 1., 0.698),
            (1920., 1080., 1.5, 1.55),
            (2560., 1440., 2., 1.55),
            (1280., 720., 1.25, 1.116),
        ] {
            fit_overlay(&ctx, scale / dpi);
            let pixels = vec2(width, height);
            // Reproduce how egui-winit converts the physical window dimensions.
            let units = pixels / (dpi * ctx.zoom_factor());
            let mut input = RawInput {
                screen_rect: Some(Rect::from_min_size(Pos2::ZERO, units)),
                ..Default::default()
            };
            input
                .viewports
                .get_mut(&ViewportId::ROOT)
                .unwrap()
                .native_pixels_per_point = Some(dpi);
            let response = ctx.run(input, |ui| {
                let density = ui.pixels_per_point();
                let raw = ui.input(|i| i.content_rect().size()) * density;
                assert!((raw - pixels).length() < 0.01, "{pixels:?} vs {raw:?}");
                // Context::content_rect snaps to egui's point grid. Compare
                // the snapped layout at the physical framebuffer precision.
                let extent = ui.content_rect().size() * density;
                assert_eq!(extent.round(), pixels);
            });
            assert!((response.pixels_per_point - scale).abs() < 1e-5);
        }
    }
}
