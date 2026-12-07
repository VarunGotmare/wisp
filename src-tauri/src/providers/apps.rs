//! Installed applications: Start Menu shortcuts (.lnk) plus UWP / Store apps.
//!
//! The index is built on a background thread at startup (and on demand via
//! [`AppsProvider::reindex`]); queries read a snapshot behind an `RwLock`.

use super::{Action, Candidate, Kind, Provider, QueryCtx, Scope};
use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, RwLock};
use std::time::{Duration, Instant};

#[derive(Debug, Clone)]
pub struct AppEntry {
    pub name: String,
    /// Passed to ShellExecute: a .lnk path or `shell:AppsFolder\<AUMID>`.
    pub target: String,
    /// Shown under the title, e.g. "Start Menu › Accessories".
    pub location: String,
}

impl AppEntry {
    /// Frequency key. Name-based so the same app reached through different
    /// shortcuts shares its launch history.
    pub fn id(&self) -> String {
        format!("app:{}", self.name.to_lowercase())
    }
}

/// Cheap to clone: clones share the same index.
#[derive(Clone)]
pub struct AppsProvider {
    entries: Arc<RwLock<Vec<AppEntry>>>,
    icon_dir: PathBuf,
    indexed_at: Arc<Mutex<Option<Instant>>>,
    indexing: Arc<AtomicBool>,
}

impl AppsProvider {
    pub fn new(icon_dir: PathBuf) -> Self {
        Self {
            entries: Arc::new(RwLock::new(Vec::new())),
            icon_dir,
            indexed_at: Arc::new(Mutex::new(None)),
            indexing: Arc::new(AtomicBool::new(false)),
        }
    }

    /// Re-scans if the last scan finished longer ago than `max_age`.
    pub fn reindex_if_older_than(&self, max_age: Duration) {
        let stale = self
            .indexed_at
            .lock()
            .map(|t| t.is_none_or(|t| t.elapsed() > max_age))
            .unwrap_or(true);
        if stale {
            self.reindex();
        }
    }

    /// Rebuilds the index and extracts missing icons, on a background thread.
    /// Does nothing if a scan is already running.
    pub fn reindex(&self) {
        if self.indexing.swap(true, Ordering::SeqCst) {
            return;
        }
        let this = self.clone();
        std::thread::spawn(move || {
            let (entries, icon_dir) = (&this.entries, &this.icon_dir);
            let started = std::time::Instant::now();
            let found = scan_all();
            log::info!("indexed {} apps in {:?}", found.len(), started.elapsed());
            *entries.write().unwrap_or_else(|e| e.into_inner()) = found.clone();
            crate::win::icons::cache_icons(
                found
                    .iter()
                    .map(|e| (e.target.clone(), icon_path(icon_dir, &e.target))),
            );
            log::info!("icon cache ready after {:?}", started.elapsed());
            if let Ok(mut t) = this.indexed_at.lock() {
                *t = Some(Instant::now());
            }
            this.indexing.store(false, Ordering::SeqCst);
        });
    }

    #[cfg(test)]
    pub fn with_entries(entries: Vec<AppEntry>) -> Self {
        Self {
            entries: Arc::new(RwLock::new(entries)),
            icon_dir: std::env::temp_dir(),
            indexed_at: Arc::new(Mutex::new(Some(Instant::now()))),
            indexing: Arc::new(AtomicBool::new(false)),
        }
    }

    fn to_candidate(&self, e: &AppEntry, score: i64) -> Candidate {
        Candidate {
            id: e.id(),
            title: e.name.clone(),
            subtitle: e.location.clone(),
            kind: Kind::App,
            action: Action::Launch {
                target: e.target.clone(),
            },
            actions: Vec::new(),
            icon_path: Some(icon_path(&self.icon_dir, &e.target)),
            confirm: None,
            score,
        }
    }
}

