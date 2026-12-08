//! Searching with an index the system already has (Everything on Windows,
//! Spotlight on macOS) instead of Kit's own.
//!
//! An engine only has to return candidates. [`search`] ranks them with the same
//! matcher as Kit's index, so results order the same way whatever found them.

use super::index::{Index, Record, DIR, NO_PARENT};
use super::matcher::{self, Hit, Query};
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet};
use std::path::PathBuf;
use std::time::{Duration, Instant, SystemTime};

/// Most candidates asked of an engine for one query.
pub const CANDIDATES: usize = 500;
/// All the time one keystroke may spend waiting for an engine.
pub const TIMEOUT: Duration = Duration::from_millis(300);

/// Which index searches files. `settings.json`: `"filesBackend"`.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", from = "String")]
pub enum FilesBackend {
    /// The system engine when it is there, else Kit's index.
    #[default]
    Auto,
    /// The system engine (Everything; Spotlight on macOS). Never starts Kit's
    /// elevated indexer; without the engine only the user's folders are found.
    Everything,
    /// Kit's own index only.
    Kit,
}

/// An unknown value must not throw away the rest of the settings file.
impl From<String> for FilesBackend {
    fn from(s: String) -> Self {
        match s.as_str() {
            "everything" => Self::Everything,
            "kit" => Self::Kit,
            _ => Self::Auto,
        }
    }
}

impl FilesBackend {
    /// Whether queries go to the system engine.
    pub fn uses_engine(self, available: bool) -> bool {
        self != Self::Kit && available
    }

    /// Whether Kit's elevated whole-drive indexer should run.
    pub fn runs_indexer(self, full_drive_index: bool, available: bool) -> bool {
        full_drive_index
            && match self {
                Self::Auto => !available,
                Self::Everything => false,
                Self::Kit => true,
            }
    }
}

/// One candidate from an engine.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Found {
    pub path: String,
    pub is_dir: bool,
    /// Bytes. Not shown yet.
    #[allow(dead_code)]
    pub size: Option<u64>,
    pub modified: Option<SystemTime>,
}

/// What to tell the user when the engine is not there.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Missing {
    NotInstalled,
    /// Installed but not running; the program to start.
    NotRunning(PathBuf),
}

pub trait Engine: Send + Sync {
    fn name(&self) -> &'static str;
    /// Cheap enough to ask on every keystroke.
    fn available(&self) -> bool;
    /// Entries where at least one of `words` (lower case) is in the name.
    /// `loose` only asks for the characters in order, for abbreviations.
    fn query(&self, words: &[String], loose: bool, deadline: Instant)
        -> Result<Vec<Found>, String>;
    /// How many entries the engine knows, if it can say cheaply.
    fn count(&self) -> Option<usize> {
        None
    }
    /// Why it is unavailable, if the user can do something about it.
    fn missing(&self) -> Option<Missing> {
        None
    }
}

/// The engine this system offers.
pub fn system_engine() -> Option<Box<dyn Engine>> {
    #[cfg(windows)]
    return Some(Box::new(super::everything::Everything));
    #[cfg(target_os = "macos")]
    return Some(Box::new(super::spotlight::Spotlight));
    #[cfg(not(any(windows, target_os = "macos")))]
    None
}

/// Best `limit` matches from `engine`. `opened` are paths the user opened
/// before: they are ranked too, so the candidate cap cannot lose them.
pub fn search(
    engine: &dyn Engine,
    text: &str,
    opened: &[&str],
    limit: usize,
) -> Result<Vec<Hit>, String> {
    let words = Query::words(text);
    let Some(query) = Query::new(text) else {
        return Ok(Vec::new());
    };
    let deadline = Instant::now() + TIMEOUT;
    let mut found = engine.query(&words, false, deadline)?;
    found.extend(opened.iter().map(|path| Found {
        path: path.to_string(),
        // Unknown without touching the disk; the caller looks.
        is_dir: false,
        size: None,
        modified: None,
    }));
    let hits = rank(&found, &query, opened, limit);
    // Too few: look again for abbreviations ("kit rd" → README.md). If that
    // one fails, what we have is still right.
    if hits.len() < limit && words.iter().any(|w| w.chars().count() > 1) {
        if let Ok(more) = engine.query(&words, true, deadline) {
            found.extend(more);
            return Ok(rank(&found, &query, opened, limit));
        }
    }
    Ok(hits)
}

/// Runs Kit's matcher over the candidates by indexing just them. Ties keep the
/// engine's order.
fn rank(found: &[Found], query: &Query, opened: &[&str], limit: usize) -> Vec<Hit> {
    let mut index = Index::default();
    let mut ids: HashMap<String, u64> = HashMap::new();
    // Keyed by the path the matcher will rebuild.
    let mut by_path: HashMap<String, &Found> = HashMap::new();
    for item in found {
        let parts: Vec<&str> = item
            .path
            .trim_end_matches(['\\', '/'])
            .split(std::path::is_separator)
            .collect();
        let (mut parent, mut key) = (NO_PARENT, String::new());
        for (i, part) in parts.iter().enumerate() {
            if i > 0 {
                key.push('\\');
            }
            key.push_str(part);
            let leaf = i + 1 == parts.len();
            let next = ids.len() as u64;
            let id = *ids.entry(key.to_lowercase()).or_insert(next);
            // A leaf's own flags beat what was assumed when it was a parent.
            if id == next || (leaf && item.is_dir) {
                index.upsert(&Record {
                    id,
                    parent,
                    flags: if !leaf || item.is_dir { DIR } else { 0 },
                    name: part.to_string(),
                });
            }
            parent = id;
        }
        by_path.entry(key.to_lowercase()).or_insert(item);
    }

    let favourites: HashSet<String> = opened
        .iter()
        .filter_map(|p| p.rsplit(std::path::is_separator).next())
        .map(str::to_lowercase)
        .collect();
    matcher::search(&index, query, &favourites, index.len())
        .into_iter()
        // Folders added only to hold a candidate are not results.
        .filter_map(|hit| {
            let item = by_path.get(&hit.path.to_lowercase())?;
            Some(Hit {
                path: item.path.clone(),
                modified: item.modified,
                ..hit
            })
        })
        .take(limit)
        .collect()
}

