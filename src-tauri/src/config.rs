use crate::models::AppSettings;
use crate::paths::ensure_dir;
use serde::{Deserialize, Serialize};
use std::fs;
use std::path::{Component, Path, PathBuf};
use std::sync::RwLock;

const CONFIG_FILE_NAME: &str = "settings.json";

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct PersistedSettings {
    base_output_dir: String,
}

/// Computes the smart first-launch default base output directory:
/// - `D:\converter_output` if a `D:\` drive exists on this machine
/// - `%USERPROFILE%\Downloads\GegeMedia` otherwise
/// - system temp directory fallback if neither is available
pub fn default_base_output_dir() -> PathBuf {
    let d_drive = Path::new(r"D:\");
    if d_drive.exists() {
        return PathBuf::from(r"D:\converter_output");
    }

    if let Ok(profile) = std::env::var("USERPROFILE") {
        let trimmed = profile.trim();
        if !trimmed.is_empty() {
            return PathBuf::from(trimmed).join("Downloads").join("GegeMedia");
        }
    }

    if let Ok(home) = std::env::var("HOME") {
        let trimmed = home.trim();
        if !trimmed.is_empty() {
            return PathBuf::from(trimmed).join("Downloads").join("GegeMedia");
        }
    }

    std::env::temp_dir().join("GegeMedia")
}

/// Thread-safe application configuration state persisted to `<app_config_dir>/settings.json`.
pub struct AppConfigState {
    config_file: PathBuf,
    base_dir: RwLock<PathBuf>,
}

impl AppConfigState {
    /// Loads saved settings from `app_config_dir/settings.json`, or falls back to
    /// `default_base_output_dir()` when unset or invalid.
    pub fn load(app_config_dir: PathBuf) -> Self {
        let config_file = app_config_dir.join(CONFIG_FILE_NAME);
        let loaded_dir = fs::read_to_string(&config_file)
            .ok()
            .and_then(|raw| serde_json::from_str::<PersistedSettings>(&raw).ok())
            .map(|s| PathBuf::from(s.base_output_dir.trim()))
            .filter(|p| is_usable_absolute_path(p));

        let initial_dir = loaded_dir.unwrap_or_else(default_base_output_dir);

        Self {
            config_file,
            base_dir: RwLock::new(initial_dir),
        }
    }

    /// Returns the active base output directory.
    pub fn get_base_dir(&self) -> PathBuf {
        self.base_dir
            .read()
            .map(|guard| guard.clone())
            .unwrap_or_else(|_| default_base_output_dir())
    }

    /// Returns the active and default output directories for the Settings UI.
    pub fn get_settings(&self) -> AppSettings {
        AppSettings {
            base_output_dir: self.get_base_dir().to_string_lossy().into_owned(),
            default_output_dir: default_base_output_dir().to_string_lossy().into_owned(),
        }
    }

    /// Validates, creates, and persists a new base output directory.
    pub fn set_base_dir(&self, new_path: &str) -> Result<AppSettings, String> {
        let trimmed = new_path.trim();
        if trimmed.is_empty() {
            return Err("Output folder path cannot be empty.".into());
        }

        let candidate = PathBuf::from(trimmed);
        if !candidate.is_absolute() {
            return Err("Output folder must be an absolute path (for example, C:\\Users\\You\\Downloads\\GegeMedia).".into());
        }
        if candidate
            .components()
            .any(|c| matches!(c, Component::ParentDir))
        {
            return Err("Output folder path cannot contain '..' segments.".into());
        }

        let ensured = ensure_dir(&candidate)?;
        self.persist(&ensured)?;

        let mut guard = self
            .base_dir
            .write()
            .map_err(|_| "Internal settings lock poisoned.".to_string())?;
        *guard = ensured;
        drop(guard);

        Ok(self.get_settings())
    }

    /// Restores the smart default base output directory and persists the change.
    pub fn reset_base_dir(&self) -> Result<AppSettings, String> {
        let default_dir = default_base_output_dir();
        let ensured = ensure_dir(&default_dir)?;
        self.persist(&ensured)?;

        let mut guard = self
            .base_dir
            .write()
            .map_err(|_| "Internal settings lock poisoned.".to_string())?;
        *guard = ensured;
        drop(guard);

        Ok(self.get_settings())
    }

    fn persist(&self, base_dir: &Path) -> Result<(), String> {
        if let Some(parent) = self.config_file.parent() {
            fs::create_dir_all(parent).map_err(|err| {
                format!(
                    "Failed to create config directory '{}': {err}",
                    parent.display()
                )
            })?;
        }

        let payload = PersistedSettings {
            base_output_dir: base_dir.to_string_lossy().into_owned(),
        };
        let serialized = serde_json::to_string_pretty(&payload)
            .map_err(|err| format!("Failed to serialize settings: {err}"))?;

        let tmp_file = self.config_file.with_extension("json.tmp");
        fs::write(&tmp_file, serialized).map_err(|err| {
            format!(
                "Failed to write settings file '{}': {err}",
                tmp_file.display()
            )
        })?;

        if self.config_file.exists() {
            let _ = fs::remove_file(&self.config_file);
        }
        fs::rename(&tmp_file, &self.config_file).map_err(|err| {
            format!(
                "Failed to save settings file '{}': {err}",
                self.config_file.display()
            )
        })
    }
}

fn is_usable_absolute_path(path: &Path) -> bool {
    !path.as_os_str().is_empty()
        && path.is_absolute()
        && !path
            .components()
            .any(|c| matches!(c, Component::ParentDir))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn saves_loads_and_resets_output_directory() {
        let root = std::env::temp_dir().join(format!("gegemedia_cfg_test_{}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        let cfg_dir = root.join("config");
        let custom_out = root.join("custom_media");

        let state = AppConfigState::load(cfg_dir.clone());
        let saved = state
            .set_base_dir(&custom_out.to_string_lossy())
            .expect("should save valid absolute path");
        assert_eq!(
            PathBuf::from(&saved.base_output_dir),
            custom_out
        );
        assert!(custom_out.exists());

        let reloaded = AppConfigState::load(cfg_dir);
        assert_eq!(reloaded.get_base_dir(), custom_out);

        let reset = reloaded.reset_base_dir().expect("should reset to default");
        assert_eq!(reset.base_output_dir, reset.default_output_dir);

        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn rejects_relative_and_traversal_paths() {
        let root = std::env::temp_dir().join(format!("gegemedia_cfg_reject_{}", std::process::id()));
        let state = AppConfigState::load(root.clone());

        assert!(state.set_base_dir("").is_err());
        assert!(state.set_base_dir("relative/folder").is_err());
        assert!(state.set_base_dir(r"C:\foo\..\bar").is_err());

        let _ = fs::remove_dir_all(&root);
    }
}
