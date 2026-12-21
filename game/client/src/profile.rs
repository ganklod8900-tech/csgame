//! Profile recovery never rewrites the user's previous settings. Progress,
//! demos and records have independent storage and are not reset here.
use crate::{Prefs, Settings};
use std::{io::ErrorKind, path::Path};
use tide_renderer::Preset;

pub const FILE: &str = "user/preferences.json";
const SAFE: &str = "Безопасный запуск. Изменения настроек действуют до выхода.";
const INVALID: &str = "Профиль не прочитан. Исходный файл сохранён, настройки временные.";

impl Prefs {
    pub fn load(path: &Path, safe: bool) -> Self {
        if safe {
            return Self {
                graphics: Settings {
                    gpu_culling: false,
                    ..Settings::preset(Preset::Low)
                },
                temporary: Some(SAFE),
                ..Self::default()
            };
        }
        let mut profile: Self = match std::fs::read(path) {
            Ok(bytes) => match serde_json::from_slice(&bytes) {
                Ok(prefs) => prefs,
                Err(err) => {
                    tracing::warn!(%err, "cannot decode preferences, preserving original file");
                    return Self::temporary_defaults();
                }
            },
            Err(err) if err.kind() == ErrorKind::NotFound => Self::default(),
            Err(err) => {
                tracing::warn!(%err, "cannot read preferences, preserving original file");
                return Self::temporary_defaults();
            }
        };
        profile.controls.validate();
        profile.fov = profile.fov.clamp(54., 96.);
        profile.sensitivity = profile.sensitivity.clamp(0.1, 7.);
        profile.graphics.exposure = profile.graphics.exposure.clamp(0.4, 1.6);
        let audio = &mut profile.audio;
        for level in [
            &mut audio.master,
            &mut audio.effects,
            &mut audio.steps,
            &mut audio.ambience,
            &mut audio.cues,
            &mut audio.radio,
        ] {
            *level = (*level).clamp(0., 1.);
        }
        profile
    }

    fn temporary_defaults() -> Self {
        Self {
            temporary: Some(INVALID),
            ..Self::default()
        }
    }

    pub fn store(&self, path: &Path) -> anyhow::Result<()> {
        if self.temporary.is_none() {
            tide_core::atomic_save(path, self)?;
        }
        Ok(())
    }
}

/// The release EXE has no console when launched from Explorer. Keep a local
/// error report even when failure occurs before the graphics window exists.
pub fn report(error: &anyhow::Error) {
    let backend = match std::env::var("WGPU_BACKEND").as_deref() {
        Ok("vulkan") => "Vulkan",
        Ok("dx12") => "DirectX 12",
        _ => "auto",
    };
    let message = format!(
        "Breakwater {} / {} {} / {backend}\n\n{error:#}\n",
        env!("CARGO_PKG_VERSION"),
        std::env::consts::OS,
        std::env::consts::ARCH,
    );
    if let Err(e) = tide_core::atomic_write(Path::new("user/last-error.txt"), message.as_bytes()) {
        tracing::warn!(%e, "could not store the error report");
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    #[test]
    fn recovery_and_bad_json_preserve_the_original_profile() {
        let stamp = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let root = std::env::temp_dir().join(format!("bw-profile-{}-{stamp}", std::process::id()));
        fs::create_dir(&root).unwrap();
        let file = root.join("Профиль игрока.json");
        let current = Prefs::load(&file, false);
        assert!(current.temporary.is_none());
        current.store(&file).unwrap();
        let original = br#"{"name":"Quay","microphone":true,"fullscreen":true,"fov":180}"#;
        fs::write(&file, original).unwrap();
        let mut safe = Prefs::load(&file, true);
        assert_eq!(safe.graphics.preset, Preset::Low);
        assert!(!safe.graphics.gpu_culling && !safe.fullscreen && !safe.microphone);
        safe.fov = 64.;
        safe.store(&file).unwrap();
        assert_eq!(fs::read(&file).unwrap(), original);
        let ordinary = Prefs::load(&file, false);
        assert_eq!(ordinary.name, "Quay");
        assert!(ordinary.microphone && ordinary.fullscreen);
        assert_eq!(ordinary.fov, 96.);
        fs::write(&file, b"{invalid").unwrap();
        let fallback = Prefs::load(&file, false);
        assert_eq!(fallback.temporary, Some(INVALID));
        fallback.store(&file).unwrap();
        assert_eq!(fs::read(&file).unwrap(), b"{invalid");
        fs::remove_file(file).unwrap();
        fs::remove_dir(root).unwrap();
    }
}