#[cfg(test)]
pub mod tests {
    use super::*;
    use std::sync::Mutex;

    /// Answers the exact pass and the loose pass from fixed lists.
    #[derive(Default)]
    pub struct Fake {
        pub exact: Vec<&'static str>,
        pub loose: Vec<&'static str>,
        pub fails: bool,
        pub absent: bool,
        pub passes: Mutex<Vec<bool>>,
    }

    impl Engine for Fake {
        fn name(&self) -> &'static str {
            "Fake"
        }
        fn available(&self) -> bool {
            !self.absent
        }
        fn query(&self, _: &[String], loose: bool, _: Instant) -> Result<Vec<Found>, String> {
            self.passes.lock().unwrap().push(loose);
            if self.fails {
                return Err("timed out".into());
            }
            let list = if loose { &self.loose } else { &self.exact };
            Ok(list
                .iter()
                .map(|p| Found {
                    path: p.to_string(),
                    is_dir: false,
                    size: None,
                    modified: None,
                })
                .collect())
        }
    }

    fn paths(hits: Vec<Hit>) -> Vec<String> {
        hits.into_iter().map(|h| h.path).collect()
    }

    #[test]
    fn selection_prefers_the_engine_and_spares_the_indexer() {
        use FilesBackend::{Auto, Everything, Kit};
        assert!(Auto.uses_engine(true) && Everything.uses_engine(true));
        assert!(!Auto.uses_engine(false) && !Everything.uses_engine(false));
        assert!(!Kit.uses_engine(true));

        assert!(!Auto.runs_indexer(true, true));
        assert!(Auto.runs_indexer(true, false));
        assert!(!Everything.runs_indexer(true, false));
        assert!(Kit.runs_indexer(true, true));
        assert!([Auto, Everything, Kit]
            .iter()
            .all(|b| !b.runs_indexer(false, false)));
    }

    #[test]
    fn backend_setting_reads_leniently() {
        let read = |s: &str| serde_json::from_str::<FilesBackend>(s).unwrap();
        assert_eq!(read("\"everything\""), FilesBackend::Everything);
        assert_eq!(read("\"kit\""), FilesBackend::Kit);
        assert_eq!(read("\"nonsense\""), FilesBackend::Auto);
        assert_eq!(
            serde_json::to_string(&FilesBackend::Kit).unwrap(),
            "\"kit\""
        );
    }

    #[test]
    fn reranks_candidates_like_the_own_index() {
        let engine = Fake {
            exact: vec![
                "C:\\Users\\me\\xreport.txt",
                "C:\\Users\\me\\node_modules\\report.js",
                "C:\\Windows\\report.log",
                "C:\\Users\\me\\report.txt",
            ],
            ..Default::default()
        };
        let hits = search(&engine, "report", &[], 10).unwrap();
        assert_eq!(
            paths(hits),
            ["C:\\Users\\me\\report.txt", "C:\\Users\\me\\xreport.txt"]
        );
    }

    #[test]
    fn folders_above_match_but_are_not_added_as_results() {
        let engine = Fake {
            exact: vec!["D:\\work\\kit\\notes.md"],
            ..Default::default()
        };
        let hits = search(&engine, "kit notes", &[], 10).unwrap();
        assert_eq!(paths(hits), ["D:\\work\\kit\\notes.md"]);
    }

    #[test]
    fn looks_for_abbreviations_only_when_short_of_results() {
        let engine = Fake {
            loose: vec!["C:\\code\\kit\\README.md"],
            ..Default::default()
        };
        let hits = search(&engine, "kit rd", &[], 1).unwrap();
        assert_eq!(paths(hits), ["C:\\code\\kit\\README.md"]);
        assert_eq!(*engine.passes.lock().unwrap(), [false, true]);

        let engine = Fake {
            exact: vec!["C:\\a\\plan.txt"],
            ..Default::default()
        };
        search(&engine, "plan", &[], 1).unwrap();
        assert_eq!(*engine.passes.lock().unwrap(), [false]);
    }

    #[test]
    fn opened_files_are_ranked_even_when_the_engine_omits_them() {
        let engine = Fake {
            exact: vec!["C:\\a\\plan.txt"],
            ..Default::default()
        };
        let hits = search(&engine, "plan", &["C:\\old\\big plan.txt"], 5).unwrap();
        assert_eq!(hits[0].path, "C:\\old\\big plan.txt");
        assert_eq!(hits.len(), 2);
    }
}
