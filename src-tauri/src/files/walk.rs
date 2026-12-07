//! The no-admin fallback: walk the user's own folders and keep up with a file
//! watcher.

use super::index::{Index, Record, DIR, HIDDEN, NO_PARENT, SYSTEM};
use super::matcher::is_noise_dir;
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

/// Stops a runaway tree from eating memory.
const MAX_ENTRIES: usize = 1_000_000;

#[derive(Default)]
pub struct Folders {
    pub index: Index,
    /// Lower-cased full path → id; ordered, so a subtree is one range.
    ids: BTreeMap<String, u64>,
    next_id: u64,
}

fn key(path: &Path) -> String {
    path.to_string_lossy().to_lowercase()
}

fn flags_of(meta: &std::fs::Metadata) -> u16 {
    let mut flags = if meta.is_dir() { DIR } else { 0 };
    #[cfg(windows)]
    {
        use std::os::windows::fs::MetadataExt;
        let attrs = meta.file_attributes();
        if attrs & 0x2 != 0 {
            flags |= HIDDEN;
        }
        if attrs & 0x4 != 0 {
            flags |= SYSTEM;
        }
    }
    flags
}

fn is_noise(path: &Path) -> bool {
    let name = |p: Option<&Path>| {
        p.and_then(Path::file_name)
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_default()
    };
    let app_data = path
        .ancestors()
        .skip(1)
        .any(|a| name(Some(a)).eq_ignore_ascii_case("appdata"));
    is_noise_dir(&name(Some(path)), &name(path.parent()), false, app_data)
}

impl Folders {
    /// Walks `roots`, skipping any that sit inside another.
    pub fn scan(roots: &[PathBuf]) -> Self {
        let mut roots: Vec<&PathBuf> = roots.iter().filter(|r| r.is_dir()).collect();
        roots.sort_by_key(|r| key(r));
        let mut out = Self::default();
        for root in roots {
            if !out.ids.contains_key(&key(root)) {
                out.insert(root, NO_PARENT, &root.to_string_lossy(), DIR);
                out.walk(root);
            }
        }
        out
    }

    fn insert(&mut self, path: &Path, parent: u64, name: &str, flags: u16) {
        let id = match self.ids.get(&key(path)) {
            Some(&id) => id,
            None => {
                self.next_id += 1;
                self.ids.insert(key(path), self.next_id);
                self.next_id
            }
        };
        self.index.upsert(&Record {
            id,
            parent,
            flags,
            name: name.to_string(),
        });
    }

    fn walk(&mut self, dir: &Path) {
        let Some(&parent) = self.ids.get(&key(dir)) else {
            return;
        };
        let Ok(read) = std::fs::read_dir(dir) else {
            return;
        };
        for entry in read.flatten() {
            if self.ids.len() >= MAX_ENTRIES {
                return;
            }
            let (path, Ok(meta)) = (entry.path(), entry.metadata()) else {
                continue;
            };
            // Links could loop or leave the folder.
            if meta.file_type().is_symlink() || (meta.is_dir() && is_noise(&path)) {
                continue;
            }
            let name = entry.file_name().to_string_lossy().into_owned();
            self.insert(&path, parent, &name, flags_of(&meta));
            if meta.is_dir() {
                self.walk(&path);
            }
        }
    }

    /// Brings one path up to date after a watcher event. Paths outside the
    /// scanned roots, or under a noise folder, are ignored.
    pub fn refresh(&mut self, path: &Path) {
        let Some(parent_path) = path.parent() else {
            return;
        };
        let Some(&parent) = self.ids.get(&key(parent_path)) else {
            return;
        };
        let Ok(meta) = std::fs::symlink_metadata(path) else {
            self.remove(path);
            return;
        };
        if meta.file_type().is_symlink() || (meta.is_dir() && is_noise(path)) {
            return;
        }
        let Some(name) = path.file_name() else { return };
        let new = !self.ids.contains_key(&key(path));
        self.insert(path, parent, &name.to_string_lossy(), flags_of(&meta));
        if new && meta.is_dir() {
            self.walk(path);
        }
    }

    fn remove(&mut self, path: &Path) {
        let own = key(path);
        let below = format!("{own}\\");
        let gone: Vec<String> = self
            .ids
            .range(below.clone()..)
            .take_while(|(k, _)| k.starts_with(&below))
            .map(|(k, _)| k.clone())
            .chain(std::iter::once(own))
            .collect();
        for k in gone {
            if let Some(id) = self.ids.remove(&k) {
                self.index.remove(id);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::super::matcher::{search, Query};
    use super::*;
    use std::collections::HashSet;

    fn found(f: &Folders, q: &str) -> usize {
        search(&f.index, &Query::new(q).unwrap(), &HashSet::new(), 10).len()
    }

    #[test]
    fn walks_then_follows_changes() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().to_path_buf();
        std::fs::create_dir_all(root.join("work").join("node_modules")).unwrap();
        std::fs::write(root.join("work").join("plan.txt"), b"").unwrap();
        std::fs::write(root.join("work").join("node_modules").join("plan.js"), b"").unwrap();
        // A root nested in another is walked once.
        let mut f = Folders::scan(&[root.join("work"), root.clone(), root.join("missing")]);
        assert_eq!(found(&f, "plan"), 1);

        std::fs::create_dir(root.join("new")).unwrap();
        std::fs::write(root.join("new").join("plan b.txt"), b"").unwrap();
        f.refresh(&root.join("new"));
        assert_eq!(found(&f, "plan"), 2);

        std::fs::remove_dir_all(root.join("work")).unwrap();
        f.refresh(&root.join("work"));
        assert_eq!(found(&f, "plan"), 1);
        assert_eq!(found(&f, "work"), 0);
    }
}
