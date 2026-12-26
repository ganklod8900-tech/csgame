//! Hot swaps are transactional at a frame boundary and disabled in matches.
//! A failed export leaves the previous valid rules, geometry and effects alive.
use crate::fx;
use anyhow::Result;
use bw_shared::{Level, Venue};
use bw_weapons::Catalog;
use std::path::{Path, PathBuf};
use tide_assets::{Stream, Watch};
pub struct Changes {
    venue: Venue,
    root: PathBuf,
    sources: Vec<Watch>,
    incoming: Stream<(Level, fx::Fx)>,
    interval: f32,
    pending: bool,
}
impl Changes {
    pub fn new(root: &Path, venue: Venue) -> Self {
        let mut sources = vec![
            Watch::new(venue.file(root, "json")),
            Watch::new(root.join("config/particles.json")),
            Watch::new(root.join("config/hitboxes.json")),
        ];
        sources.extend(
            Catalog::FILES
                .into_iter()
                .map(|name| Watch::new(root.join(format!("config/weapons/{name}.json")))),
        );
        Self {
            root: root.into(),
            venue,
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
                let venue = self.venue;
                self.pending = !self.incoming.request(0, move || {
                    Ok((Level::load_at(&root, venue)?, fx::Fx::new(&root, models)?))
                });
            }
        }
        self.incoming.poll().map(|(_, s)| s)
    }
}
