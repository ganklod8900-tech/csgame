//! Opt-in WGSL iteration for a developer's local checkout. Shipped clients
//! use embedded WGSL. A failed edit must not replace any live pipeline.
use crate::pipelines::Pipelines;
use anyhow::{Context, Result, bail, ensure};
use std::{
    borrow::Cow,
    path::PathBuf,
    time::{Duration, Instant},
};
use tide_assets::Watch;
use wgpu::{
    Device, ErrorFilter, ShaderModule, ShaderModuleDescriptor, ShaderSource, TextureFormat,
};

pub struct Source {
    forward: Cow<'static, str>,
    resolve: Cow<'static, str>,
}
impl Default for Source {
    fn default() -> Self {
        Self {
            forward: Cow::Borrowed(include_str!("../../../shaders/forward.wgsl")),
            resolve: Cow::Borrowed(include_str!("../../../shaders/resolve.wgsl")),
        }
    }
}
impl Source {
    pub fn modules(&self, d: &Device) -> [ShaderModule; 2] {
        [
            ("forward.wgsl", &self.forward),
            ("resolve.wgsl", &self.resolve),
        ]
        .map(|(label, source)| {
            d.create_shader_module(ShaderModuleDescriptor {
                label: Some(label),
                source: ShaderSource::Wgsl(Cow::Borrowed(source)),
            })
        })
    }
}
pub struct Live {
    files: [Watch; 2],
    last: Instant,
}
impl Live {
    pub fn open() -> Option<Self> {
        let folder = PathBuf::from(std::env::var_os("TIDE_SHADER_DIR")?);
        Some(Self {
            files: ["forward.wgsl", "resolve.wgsl"].map(|s| Watch::new(folder.join(s))),
            last: Instant::now(),
        })
    }
    pub fn changed(&mut self) -> bool {
        if self.last.elapsed() < Duration::from_millis(420) {
            return false;
        }
        self.last = Instant::now();
        self.files[0].changed() | self.files[1].changed()
    }
    pub fn build(&self, device: &Device, format: TextureFormat) -> Result<Pipelines> {
        let read = |file: &Watch| -> Result<_> {
            let src = std::fs::read_to_string(&file.file)
                .with_context(|| file.file.display().to_string())?;
            ensure!(src.len() < 1024 * 1024, "WGSL source exceeds 1 MiB");
            Ok(Cow::Owned(src))
        };
        let source = Source {
            forward: read(&self.files[0])?,
            resolve: read(&self.files[1])?,
        };
        device.push_error_scope(ErrorFilter::Validation);
        let pipelines = Pipelines::new(device, format, &source);
        if let Some(error) = pollster::block_on(device.pop_error_scope()) {
            bail!("{error}");
        }
        Ok(pipelines)
    }
}
