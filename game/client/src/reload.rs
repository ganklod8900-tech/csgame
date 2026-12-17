//! Hot swaps are transactional at a frame boundary and disabled in matches.
//! A failed export leaves the previous valid rules, geometry and effects alive.
use crate::fx;
use anyhow::Result;
use bw_shared::Level;
use bw_weapons::Catalog;
use std::path::{Path, PathBuf};
use tide_assets::{Stream, Watch};
pub struct Changes {
    root: PathBuf,
    sources: Vec<Watch>,
    incoming: Stream<(Level, fx::Fx)>,
    interval: f32,
    pending: bool,
}
impl Changes {
    pub fn new(root: &Path) -> Self {
        let mut sources: Vec<_> = [
            "maps/caldera.json",
            "config/particles.json",
            "config/hitboxes.json",
        ]
        .into_iter()
        .map(|p| Watch::new(root.join(p)))
        .collect();
        sources.extend(
            Catalog::FILES
                .into_iter()
                .map(|name| Watch::new(root.join(format!("config/weapons/{name}.json")))),
        );
        Self {
            root: root.into(),
            sources,
            incoming: Stream::new(1),
            interval: 0.,
            pending: false,
        }
    }
    pub fn force(&mut self) {
        self.pending = true;
        self.interval = 0.;
    }
    pub fn check(&mut self, dt: f32, models: fx::Models) -> Option<Result<(Level, fx::Fx)>> {
        self.interval -= dt;
        if self.interval <= 0. {
            self.interval = 0.56;
            for w in &mut self.sources {
                self.pending |= w.changed();
            }
            if self.pending {
                let root = self.root.clone();
                self.pending = !self.incoming.request(0, move || {
                    Ok((Level::load(&root)?, fx::Fx::new(&root, models)?))
                });
            }
        }
        self.incoming.poll().map(|(_, s)| s)
    }
}
