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
/// Raise and lower every monitor's brightness, in the global-shortcut syntax.
pub const DEFAULT_BRIGHTNESS_UP: &str = "Ctrl+Alt+ArrowUp";
pub const DEFAULT_BRIGHTNESS_DOWN: &str = "Ctrl+Alt+ArrowDown";
/// Percent of a monitor's range per press of a brightness shortcut.
pub const DEFAULT_BRIGHTNESS_STEP: u32 = 10;

/// Light or dark, or whatever Windows is set to.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Theme {
    #[default]
    System,
    Light,
    Dark,
}

/// The one accent colour (see `data-accent` in tokens.css).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Accent {
    #[default]
    Mint,
    Blue,
    Graphite,
}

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
    /// Which index searches files: `auto`, `everything` or `wisp`.
    pub files_backend: FilesBackend,
    /// Global shortcut that opens the screen colour picker.
    pub color_hotkey: String,
    /// Format selected in the colour view and copied on pick.
    pub color_format: Format,
    /// Copy the colour as soon as it is picked.
    pub color_auto_copy: bool,
    /// Global shortcuts that raise and lower every monitor's brightness.
    /// Empty means unset.
    pub brightness_up_hotkey: String,
    pub brightness_down_hotkey: String,
    /// Percent of the range one press of those shortcuts moves.
    pub brightness_step: u32,
    /// The tray flyout moves all monitors with one slider.
    pub brightness_linked: bool,
    pub theme: Theme,
    pub accent: Accent,
    /// Folders (or `**\name` patterns) kept out of file results, besides the
    /// ones Wisp always skips.
    pub excluded_folders: Vec<String>,
    /// The search bar docked to Open / Save / Browse dialogs.
    pub dialog_bar: Toggle,
    /// The search bar docked to File Explorer windows.
    pub explorer_bar: Toggle,
    /// Focuses the docked bar from a dialog or Explorer window; empty is off.
    pub activation_key: String,
    /// Look for a newer Wisp on startup and every 6 hours.
    pub auto_update: bool,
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
            brightness_up_hotkey: DEFAULT_BRIGHTNESS_UP.into(),
            brightness_down_hotkey: DEFAULT_BRIGHTNESS_DOWN.into(),
            brightness_step: DEFAULT_BRIGHTNESS_STEP,
            brightness_linked: false,
            theme: Theme::System,
            accent: Accent::Mint,
            excluded_folders: Vec::new(),
            dialog_bar: Toggle::default(),
            explorer_bar: Toggle::default(),
            activation_key: DEFAULT_ACTIVATION_KEY.into(),
            auto_update: true,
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
        write_atomic(path, &serde_json::to_vec_pretty(self)?)
    }
}

/// Writes `bytes` to a temp file next to `path` and renames it over `path`, so
/// a crash or power cut mid-write leaves the old file instead of a torn one.
pub fn write_atomic(path: &Path, bytes: &[u8]) -> std::io::Result<()> {
    let mut tmp = path.as_os_str().to_owned();
    tmp.push(".tmp");
    let tmp = PathBuf::from(tmp);
    let result = (|| {
        let mut file = std::fs::File::create(&tmp)?;
        std::io::Write::write_all(&mut file, bytes)?;
        file.sync_all()?;
        drop(file);
        std::fs::rename(&tmp, path)
    })();
    if result.is_err() {
        let _ = std::fs::remove_file(&tmp);
    }
    result
}

pub fn path_in(dir: PathBuf) -> PathBuf {
    dir.join("settings.json")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn atomic_write_replaces_the_file_and_leaves_no_temp() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("x.json");
        write_atomic(&path, b"one").unwrap();
        write_atomic(&path, b"two").unwrap();
        assert_eq!(std::fs::read(&path).unwrap(), b"two");
        assert_eq!(std::fs::read_dir(dir.path()).unwrap().count(), 1);
    }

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
        assert_eq!(s.brightness_up_hotkey, "Ctrl+Alt+ArrowUp");
        assert_eq!(s.brightness_step, 10);
        assert_eq!(s.theme, Theme::System);
        assert!(s.auto_update);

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

#[cfg(test)]
mod look_tests {
    use super::*;

    #[test]
    fn theme_and_accent_use_plain_names() {
        let s: Settings =
            serde_json::from_str(r#"{"theme":"dark","accent":"blue","brightnessUpHotkey":""}"#)
                .unwrap();
        assert_eq!((s.theme, s.accent), (Theme::Dark, Accent::Blue));
        // A shortcut the user cleared stays cleared.
        assert_eq!(s.brightness_up_hotkey, "");
        let json = serde_json::to_value(Settings::default()).unwrap();
        assert_eq!(json["theme"], "system");
        assert_eq!(json["excludedFolders"], serde_json::json!([]));
    }
}
