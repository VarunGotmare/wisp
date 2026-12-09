//! Favourite and recent folders of the docked bar (`dock.json`).

use serde::{Deserialize, Serialize};
use std::path::PathBuf;
use std::sync::{Mutex, MutexGuard};

const MAX_RECENT: usize = 20;
const MAX_FAVOURITES: usize = 50;

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
struct Data {
    favourites: Vec<String>,
    recent: Vec<String>,
}

pub struct Store {
    path: PathBuf,
    data: Mutex<Data>,
}

/// Windows paths compare without regard to case or a trailing backslash.
fn same(a: &str, b: &str) -> bool {
    a.trim_end_matches('\\')
        .eq_ignore_ascii_case(b.trim_end_matches('\\'))
}

impl Data {
    fn touch(&mut self, folder: &str) {
        self.recent.retain(|p| !same(p, folder));
        self.recent.insert(0, folder.to_string());
        self.recent.truncate(MAX_RECENT);
    }

    /// Returns whether the folder is a favourite afterwards.
    fn toggle(&mut self, folder: &str) -> bool {
        let before = self.favourites.len();
        self.favourites.retain(|p| !same(p, folder));
        if self.favourites.len() != before {
            return false;
        }
        self.favourites.insert(0, folder.to_string());
        self.favourites.truncate(MAX_FAVOURITES);
        true
    }
}

impl Store {
    pub fn load(path: PathBuf) -> Self {
        let data = std::fs::read(&path)
            .ok()
            .and_then(|b| serde_json::from_slice(&b).ok())
            .unwrap_or_default();
        Self {
            path,
            data: Mutex::new(data),
        }
    }

    fn lock(&self) -> MutexGuard<'_, Data> {
        self.data.lock().unwrap_or_else(|e| e.into_inner())
    }

    fn save(&self, data: &Data) {
        let write = || -> std::io::Result<()> {
            if let Some(dir) = self.path.parent() {
                std::fs::create_dir_all(dir)?;
            }
            crate::settings::write_atomic(&self.path, &serde_json::to_vec_pretty(data)?)
        };
        if let Err(e) = write() {
            log::warn!("dock.json: {e}");
        }
    }

    pub fn favourites(&self) -> Vec<String> {
        self.lock().favourites.clone()
    }

    pub fn recent(&self) -> Vec<String> {
        self.lock().recent.clone()
    }

    pub fn is_favourite(&self, folder: &str) -> bool {
        self.lock().favourites.iter().any(|p| same(p, folder))
    }

    pub fn touch(&self, folder: &str) {
        let mut data = self.lock();
        data.touch(folder);
        self.save(&data);
    }

    pub fn toggle_favourite(&self, folder: &str) -> bool {
        let mut data = self.lock();
        let now = data.toggle(folder);
        self.save(&data);
        now
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn recent_folders_move_to_the_front_without_duplicates() {
        let mut d = Data::default();
        d.touch("C:\\a");
        d.touch("C:\\b");
        d.touch("c:\\A\\");
        assert_eq!(d.recent, ["c:\\A\\", "C:\\b"]);
        for i in 0..40 {
            d.touch(&format!("C:\\x{i}"));
        }
        assert_eq!(d.recent.len(), MAX_RECENT);
        assert_eq!(d.recent[0], "C:\\x39");
    }

    #[test]
    fn favourites_toggle() {
        let mut d = Data::default();
        assert!(d.toggle("C:\\a"));
        assert!(d.toggle("C:\\b"));
        assert!(!d.toggle("c:\\A\\"));
        assert_eq!(d.favourites, ["C:\\b"]);
    }

    #[test]
    fn survives_a_restart() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("dock.json");
        let store = Store::load(path.clone());
        store.touch("C:\\a");
        assert!(store.toggle_favourite("C:\\b"));
        let again = Store::load(path);
        assert_eq!(again.recent(), ["C:\\a"]);
        assert!(again.is_favourite("c:\\b"));
    }
}
