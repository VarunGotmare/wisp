//! User settings, stored as `settings.json` in the app config directory.

use crate::color::Format;
use crate::files::backend::FilesBackend;
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

pub const DEFAULT_HOTKEY: &str = "Alt+Space";
/// Same as PowerToys Color Picker; if that is running, choose another.
pub const DEFAULT_COLOR_HOTKEY: &str = "Super+Shift+KeyC";

/// An on/off switch that is on unless the user turned it off.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Toggle {
    pub enabled: bool,
}

impl Default for Toggle {
    fn default() -> Self {
        Self { enabled: true }
    }
}

/// The key that focuses the docked bar from a dialog or Explorer window.
pub const DEFAULT_ACTIVATION_KEY: &str = "/";

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Settings {
    /// Global shortcut that toggles the launcher, in the global-shortcut
    /// plugin's syntax, e.g. `Alt+Space`, `Ctrl+Shift+K`.
    pub hotkey: String,
    /// Maximum number of results shown.
    pub max_results: usize,
    /// Index whole drives through the elevated helper (asks for admin).
    pub full_drive_index: bool,
    /// Which index searches files: `auto`, `everything` or `kit`.
    pub files_backend: FilesBackend,
    /// Global shortcut that opens the screen colour picker.
    pub color_hotkey: String,
    /// Format selected in the colour view and copied on pick.
    pub color_format: Format,
    /// Copy the colour as soon as it is picked.
    pub color_auto_copy: bool,
    /// Global shortcuts that raise and lower every monitor's brightness.
    /// Empty means unset. Stored only; nothing listens for them yet.
    pub brightness_up_hotkey: String,
    pub brightness_down_hotkey: String,
    /// The search bar docked to Open / Save / Browse dialogs.
    pub dialog_bar: Toggle,
    /// The search bar docked to File Explorer windows.
    pub explorer_bar: Toggle,
    /// Focuses the docked bar from a dialog or Explorer window; empty is off.
    pub activation_key: String,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            hotkey: DEFAULT_HOTKEY.into(),
            max_results: 8,
            full_drive_index: false,
            files_backend: FilesBackend::Auto,
            color_hotkey: DEFAULT_COLOR_HOTKEY.into(),
            color_format: Format::Hex,
            color_auto_copy: true,
            brightness_up_hotkey: String::new(),
            brightness_down_hotkey: String::new(),
            dialog_bar: Toggle::default(),
            explorer_bar: Toggle::default(),
            activation_key: DEFAULT_ACTIVATION_KEY.into(),
        }
    }
}

impl Settings {
    pub fn load(path: &Path) -> Self {
        std::fs::read(path)
            .ok()
            .and_then(|b| serde_json::from_slice(&b).ok())
            .unwrap_or_default()
    }

    pub fn save(&self, path: &Path) -> std::io::Result<()> {
        if let Some(dir) = path.parent() {
            std::fs::create_dir_all(dir)?;
        }
        std::fs::write(path, serde_json::to_vec_pretty(self)?)
    }
}

pub fn path_in(dir: PathBuf) -> PathBuf {
    dir.join("settings.json")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn round_trips_and_fills_defaults() {
        let dir = tempfile::tempdir().unwrap();
        let path = path_in(dir.path().to_path_buf());
        assert_eq!(Settings::load(&path), Settings::default());

        std::fs::write(&path, br#"{"hotkey":"Ctrl+Shift+K"}"#).unwrap();
        let s = Settings::load(&path);
        assert_eq!(s.hotkey, "Ctrl+Shift+K");
        assert_eq!(s.max_results, 8);
        // Docked bar settings default to on.
        assert!(s.dialog_bar.enabled && s.explorer_bar.enabled);
        assert_eq!(s.activation_key, "/");

        let changed = Settings {
            max_results: 5,
            ..s
        };
        changed.save(&path).unwrap();
        assert_eq!(Settings::load(&path), changed);
    }
}

#[cfg(test)]
mod dock_tests {
    use super::*;

    #[test]
    fn bar_toggles_use_the_documented_names() {
        let s: Settings = serde_json::from_str(
            r#"{"dialogBar":{"enabled":false},"explorerBar":{},"activationKey":""}"#,
        )
        .unwrap();
        assert!(!s.dialog_bar.enabled);
        assert!(s.explorer_bar.enabled);
        assert_eq!(s.activation_key, "");
        let json = serde_json::to_value(Settings::default()).unwrap();
        assert_eq!(json["dialogBar"]["enabled"], true);
        assert_eq!(json["activationKey"], "/");
    }
}
