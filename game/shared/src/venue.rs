//! Stable local keys. No file name from the network or a recording is opened.
use super::{Level, wire};
use anyhow::{Result, bail};
use serde::{Deserialize, Serialize};
use std::{
    path::{Path, PathBuf},
    str::FromStr,
};

#[derive(Debug, Default, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Venue {
    #[default]
    Caldera,
    Fjell,
}
impl Venue {
    pub const ALL: [Self; 2] = [Self::Caldera, Self::Fjell];

    pub const fn key(self) -> &'static str {
        match self {
            Self::Caldera => "caldera",
            Self::Fjell => "fjell",
        }
    }
    pub const fn title(self) -> &'static str {
        match self {
            Self::Caldera => "Caldera 07",
            Self::Fjell => "Fjell 12",
        }
    }
    pub fn file(self, root: &Path, extension: &str) -> PathBuf {
        root.join("maps").join(self.key()).with_extension(extension)
    }
    pub fn matching(root: &Path, key: u32) -> Result<Self> {
        for venue in Self::ALL {
            if let Ok(level) = Level::load_at(root, venue)
                && wire::content_id(&level) == key
            {
                return Ok(venue);
            }
        }
        bail!("No installed map matches game data {key:08x}")
    }
}
impl FromStr for Venue {
    type Err = anyhow::Error;
    fn from_str(key: &str) -> Result<Self> {
        Self::ALL
            .into_iter()
            .find(|m| key.eq_ignore_ascii_case(m.key()))
            .ok_or_else(|| anyhow::anyhow!("Expected --map caldera or --map fjell"))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Command, Range};

    #[test]
    fn installed_maps_have_distinct_content_and_valid_spawns() -> Result<()> {
        let root = Path::new("../../assets");
        for venue in Venue::ALL {
            assert_eq!(venue.key().parse::<Venue>()?, venue);
            let level = Level::load_at(root, venue)?;
            assert_eq!(venue.title(), level.world.map.name);
            assert_eq!(Venue::matching(root, wire::content_id(&level))?, venue);
            for side in 0..=1 {
                for i in 0..5 {
                    let (body, look) = level.spawn(side, i);
                    assert!(!level.world.blocked(body.feet, bw_movement::RADIUS, 1.78));
                    assert!(look.forward().dot(-body.feet) > 0.);
                }
            }
            let mut range = Range::new(&level);
            for i in 0..range.targets.len() {
                let normal = glam::Quat::from_rotation_y(range.stand_yaw(i)) * glam::Vec3::Z;
                assert!(normal.dot(range.player.body.feet - range.stand(i)) > 0.);
            }
            let mut shot = Command::idle(range.player.look);
            shot.trigger.fire = true;
            range.step(&level, shot, 1. / 64.);
            assert_eq!(range.targets[0].0, 0, "{venue:?}");
            for i in 0..range.targets.len() {
                assert!(!level.world.blocked(range.stand(i), 0.36, 1.8));
            }
        }
        for bad in ["", "../caldera", "slipway", "fjell.glb", "fjell_blockout"] {
            assert!(bad.parse::<Venue>().is_err());
            assert!(serde_json::from_str::<Venue>(&format!("{bad:?}")).is_err());
        }
        Ok(())
    }
}
