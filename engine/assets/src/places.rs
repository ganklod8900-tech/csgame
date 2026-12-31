//! Map-local labels for tactical communication. These never participate in
//! simulation, path finding or network compatibility checks.
use anyhow::{Context, Result, ensure};
use glam::Vec3;
use serde::Deserialize;
use std::{fs::File, io::Read, path::Path};

const MAX_BYTES: u64 = 128 * 1024;

#[derive(Deserialize, Debug)]
#[serde(deny_unknown_fields)]
struct Region {
    name: String,
    min: [f32; 2],
    max: [f32; 2],
}
impl Region {
    fn area(&self) -> f32 {
        (self.max[0] - self.min[0]) * (self.max[1] - self.min[1])
    }
}

#[derive(Default, Debug)]
pub struct Places(Vec<Region>);
impl Places {
    pub fn load(path: &Path) -> Result<Self> {
        let mut data = Vec::new();
        File::open(path)
            .with_context(|| format!("Opening {}", path.display()))?
            .take(MAX_BYTES + 1)
            .read_to_end(&mut data)?;
        Self::decode(&data).with_context(|| format!("Invalid map labels in {}", path.display()))
    }

    fn decode(data: &[u8]) -> Result<Self> {
        ensure!(data.len() <= MAX_BYTES as usize, "Label file over 128 KiB");
        let mut regions = serde_json::from_slice::<Vec<Region>>(data)?;
        ensure!(regions.len() <= 256, "More than 256 labelled regions");
        for (index, r) in regions.iter().enumerate() {
            ensure!(
                (1..=20).contains(&r.name.chars().count())
                    && r.name.trim() == r.name
                    && !r.name.chars().any(|c| c.is_control()
                        || matches!(c, '\u{2028}'..='\u{202e}' | '\u{2066}'..='\u{2069}')),
                "Invalid label at index {index}"
            );
            ensure!(
                (0..2).all(|a| r.min[a] >= -4096.
                    && r.max[a] <= 4096.
                    && r.max[a] - r.min[a] >= 0.25),
                "Invalid bounds at index {index}"
            );
            ensure!(
                !regions[..index]
                    .iter()
                    .any(|other| other.min == r.min && other.max == r.max),
                "Duplicate bounds at index {index}"
            );
        }
        // Stable sort leaves tied edges to the earlier Blender order.
        regions.sort_by(|a, b| a.area().total_cmp(&b.area()));
        Ok(Self(regions))
    }

    pub fn count(&self) -> usize {
        self.0.len()
    }

    /// Query the floor plan, ignoring elevation even when looking down from a gallery.
    pub fn at(&self, p: Vec3) -> Option<&str> {
        self.0
            .iter()
            .find(|r| r.min[0] <= p.x && p.x <= r.max[0] && r.min[1] <= p.z && p.z <= r.max[1])
            .map(|r| r.name.as_str())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn specific_landmarks_win_with_stable_shared_edges() {
        let labels = Places::decode(
            r#"[
          {"name":"Центр","min":[-8,-6],"max":[8,6]},
          {"name":"Зал A","min":[0,1],"max":[2,2]},
          {"name":"Зал B","min":[2,1],"max":[4,2]}
        ]"#
            .as_bytes(),
        )
        .unwrap();
        assert_eq!(labels.at(Vec3::ZERO), Some("Центр"));
        assert_eq!(labels.at(Vec3::new(2., 55., 1.)), Some("Зал A"));
        assert_eq!(labels.at(Vec3::new(3., -8., 1.)), Some("Зал B"));
        assert_eq!(labels.at(Vec3::new(8.01, 0., 0.)), None);
        assert_eq!(labels.at(Vec3::NAN), None);
    }

    #[test]
    fn labels_fail_closed_on_bad_authoring_data() {
        assert!(Places::decode(&vec![b' '; MAX_BYTES as usize + 1]).is_err());
        assert!(Places::decode(b"[]").unwrap().at(Vec3::ZERO).is_none());
        for (name, max) in [
            ("", "1"),
            (" too", "1"),
            ("ab\\nc", "1"),
            ("abcdefghijklmnopqrstu", "1"),
            ("A", "0.1"),
            ("A", "5000"),
            ("A", "-2"),
        ] {
            let data = format!(r#"[{{"name":"{name}","min":[0,0],"max":[1,{max}]}}]"#);
            assert!(Places::decode(data.as_bytes()).is_err());
        }
        let twice =
            br#"[{"name":"a","min":[0,0],"max":[1,1]},{"name":"b","min":[0,0],"max":[1,1]}]"#;
        assert!(Places::decode(twice).is_err());
    }
}
