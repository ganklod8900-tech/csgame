use anyhow::{Context, Result, ensure};
use bw_shared::{Level, Venue};
use bw_weapons::{Catalog, Hitboxes};
use std::{
    collections::VecDeque,
    path::{Path, PathBuf},
    time::Instant,
};
use tide_assets::{Watch, material::Materials};
use tide_core::output::Batch;
use tide_particles::Tuning;
use tide_physics::Map;
use tide_scene::Bake;

#[derive(Clone)]
pub struct Data {
    pub venue: Venue,
    pub map: Map,
    pub boxes: Hitboxes,
    pub weapons: Catalog,
    pub palette: Materials,
    pub effects: Tuning,
}
impl Data {
    pub fn read(root: &Path, venue: Venue) -> Result<Self> {
        let level = Level::load_at(root, venue)?;
        let palette = Materials::load(&root.join("config/materials.json"))?;
        let effects =
            serde_json::from_slice::<Tuning>(&std::fs::read(root.join("config/particles.json"))?)?
                .validate()?;
        Ok(Self {
            venue,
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
        let level = Level::from_data_at(
            self.venue,
            self.map.clone(),
            self.weapons.clone(),
            self.boxes,
        )?;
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
    pub fn load(root: &Path, venue: Venue) -> Result<Self> {
        let data = Data::read(root, venue)?;
        let mut paths: Vec<_> = [
            "config/materials.json",
            "config/hitboxes.json",
            "config/particles.json",
        ]
        .iter()
        .map(|s| root.join(s))
        .collect();
        paths.push(venue.file(root, "json"));
        paths.push(venue.file(root, "nav"));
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
        if self.external() {
            self.conflict = true;
        }
        ensure!(
            !self.conflict,
            "На диске есть новые изменения. Перечитайте проект перед записью"
        );
        let (level, bake) = self.data.snapshot().context("validation failed")?;
        let config = self.root.join("config");
        let d = &self.data;
        let mut batch = Batch::default();
        for (name, spec) in Catalog::FILES.iter().zip(&d.weapons.0) {
            batch.json(&config.join(format!("weapons/{name}.json")), spec)?;
        }
        batch.json(&config.join("hitboxes.json"), &d.boxes)?;
        batch.json(&config.join("particles.json"), &d.effects)?;
        batch.json(&config.join("materials.json"), &d.palette)?;
        let nav = d.venue.file(&self.root, "nav");
        batch.stage(&nav, &serde_json::to_vec(&bake.nav)?)?;
        batch.json(&d.venue.file(&self.root, "json"), &d.map)?;
        ensure!(!self.external(), "Файлы изменены в другом приложении");
        let count = batch.publish()?;
        tracing::info!(files = count, routes = bake.routes, "scene saved");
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
        let mut doc = Document::load(Path::new("../assets"), Venue::Caldera).unwrap();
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

    #[test]
    fn save_undo_avoids_unrelated_writes_and_protects_external_edits() -> Result<()> {
        use std::fs;
        let source = Path::new("../assets");
        let root = std::env::temp_dir().join(format!("studio-project-{}", std::process::id()));
        for venue in Venue::ALL {
            let other = if venue == Venue::Caldera {
                Venue::Fjell
            } else {
                Venue::Caldera
            };
            let original = Document::load(source, venue)?;
            for p in original.watches.iter().map(|w| w.file.clone()) {
                let file = root.join(p.strip_prefix(source)?);
                fs::create_dir_all(file.parent().unwrap())?;
                fs::copy(p, file)?;
            }
            let mut doc = Document::load(&root, venue)?;
            let map = venue.file(&root, "json");
            let nav = venue.file(&root, "nav");
            let unrelated = other.file(&root, "json");
            fs::write(&unrelated, b"leave intact")?;
            let gun = root.join("config/weapons/rift.json");
            let nav_original = fs::read(&nav)?;
            let gun_original = fs::read(&gun)?;
            let radius = doc.data.map.sites[0].radius;
            doc.data.map.sites[0].radius += 0.1;
            doc.checkpoint(false);
            doc.save()?;
            assert_eq!(Map::load(&map)?.sites[0].radius, radius + 0.1);
            assert_eq!(fs::read(&nav)?, nav_original);
            assert_eq!(fs::read(&gun)?, gun_original);
            doc.undo(false);
            doc.save()?;
            assert_eq!(Map::load(&map)?.sites[0].radius, radius);
            doc.data.map.sites[0].radius += 0.2;
            doc.checkpoint(false);
            fs::remove_file(&gun)?;
            assert!(doc.save().is_err() && doc.conflict);
            assert!(!gun.exists());
            assert_eq!(Map::load(&map)?.sites[0].radius, radius);
            assert_eq!(fs::read(unrelated)?, b"leave intact");
            assert!(!other.file(&root, "nav").exists());
            fs::remove_dir_all(&root)?;
        }
        Ok(())
    }
}
