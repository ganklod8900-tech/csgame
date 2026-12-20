//! Material overrides are applied to named primitive ranges before GPU upload.
use crate::Model;
use anyhow::{Result, ensure};
use serde::{Deserialize, Serialize};
use std::{collections::BTreeMap, ops::Range, path::Path};

#[derive(Debug, Copy, Clone, Serialize, Deserialize, PartialEq)]
pub struct Material {
    pub color: [f32; 3],
    pub roughness: f32,
    pub metallic: f32,
    pub emission: f32,
    pub layer: u8,
}
#[derive(Clone, Debug)]
pub struct Region {
    pub name: String,
    pub vertices: Range<usize>,
    pub source: Material,
    /// Linear RGB multipliers painted in Blender. Shared by editor copies.
    pub tint: Option<std::sync::Arc<[[f32; 3]]>>,
}
#[derive(Serialize, Deserialize, Clone, Debug, Default)]
pub struct Materials(pub BTreeMap<String, Material>);
impl Materials {
    pub fn load(path: &Path) -> Result<Self> {
        if !path.exists() {
            return Ok(Self::default());
        }
        let value: Self = serde_json::from_slice(&std::fs::read(path)?)?;
        value.validate()?;
        Ok(value)
    }
    pub fn validate(&self) -> Result<()> {
        for (name, m) in &self.0 {
            ensure!(
                !name.is_empty()
                    && m.color.into_iter().all(|x| (0.0..=1.).contains(&x))
                    && (0.0..=1.).contains(&m.metallic)
                    && (0.0..=1.).contains(&m.roughness)
                    && (0.0..=25.).contains(&m.emission)
                    && m.layer <= 6,
                "Invalid PBR values on {name}"
            );
        }
        Ok(())
    }
    pub fn apply(&self, model: &mut Model) {
        for range in &model.regions {
            let m = self.0.get(&range.name).unwrap_or(&range.source);
            for (i, v) in model.vertices[range.vertices.clone()]
                .iter_mut()
                .enumerate()
            {
                let tint = range.tint.as_ref().map_or([1.; 3], |c| c[i]);
                for (k, scale) in tint.into_iter().enumerate() {
                    v.color[k] = m.color[k] * scale;
                }
                v.surface = [m.roughness, m.metallic, m.layer as f32, m.emission];
            }
        }
    }
}
