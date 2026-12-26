//! Upload at most one complete material pair or one lightmap per frame.
//! Tail mips remain valid while full textures load. When the set is ready
//! publish the new views together, without resizing any render target.
use crate::resources::{texture, upload};
use anyhow::{Result, ensure};
use std::{
    path::{Path, PathBuf},
    time::{Duration, Instant},
};
use tide_assets::{
    Stream, Watch,
    surface::{self, BASE, COUNT, LAYERS, LIGHT, LIGHT_SIDE, Prepared, SIDE},
};
use wgpu::{
    Device, Queue, Texture, TextureFormat, TextureUsages, TextureView, TextureViewDescriptor,
    TextureViewDimension,
};
const FULL: u32 = (1 << COUNT) - 1;

#[derive(Default, Debug, Clone, Copy)]
pub struct Residency {
    pub loaded: u32,
    pub total: u32,
    pub queue: usize,
    pub uploaded_bytes: usize,
    pub errors: u32,
}

pub struct Materials {
    pub views: [TextureView; 4],
    storage: [Texture; 4],
    pending: Stream<Prepared>,
    paths: Vec<(usize, Watch)>,
    root: PathBuf,
    ready: u32,
    errors: u32,
    check: Instant,
    bytes: usize,
}
fn views(storage: &[Texture; 4], full: bool) -> [TextureView; 4] {
    std::array::from_fn(|i| {
        let tex = &storage[i];
        let base_mip_level = if full {
            0
        } else {
            tex.width().ilog2() - BASE.ilog2()
        };
        tex.create_view(&TextureViewDescriptor {
            base_mip_level,
            mip_level_count: Some(tex.mip_level_count() - base_mip_level),
            dimension: Some(if i == 3 {
                TextureViewDimension::D2
            } else {
                TextureViewDimension::D2Array
            }),
            ..Default::default()
        })
    })
}
impl Materials {
    pub fn new(device: &Device, q: &Queue, root: &Path) -> Result<Self> {
        let cache = root.join(surface::CACHE);
        let data = std::fs::read(&cache)
            .map_err(Into::into)
            .and_then(|b| surface::decode(&b))
            .or_else(|e| {
                tracing::warn!("Regenerating texture tail in memory: {e:#}");
                surface::decode(&surface::compile(root)?)
            })?;
        let storage = [
            ("Albedo", SIDE, LAYERS),
            ("Packed NM/R/M", SIDE, LAYERS),
            ("Baked sky visibility", LIGHT_SIDE, surface::BAKES.len()),
            ("Cloud density and sunlight", SIDE, 1),
        ]
        .map(|(label, side, count)| {
            texture(
                device,
                label,
                side,
                side,
                count as u32,
                side.ilog2() + 1,
                TextureFormat::Rgba8Unorm,
                TextureUsages::TEXTURE_BINDING | TextureUsages::COPY_DST,
            )
        });
        let mut result = Self {
            views: views(&storage, false),
            storage,
            pending: Stream::new(COUNT),
            paths: Vec::with_capacity(2 * LAYERS + 1),
            root: root.into(),
            ready: 0,
            errors: 0,
            check: Instant::now(),
            bytes: 0,
        };
        for (id, low) in data.into_iter().enumerate() {
            result.publish(q, id, low);
            for file in surface::paths(root, id) {
                result.paths.push((id, Watch::new(file)));
            }
            result.request(id);
        }
        tracing::info!(
            base = BASE,
            layers = COUNT,
            bytes = result.bytes,
            "resident texture tail"
        );
        Ok(result)
    }
    fn request(&mut self, id: usize) {
        let root = self.root.clone();
        self.pending.request(id, move || Prepared::load(&root, id));
    }
    fn publish(&mut self, q: &Queue, id: usize, prepared: Prepared) {
        for (index, pyramid) in prepared.levels().enumerate() {
            let (texture, slice) = if id == surface::SKY {
                (&self.storage[3], 0)
            } else if id >= LIGHT {
                (&self.storage[2], (id - LIGHT) as u32)
            } else {
                (&self.storage[index], id as u32)
            };
            let base = texture.width().ilog2() - pyramid.0[0].width().ilog2();
            for (level, mip) in pyramid.0.iter().enumerate() {
                self.bytes += mip.as_raw().len();
                upload(q, texture, slice, base + level as u32, mip);
            }
        }
    }
    fn refresh(&mut self) {
        if self.check.elapsed() < Duration::from_millis(500) {
            return;
        }
        self.check = Instant::now();
        let mut mask = 0;
        for (id, w) in &mut self.paths {
            if w.changed() {
                mask |= 1 << *id;
            }
        }
        for id in 0..COUNT {
            if mask & (1 << id) != 0 {
                self.request(id);
            }
        }
    }
    pub fn step(&mut self, q: &Queue, prewarm: bool) -> Result<bool> {
        self.refresh();
        self.bytes = 0;
        let full = self.ready == FULL;
        loop {
            let item = if prewarm {
                self.pending.wait_one()
            } else {
                self.pending.poll()
            };
            let Some((id, loaded)) = item else {
                break;
            };
            match loaded {
                Ok(data) => {
                    self.publish(q, id, data);
                    if self.ready & (1 << id) != 0 || self.errors & (1 << id) != 0 {
                        tracing::info!(id, "updated texture pair");
                    }
                    self.ready |= 1 << id;
                    self.errors &= !(1 << id);
                }
                Err(e) => {
                    self.errors |= 1 << id;
                    tracing::error!("texture update rejected, keeping previous layer {id}: {e:#}");
                }
            }
            if !prewarm {
                break;
            }
        }
        if prewarm {
            ensure!(
                self.ready == FULL && self.errors == 0,
                "Invalid full-resolution textures, layer mask {:08b}",
                self.errors
            );
        }
        if !full && self.ready == FULL {
            self.views = views(&self.storage, true);
            tracing::info!(layers = COUNT, "full material set ready");
            return Ok(true);
        }
        Ok(false)
    }
    pub fn stats(&self) -> Residency {
        Residency {
            loaded: self.ready.count_ones(),
            total: COUNT as u32,
            queue: self.pending.pending(),
            uploaded_bytes: self.bytes,
            errors: self.errors.count_ones(),
        }
    }
}
