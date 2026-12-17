use anyhow::{Context, Result, ensure};
use bw_shared::Level;
use bw_weapons::{Catalog, Hitboxes};
use std::{
    collections::VecDeque,
    path::{Path, PathBuf},
    time::Instant,
};
use tide_assets::{Watch, material::Materials};
use tide_core::atomic_save;
use tide_particles::Tuning;
use tide_physics::Map;
use tide_scene::Bake;

#[derive(Clone)]
pub struct Data {
    pub map: Map,
    pub boxes: Hitboxes,
    pub weapons: Catalog,
    pub palette: Materials,
    pub effects: Tuning,
}
impl Data {
    pub fn read(root: &Path) -> Result<Self> {
        let level = Level::load(root)?;
        let palette = Materials::load(&root.join("config/materials.json"))?;
        let effects =
            serde_json::from_slice::<Tuning>(&std::fs::read(root.join("config/particles.json"))?)?
                .validate()?;
        Ok(Self {
            map: level.world.map,
            boxes: level.boxes,
            weapons: level.catalog,
            palette,
            effects,
        })
    }
    pub fn snapshot(&self) -> Result<(Level, Bake)> {
        self.palette.validate()?;
        self.effects.validate()?;
        let level = Level::from_data(self.map.clone(), self.weapons.clone(), self.boxes)?;
        let bake = Bake::checked(&level.world)?;
        Ok((level, bake))
    }
}
pub struct Document {
    pub root: PathBuf,
    pub data: Data,
    pub dirty: bool,
    pub conflict: bool,
    history: VecDeque<Data>,
    redo: Vec<Data>,
    prior: Data,
    last: Option<Instant>,
    watches: Vec<Watch>,
}
impl Document {
    pub fn load(root: &Path) -> Result<Self> {
        let data = Data::read(root)?;
        let mut paths: Vec<_> = [
            "config/materials.json",
            "config/hitboxes.json",
            "config/particles.json",
            "maps/caldera.json",
        ]
        .iter()
        .map(|s| root.join(s))
        .collect();
        paths.extend(
            Catalog::FILES
                .iter()
                .map(|s| root.join(format!("config/weapons/{s}.json"))),
        );
        Ok(Self {
            root: root.into(),
            prior: data.clone(),
            data,
            dirty: false,
            conflict: false,
            history: VecDeque::new(),
            redo: vec![],
            last: None,
            watches: paths.into_iter().map(Watch::new).collect(),
        })
    }
    pub fn external(&mut self) -> bool {
        let mut modified = false;
        for w in &mut self.watches {
            modified |= w.changed();
        }
        if modified && self.dirty {
            self.conflict = true;
        }
        modified
    }
    pub fn checkpoint(&mut self, continuous: bool) {
        if self.history.len() == 48 {
            self.history.pop_front();
        }
        if !continuous || self.last.is_none_or(|t| t.elapsed().as_secs_f32() > 0.48) {
            self.history.push_back(self.prior.clone());
        }
        self.prior = self.data.clone();
        self.redo.clear();
        self.last = continuous.then(Instant::now);
        self.dirty = true;
    }
    pub fn undo(&mut self, redo: bool) {
        if redo {
            if let Some(data) = self.redo.pop() {
                self.history
                    .push_back(std::mem::replace(&mut self.data, data));
            } else {
                return;
            }
        } else if let Some(data) = self.history.pop_back() {
            self.redo.push(std::mem::replace(&mut self.data, data));
        } else {
            return;
        }
        self.last = None;
        self.prior = self.data.clone();
        self.dirty = true;
    }
    pub fn save(&mut self) -> Result<(Level, Bake)> {
        self.external();
        ensure!(
            !self.conflict,
            "На диске есть новые изменения. Перечитайте проект перед записью"
        );
        let (level, bake) = self.data.snapshot().context("validation failed")?;
        let config = self.root.join("config");
        let d = &self.data;
        for (name, spec) in Catalog::FILES.iter().zip(&d.weapons.0) {
            atomic_save(&config.join(format!("weapons/{name}.json")), spec)?
        }
        atomic_save(&config.join("hitboxes.json"), &d.boxes)?;
        atomic_save(&config.join("particles.json"), &d.effects)?;
        atomic_save(&config.join("materials.json"), &d.palette)?;
        bake.save(&self.root.join("maps/caldera.nav"), &level.world)?;
        atomic_save(&self.root.join("maps/caldera.json"), &d.map)?;
        self.dirty = false;
        self.last = None;
        self.external();
        Ok((level, bake))
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn edits_undo_redo() {
        let mut doc = Document::load(Path::new("../assets")).unwrap();
        let before = doc.data.weapons.0[0].clip;
        doc.data.weapons.0[0].clip = 11;
        doc.checkpoint(false);
        doc.undo(false);
        assert_eq!(doc.data.weapons.0[0].clip, before);
        doc.undo(true);
        assert_eq!(doc.data.weapons.0[0].clip, 11);
        doc.data.boxes.height[0] = 99.;
        assert!(doc.data.snapshot().is_err());
    }
}
