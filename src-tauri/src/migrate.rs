//! Carrying the user's data over from Kit, the app's name before Wisp.
//!
//! Kit kept its files in `%APPDATA%\app.kit.launcher`; Wisp uses
//! `%APPDATA%\app.wisp.launcher`. On the first run of Wisp those files are
//! copied across, never moved: Kit's folder stays where it is, so an old Kit
//! that is still installed keeps working and nothing is lost if the copy goes
//! wrong.

use std::io;
use std::path::{Path, PathBuf};

/// The Tauri identifier Kit used (the name of its folders under AppData).
pub const OLD_IDENTIFIER: &str = "app.kit.launcher";
/// The identifier of this app (`identifier` in tauri.conf.json).
pub const IDENTIFIER: &str = "app.wisp.launcher";

/// What Kit saved that is worth keeping: settings, favourite and recent
/// folders (dock), colour history and launch frequency. Caches (icons, the file
/// index) are rebuilt by Wisp itself.
const FILES: [&str; 4] = ["settings.json", "dock.json", "colors.json", "usage.json"];

/// Kit's folder next to `dir` (Wisp's), if `dir` is Wisp's.
pub fn legacy_sibling(dir: &Path) -> Option<PathBuf> {
    (dir.file_name()? == IDENTIFIER).then(|| dir.with_file_name(OLD_IDENTIFIER))
}

/// Copies Kit's data files from `old` into `new`, only when `old` exists and
/// `new` has none of them yet. An existing file in `new` is never overwritten.
/// Returns the names copied.
pub fn copy_legacy(old: &Path, new: &Path) -> io::Result<Vec<&'static str>> {
    if !old.is_dir() || FILES.iter().any(|f| new.join(f).exists()) {
        return Ok(Vec::new());
    }
    let mut copied = Vec::new();
    for name in FILES {
        let from = old.join(name);
        if !from.is_file() {
            continue;
        }
        std::fs::create_dir_all(new)?;
        // Through a temp file, so a crash leaves no half-written settings.
        let bytes = std::fs::read(&from)?;
        crate::settings::write_atomic(&new.join(name), &bytes)?;
        copied.push(name);
    }
    Ok(copied)
}

/// Runs [`copy_legacy`] for a Wisp data directory. Never fails the start-up.
pub fn migrate_dir(new: &Path) {
    // Debug builds: `WISP_DEV_LEGACY_DIR=<folder>` stands in for Kit's folder,
    // so the migration can be tried without touching a real Kit install.
    let dev = cfg!(debug_assertions)
        .then(|| crate::env::var_os("WISP_DEV_LEGACY_DIR").map(PathBuf::from))
        .flatten();
    let Some(old) = dev.or_else(|| legacy_sibling(new)) else {
        return;
    };
    match copy_legacy(&old, new) {
        Ok(copied) if !copied.is_empty() => {
            log::info!("migrated from Kit: {}", copied.join(", "));
        }
        Ok(_) => {}
        Err(e) => log::warn!("migrating Kit's data: {e}"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn dirs() -> (tempfile::TempDir, PathBuf, PathBuf) {
        let root = tempfile::tempdir().unwrap();
        let old = root.path().join(OLD_IDENTIFIER);
        let new = root.path().join(IDENTIFIER);
        (root, old, new)
    }

    #[test]
    fn copies_the_data_files_and_leaves_kits_folder_alone() {
        let (_root, old, new) = dirs();
        std::fs::create_dir_all(&old).unwrap();
        std::fs::write(old.join("settings.json"), br#"{"hotkey":"Ctrl+Space"}"#).unwrap();
        std::fs::write(old.join("dock.json"), br#"{"favourites":["C:\\a"]}"#).unwrap();
        std::fs::write(old.join("colors.json"), b"[]").unwrap();
        std::fs::write(old.join("usage.json"), b"{}").unwrap();
        std::fs::write(old.join("files-index.bin"), b"cache").unwrap();

        let copied = copy_legacy(&old, &new).unwrap();
        assert_eq!(copied, FILES);
        assert_eq!(
            std::fs::read(new.join("settings.json")).unwrap(),
            br#"{"hotkey":"Ctrl+Space"}"#
        );
        assert!(!new.join("files-index.bin").exists(), "caches are not copied");
        assert!(old.join("settings.json").exists(), "the old copy stays");
    }

    #[test]
    fn never_overwrites_what_wisp_already_has() {
        let (_root, old, new) = dirs();
        std::fs::create_dir_all(&old).unwrap();
        std::fs::create_dir_all(&new).unwrap();
        std::fs::write(old.join("settings.json"), b"old").unwrap();
        std::fs::write(old.join("dock.json"), b"old").unwrap();
        std::fs::write(new.join("settings.json"), b"mine").unwrap();

        assert!(copy_legacy(&old, &new).unwrap().is_empty());
        assert_eq!(std::fs::read(new.join("settings.json")).unwrap(), b"mine");
        assert!(!new.join("dock.json").exists());
    }

    #[test]
    fn nothing_to_do_without_a_kit_folder() {
        let (_root, old, new) = dirs();
        assert!(copy_legacy(&old, &new).unwrap().is_empty());
        assert!(!new.exists());
    }

    #[test]
    fn finds_kits_folder_next_to_wisps_only() {
        let (_root, old, new) = dirs();
        assert_eq!(legacy_sibling(&new), Some(old));
        // A demo or test folder under another name never reads Kit's data.
        assert_eq!(legacy_sibling(Path::new("D:\\demo")), None);
    }
}