impl Provider for AppsProvider {
    fn name(&self) -> &'static str {
        "apps"
    }

    fn scope(&self) -> Scope {
        Scope::Apps
    }

    /// Frequently used first, then the rest alphabetically.
    fn browse(&self, frequent_ids: &[String]) -> Vec<Candidate> {
        let mut out = self.suggestions(frequent_ids);
        let entries = self.entries.read().unwrap_or_else(|e| e.into_inner());
        out.extend(
            entries
                .iter()
                .filter(|e| !frequent_ids.contains(&e.id()))
                .map(|e| self.to_candidate(e, 0)),
        );
        out
    }

    fn query(&self, query: &str, ctx: &QueryCtx) -> Vec<Candidate> {
        let pattern = ctx.fuzzy.pattern(query);
        let entries = self.entries.read().unwrap_or_else(|e| e.into_inner());
        entries
            .iter()
            .filter_map(|e| {
                let score = ctx.fuzzy.score(&pattern, &e.name)?;
                Some(self.to_candidate(e, score))
            })
            .collect()
    }

    fn suggestions(&self, frequent_ids: &[String]) -> Vec<Candidate> {
        let entries = self.entries.read().unwrap_or_else(|e| e.into_inner());
        frequent_ids
            .iter()
            .filter_map(|id| entries.iter().find(|e| &e.id() == id))
            .map(|e| self.to_candidate(e, 0))
            .collect()
    }
}

/// Cache file for an app's icon: `<icon_dir>/<fnv64(target)>.png`.
pub fn icon_path(icon_dir: &Path, target: &str) -> PathBuf {
    // FNV-1a: stable across runs and Rust versions (unlike DefaultHasher).
    let mut h: u64 = 0xcbf29ce484222325;
    for b in target.to_lowercase().bytes() {
        h ^= b as u64;
        h = h.wrapping_mul(0x100000001b3);
    }
    icon_dir.join(format!("{h:016x}.png"))
}

fn scan_all() -> Vec<AppEntry> {
    let mut all = Vec::new();
    for (root, label) in start_menu_roots() {
        scan_shortcuts(&root, &root, &label, &mut all);
    }
    all.extend(
        crate::win::shell::store_apps()
            .into_iter()
            .map(|(name, aumid)| AppEntry {
                name,
                target: format!("shell:AppsFolder\\{aumid}"),
                location: "Microsoft Store app".into(),
            }),
    );
    dedupe(all)
}

fn start_menu_roots() -> Vec<(PathBuf, String)> {
    let mut roots = Vec::new();
    let suffix = Path::new("Microsoft")
        .join("Windows")
        .join("Start Menu")
        .join("Programs");
    if let Some(pd) = std::env::var_os("ProgramData") {
        roots.push((PathBuf::from(pd).join(&suffix), "Start Menu".to_string()));
    }
    if let Some(ad) = std::env::var_os("APPDATA") {
        roots.push((
            PathBuf::from(ad).join(&suffix),
            "Start Menu (user)".to_string(),
        ));
    }
    roots
}

/// Recursively collects `.lnk` files under `dir`.
pub fn scan_shortcuts(root: &Path, dir: &Path, label: &str, out: &mut Vec<AppEntry>) {
    let Ok(read) = std::fs::read_dir(dir) else {
        return;
    };
    for entry in read.flatten() {
        let path = entry.path();
        let Ok(ft) = entry.file_type() else { continue };
        if ft.is_dir() {
            scan_shortcuts(root, &path, label, out);
            continue;
        }
        let is_lnk = path
            .extension()
            .is_some_and(|e| e.eq_ignore_ascii_case("lnk"));
        if !is_lnk {
            continue;
        }
        let Some(name) = path.file_stem().and_then(|s| s.to_str()) else {
            continue;
        };
        if is_noise(name) {
            continue;
        }
        let folder = path
            .parent()
            .and_then(|p| p.strip_prefix(root).ok())
            .map(|rel| {
                rel.components()
                    .map(|c| c.as_os_str().to_string_lossy().into_owned())
                    .collect::<Vec<_>>()
                    .join(" › ")
            })
            .unwrap_or_default();
        let location = if folder.is_empty() {
            label.to_string()
        } else {
            format!("{label} › {folder}")
        };
        out.push(AppEntry {
            name: name.to_string(),
            target: path.to_string_lossy().into_owned(),
            location,
        });
    }
}

/// Shortcuts that are rarely what someone means to launch.
pub fn is_noise(name: &str) -> bool {
    let n = name.to_lowercase();
    [
        "uninstall",
        "readme",
        "read me",
        "release notes",
        "license",
        "documentation",
        "website",
    ]
    .iter()
    .any(|w| n.contains(w))
}

