//! Files and folders (see [`crate::files`]).

use super::{Action, Candidate, ItemAction, Kind, Provider, QueryCtx, Scope};
use crate::files::backend::Missing;
use crate::files::FileSearch;
use std::path::{Path, MAIN_SEPARATOR};
use std::time::SystemTime;

/// Matches looked at per query before recency and usage reorder them.
const POOL: usize = 60;

pub struct FilesProvider(pub FileSearch);

impl Provider for FilesProvider {
    fn name(&self) -> &'static str {
        "files"
    }

    fn scope(&self) -> Scope {
        Scope::Files
    }

    fn query(&self, query: &str, ctx: &QueryCtx) -> Vec<Candidate> {
        // A full path (typed, pasted or dropped) is offered as it is.
        if let Some(is_dir) = existing_path(query) {
            return vec![candidate(query, is_dir, PATH_SCORE)];
        }
        let opened: Vec<&str> = ctx
            .frequent
            .iter()
            .filter_map(|id| id.strip_prefix("file:"))
            .collect();
        let now = SystemTime::now();
        self.0
            .search(query, &opened, POOL)
            .into_iter()
            .filter_map(|hit| {
                // A system engine reports the date and stays current. Without
                // one, the stat also drops anything deleted since indexing.
                let (modified, is_dir) = match hit.modified {
                    Some(modified) => (Some(modified), hit.is_dir),
                    None => {
                        let meta = std::fs::metadata(&hit.path).ok()?;
                        (meta.modified().ok(), meta.is_dir())
                    }
                };
                let age = modified
                    .and_then(|m| now.duration_since(m).ok())
                    .map_or(0, |d| d.as_secs());
                let score = hit.score as i64 + recency_boost(age);
                Some(candidate(&hit.path, is_dir, score))
            })
            .collect()
    }

    /// Files opened before.
    fn suggestions(&self, frequent_ids: &[String]) -> Vec<Candidate> {
        frequent_ids
            .iter()
            .filter_map(|id| id.strip_prefix("file:"))
            .filter_map(|path| {
                let meta = std::fs::metadata(path).ok()?;
                Some(candidate(path, meta.is_dir(), 0))
            })
            .collect()
    }

    fn browse(&self, frequent_ids: &[String]) -> Vec<Candidate> {
        let mut out = self.suggestions(frequent_ids);
        if self.0.offers_drives() {
            out.push(index_drives_row());
        }
        if let Some(missing) = self.0.missing_engine() {
            out.push(everything_row(missing));
        }
        out
    }
}

/// Above any fuzzy match.
const PATH_SCORE: i64 = 10_000;

/// `Some(is_dir)` if the query is an existing `X:\…` path. Network paths are
/// left alone: merely looking at one would send the user's sign-in to it.
pub fn existing_path(query: &str) -> Option<bool> {
    let bytes = query.as_bytes();
    let drive = bytes.len() >= 3 && bytes[0].is_ascii_alphabetic() && bytes[1..3] == *b":\\";
    if !drive {
        return None;
    }
    std::fs::metadata(query).ok().map(|m| m.is_dir())
}

/// `age` is seconds since the file was last modified.
fn recency_boost(age: u64) -> i64 {
    const DAY: u64 = 86_400;
    match age {
        a if a < DAY => 30,
        a if a < 7 * DAY => 20,
        a if a < 30 * DAY => 10,
        _ => 0,
    }
}

fn is_executable(path: &str) -> bool {
    Path::new(path)
        .extension()
        .and_then(|e| e.to_str())
        .is_some_and(|e| {
            ["exe", "bat", "cmd", "com"]
                .iter()
                .any(|x| e.eq_ignore_ascii_case(x))
        })
}

pub fn candidate(path: &str, is_dir: bool, score: i64) -> Candidate {
    let (parent, name) = match path.rsplit_once(MAIN_SEPARATOR) {
        Some((parent, name)) if !name.is_empty() => (parent, name),
        _ => ("", path),
    };
    let owned = || path.to_string();
    let mut actions = vec![
        ItemAction::new("Open containing folder", Action::Reveal { path: owned() }),
        ItemAction::new("Copy path", Action::Copy { text: owned() }),
    ];
    if !is_dir && is_executable(path) {
        actions.push(ItemAction::new(
            "Run as administrator",
            Action::RunAsAdmin { path: owned() },
        ));
    }
    Candidate {
        id: format!("file:{path}"),
        title: name.to_string(),
        subtitle: parent.to_string(),
        kind: if is_dir { Kind::Folder } else { Kind::File },
        action: Action::Launch { target: owned() },
        actions,
        icon_path: None,
        confirm: None,
        score,
    }
}

fn index_drives_row() -> Candidate {
    Candidate {
        id: "files:index-drives".into(),
        title: "Search whole drives".into(),
        subtitle: "Index every NTFS drive. Windows asks for admin permission.".into(),
        kind: Kind::System,
        action: Action::IndexDrives,
        actions: Vec::new(),
        icon_path: None,
        confirm: None,
        score: 0,
    }
}

/// One line offering the faster search; Wisp never installs it.
fn everything_row(missing: Missing) -> Candidate {
    let (title, subtitle, action) = match missing {
        Missing::NotInstalled => (
            "Install Everything for instant whole-drive search",
            "Free, from voidtools.com. Opens the website.".to_string(),
            Action::OpenUrl {
                url: "https://www.voidtools.com/".into(),
            },
        ),
        Missing::NotRunning(exe) => (
            "Start Everything for instant whole-drive search",
            "Installed but not running.".to_string(),
            Action::Launch {
                target: exe.to_string_lossy().into_owned(),
            },
        ),
    };
    Candidate {
        id: "files:everything".into(),
        title: title.into(),
        subtitle,
        kind: Kind::System,
        action,
        actions: Vec::new(),
        icon_path: None,
        confirm: None,
        score: 0,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn splits_path_and_offers_actions() {
        let c = candidate("C:\\tools\\App.EXE", false, 1);
        assert_eq!(
            (c.title.as_str(), c.subtitle.as_str()),
            ("App.EXE", "C:\\tools")
        );
        let labels: Vec<_> = c.actions.iter().map(|a| a.label.as_str()).collect();
        assert_eq!(
            labels,
            [
                "Open containing folder",
                "Copy path",
                "Run as administrator"
            ]
        );
        assert_eq!(candidate("C:\\a.txt", false, 1).actions.len(), 2);
        assert_eq!(candidate("C:\\x.exe", true, 1).actions.len(), 2);
    }

    #[test]
    fn hints_at_everything_without_installing_it() {
        let row = everything_row(Missing::NotInstalled);
        assert!(matches!(row.action, Action::OpenUrl { url } if url.contains("voidtools.com")));
        let row = everything_row(Missing::NotRunning("C:\\E\\Everything.exe".into()));
        assert!(matches!(row.action, Action::Launch { .. }));
    }

    #[test]
    fn recent_files_rank_higher() {
        assert!(recency_boost(60) > recency_boost(3 * 86_400));
        assert!(recency_boost(3 * 86_400) > recency_boost(400 * 86_400));
    }
}
