//! Same-directory staging for assets that are watched by the renderer.
//! Temporary names are unique across targets, concurrent writers and processes.
use anyhow::{Context, Result, ensure};
use std::{
    fs::{self, OpenOptions},
    io::{ErrorKind, Write},
    path::{Path, PathBuf},
    sync::atomic::{AtomicU64, Ordering},
};
static SEQUENCE: AtomicU64 = AtomicU64::new(0);

struct Staged {
    target: PathBuf,
    temporary: Option<PathBuf>,
}
impl Drop for Staged {
    fn drop(&mut self) {
        if let Some(p) = self.temporary.take() {
            let _ = fs::remove_file(p);
        }
    }
}
impl Staged {
    fn new(path: &Path, bytes: &[u8]) -> Result<Self> {
        let parent = path.parent().context("Output has no directory")?;
        fs::create_dir_all(parent)?;
        let (temp, mut file) = loop {
            let id = SEQUENCE.fetch_add(1, Ordering::Relaxed);
            let temp = parent.join(format!(".tide-{}-{id}.tmp", std::process::id()));
            match OpenOptions::new().write(true).create_new(true).open(&temp) {
                Ok(file) => break (temp, file),
                Err(e) if e.kind() == ErrorKind::AlreadyExists => continue,
                Err(e) => return Err(e.into()),
            }
        };
        let stage = Self {
            target: path.to_owned(),
            temporary: Some(temp),
        };
        file.write_all(bytes)?;
        file.sync_data()?;
        drop(file);
        Ok(stage)
    }
    fn publish(&mut self) -> Result<()> {
        fs::rename(
            self.temporary.as_ref().context("Already published")?,
            &self.target,
        )
        .with_context(|| format!("Replacing {}", self.target.display()))?;
        self.temporary = None;
        Ok(())
    }
}
pub fn atomic_write(file: &Path, bytes: &[u8]) -> Result<()> {
    Staged::new(file, bytes)?.publish()
}

struct Change {
    stage: Staged,
    original: Option<Vec<u8>>,
}
fn existing(path: &Path) -> Result<Option<Vec<u8>>> {
    match fs::read(path) {
        Ok(bytes) => Ok(Some(bytes)),
        Err(e) if e.kind() == ErrorKind::NotFound => Ok(None),
        Err(e) => Err(e.into()),
    }
}

/// For small document sets. All files are staged before the first rename.
/// Concurrent edits detected before publishing abort the batch. In case of
/// a failed rename, restore earlier writes. Not a power-loss-safe database.
#[derive(Default)]
pub struct Batch(Vec<Change>);
impl Batch {
    pub fn stage(&mut self, path: &Path, bytes: &[u8]) -> Result<()> {
        ensure!(
            !self.0.iter().any(|x| x.stage.target == path),
            "Duplicate output {}",
            path.display()
        );
        let original = existing(path)?;
        if original.as_deref() == Some(bytes) {
            return Ok(());
        }
        self.0.push(Change {
            stage: Staged::new(path, bytes)?,
            original,
        });
        Ok(())
    }
    pub fn json<T: serde::Serialize + serde::de::DeserializeOwned>(
        &mut self,
        path: &Path,
        value: &T,
    ) -> Result<()> {
        // Preserve authored whitespace and avoid triggering hot reloads
        // when the deserialized object has not changed.
        if let Some(old) = existing(path)? {
            let data: T = serde_json::from_slice(&old)?;
            if serde_json::to_vec(&data)? == serde_json::to_vec(value)? {
                return Ok(());
            }
        }
        self.stage(path, &serde_json::to_vec_pretty(value)?)
    }
    pub fn publish(mut self) -> Result<usize> {
        for change in &self.0 {
            let p = &change.stage.target;
            ensure!(
                change.original == existing(p)?,
                "Concurrent edit to {}",
                p.display()
            );
        }
        for i in 0..self.0.len() {
            if let Err(error) = self.0[i].stage.publish() {
                let mut failures = Vec::new();
                for done in self.0[..i].iter().rev() {
                    let p = &done.stage.target;
                    let result = match &done.original {
                        Some(bytes) => atomic_write(p, bytes),
                        None => fs::remove_file(p).map_err(Into::into),
                    };
                    if let Err(e) = result {
                        failures.push(format!("{}: {e}", p.display()));
                    }
                }
                if !failures.is_empty() {
                    return Err(error.context(format!("Restore failed: {failures:?}")));
                }
                return Err(error);
            }
        }
        Ok(self.0.len())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn batch_preserves_existing_data_on_failed_publish() -> Result<()> {
        let dir = std::env::temp_dir().join(format!("tide-output-{}", std::process::id()));
        let a = dir.join("caldera.json");
        let b = dir.join("caldera.nav");
        atomic_write(&a, b"[ 1, 2 ]")?;
        let mut batch = Batch::default();
        batch.json(&a, &vec![1, 2])?;
        assert_eq!(batch.publish()?, 0);
        let mut batch = Batch::default();
        batch.stage(&a, b"new map")?;
        batch.stage(&b, b"new nav")?;
        // Force a rename error after the map has already been replaced.
        fs::remove_file(batch.0[1].stage.temporary.as_ref().unwrap())?;
        assert!(batch.publish().is_err());
        assert_eq!(fs::read(&a)?, b"[ 1, 2 ]");
        assert!(!b.exists());
        let mut batch = Batch::default();
        batch.stage(&a, b"next map")?;
        batch.stage(&b, b"next nav")?;
        atomic_write(&a, b"external")?;
        assert!(batch.publish().is_err());
        assert_eq!(fs::read(&a)?, b"external");
        assert_eq!(fs::read_dir(&dir)?.count(), 1);
        fs::remove_dir_all(dir)?;
        Ok(())
    }
}