/// Removes duplicate names, keeping the first (shortcuts are scanned before
/// Store apps, machine-wide before per-user), then sorts by name.
pub fn dedupe(entries: Vec<AppEntry>) -> Vec<AppEntry> {
    let mut seen = HashSet::new();
    let mut out: Vec<AppEntry> = entries
        .into_iter()
        .filter(|e| seen.insert(e.name.to_lowercase()))
        .collect();
    out.sort_by_key(|e| e.name.to_lowercase());
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fuzzy::Fuzzy;

    fn entry(name: &str) -> AppEntry {
        AppEntry {
            name: name.into(),
            target: format!("C:\\{name}.lnk"),
            location: "Start Menu".into(),
        }
    }

    #[test]
    fn scans_nested_shortcuts_and_skips_noise() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        std::fs::create_dir_all(root.join("Accessories")).unwrap();
        std::fs::write(root.join("Firefox.lnk"), b"").unwrap();
        std::fs::write(root.join("Accessories").join("Paint.lnk"), b"").unwrap();
        std::fs::write(root.join("Uninstall Foo.lnk"), b"").unwrap();
        std::fs::write(root.join("notes.txt"), b"").unwrap();

        let mut out = Vec::new();
        scan_shortcuts(root, root, "Start Menu", &mut out);
        let mut names: Vec<_> = out.iter().map(|e| e.name.as_str()).collect();
        names.sort();
        assert_eq!(names, ["Firefox", "Paint"]);
        let paint = out.iter().find(|e| e.name == "Paint").unwrap();
        assert_eq!(paint.location, "Start Menu › Accessories");
    }

    #[test]
    fn dedupes_case_insensitively_keeping_first() {
        let mut a = entry("Code");
        a.location = "first".into();
        let mut b = entry("code");
        b.location = "second".into();
        let out = dedupe(vec![a, b, entry("Alpha")]);
        assert_eq!(out.len(), 2);
        assert_eq!(out[0].name, "Alpha");
        assert_eq!(out[1].location, "first");
    }

    #[test]
    fn icon_path_is_stable_and_case_insensitive() {
        let d = Path::new("C:\\icons");
        assert_eq!(icon_path(d, "C:\\A.lnk"), icon_path(d, "c:\\a.lnk"));
        assert_ne!(icon_path(d, "C:\\A.lnk"), icon_path(d, "C:\\B.lnk"));
    }

    /// Scans this machine's real Start Menu and Store apps and extracts a
    /// few icons. Run with `cargo test -- --ignored --nocapture`.
    #[test]
    #[ignore]
    #[cfg(windows)]
    fn scans_real_machine() {
        let found = scan_all();
        let store = found
            .iter()
            .filter(|e| e.target.starts_with("shell:"))
            .count();
        println!("{} apps ({} Store)", found.len(), store);
        for e in found.iter().take(5) {
            println!("  {} | {} | {}", e.name, e.location, e.target);
        }
        assert!(!found.is_empty());

        let dir = tempfile::tempdir().unwrap();
        let sample: Vec<_> = found
            .iter()
            .filter(|e| !e.target.starts_with("shell:"))
            .take(3)
            .chain(
                found
                    .iter()
                    .filter(|e| e.target.starts_with("shell:"))
                    .take(3),
            )
            .collect();
        crate::win::icons::cache_icons(
            sample
                .iter()
                .map(|e| (e.target.clone(), icon_path(dir.path(), &e.target))),
        );
        let written = sample
            .iter()
            .filter(|e| icon_path(dir.path(), &e.target).exists())
            .count();
        println!("icons extracted: {written}/{}", sample.len());
        assert!(written > 0);
    }

    #[test]
    fn query_and_suggestions() {
        let p = AppsProvider::with_entries(vec![entry("Visual Studio Code"), entry("Notepad")]);
        let fuzzy = Fuzzy::new();
        let r = p.query(
            "vsc",
            &QueryCtx {
                fuzzy: &fuzzy,
                frequent: &[],
            },
        );
        assert_eq!(r.len(), 1);
        assert_eq!(r[0].title, "Visual Studio Code");
        assert_eq!(r[0].id, "app:visual studio code");

        let s = p.suggestions(&["app:notepad".into(), "app:missing".into()]);
        assert_eq!(s.len(), 1);
        assert_eq!(s[0].title, "Notepad");
    }
}
