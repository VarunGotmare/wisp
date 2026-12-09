//! Runs every provider, merges and ranks their candidates.

use crate::fuzzy::Fuzzy;
use crate::providers::{Action, Candidate, ItemAction, Kind, Provider, QueryCtx, Scope};
use crate::usage::UsageStore;
use base64::Engine as _;
use serde::Serialize;
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::Mutex;

/// What the UI receives for each row.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ResultItem {
    pub id: String,
    pub title: String,
    pub subtitle: String,
    pub kind: Kind,
    pub action: Action,
    pub actions: Vec<ItemAction>,
    /// `data:image/png;base64,…`, when an icon is cached.
    pub icon: Option<String>,
    pub confirm: Option<String>,
}

/// Rows returned inside a scope.
const SCOPED_LIMIT: usize = 30;
/// How many often-used ids providers are told about.
const FREQUENT: usize = 50;
/// Files added to the root list, on top of the other results.
const FILES_IN_ALL: usize = 4;

pub struct Engine {
    providers: Vec<Box<dyn Provider>>,
    fuzzy: Fuzzy,
    pub usage: UsageStore,
    /// The actions of the rows the latest search returned, by result id.
    /// `run_action` only runs what is in here; it is replaced on every search,
    /// so it never holds more than one result list.
    offered: Mutex<HashMap<String, Vec<Action>>>,
}

impl Engine {
    pub fn new(providers: Vec<Box<dyn Provider>>, usage: UsageStore) -> Self {
        let names: Vec<_> = providers.iter().map(|p| p.name()).collect();
        log::debug!("search providers: {names:?}");
        Self {
            providers,
            fuzzy: Fuzzy::new(),
            usage,
            offered: Mutex::default(),
        }
    }

    /// Remembers what `items` allow, replacing the previous list.
    pub fn offer(&self, items: &[ResultItem]) {
        let offered = items
            .iter()
            .map(|i| {
                let actions = std::iter::once(&i.action)
                    .chain(i.actions.iter().map(|a| &a.action))
                    .cloned()
                    .collect();
                (i.id.clone(), actions)
            })
            .collect();
        *self.offered.lock().unwrap_or_else(|e| e.into_inner()) = offered;
    }

    /// Whether a result with this id was offered with exactly this action.
    pub fn is_offered(&self, id: &str, action: &Action) -> bool {
        self.offered
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .get(id)
            .is_some_and(|actions| actions.contains(action))
    }

    pub fn search(&self, query: &str, scope: Scope, limit: usize, now: u64) -> Vec<ResultItem> {
        self.search_unless(query, scope, limit, now, &|| false)
    }

    /// [`search`](Self::search) that gives up (with nothing) as soon as `stale`
    /// says a newer query has replaced this one, so fast typing does not queue
    /// up work nobody will look at.
    pub fn search_unless(
        &self,
        query: &str,
        scope: Scope,
        limit: usize,
        now: u64,
        stale: &dyn Fn() -> bool,
    ) -> Vec<ResultItem> {
        self.rank_unless(query, scope, limit, now, stale)
            .into_iter()
            .map(to_item)
            .collect()
    }

    /// Ranked candidates without icon loading (separate so it is testable).
    #[cfg(test)]
    pub fn rank(&self, query: &str, scope: Scope, limit: usize, now: u64) -> Vec<Candidate> {
        self.rank_unless(query, scope, limit, now, &|| false)
    }

    fn rank_unless(
        &self,
        query: &str,
        scope: Scope,
        limit: usize,
        now: u64,
        stale: &dyn Fn() -> bool,
    ) -> Vec<Candidate> {
        let query = query.trim();
        let providers = || {
            self.providers
                .iter()
                .filter(move |p| scope == Scope::All || p.scope() == scope)
        };
        // A scoped view scrolls, so it can hold more than the root list.
        let limit = if scope == Scope::All {
            limit
        } else {
            SCOPED_LIMIT.max(limit)
        };
        if query.is_empty() {
            let frequent = self.usage.top(limit, now);
            let mut out: Vec<Candidate> = providers()
                .flat_map(|p| match scope {
                    Scope::All => p.suggestions(&frequent),
                    _ => p.browse(&frequent),
                })
                .collect();
            let pos = |id: &str| frequent.iter().position(|f| f == id).unwrap_or(usize::MAX);
            out.sort_by_key(|c| pos(&c.id));
            out.truncate(limit);
            return out;
        }

        let frequent = self.usage.top(FREQUENT, now);
        let ctx = QueryCtx {
            fuzzy: &self.fuzzy,
            frequent: &frequent,
        };
        // One letter would match half the disk: wait for two in the root list.
        let skip_files = scope == Scope::All && query.chars().count() < 2;
        let mut out: Vec<Candidate> = Vec::new();
        for p in providers().filter(|p| !(skip_files && p.scope() == Scope::Files)) {
            if stale() {
                return Vec::new();
            }
            out.extend(p.query(query, &ctx));
        }
        // Only launched ids have usage, so this is a no-op for calc/web.
        for c in &mut out {
            c.score += self.usage.boost(&c.id, now);
        }
        // Stable sort: ties keep provider order, then title order.
        out.sort_by(|a, b| b.score.cmp(&a.score).then_with(|| a.title.cmp(&b.title)));

        // Keep the web fallback even when there are more matches than fit.
        let fallback_at = out.iter().position(|c| c.kind == Kind::Web);
        let fallback = fallback_at.map(|i| out.remove(i));
        // In the root list files get their own few rows, so a disk full of
        // matches cannot push out apps and commands (or the reverse).
        let mut files = Vec::new();
        if scope == Scope::All {
            (files, out) = out
                .into_iter()
                .partition(|c| matches!(c.kind, Kind::File | Kind::Folder));
            files.truncate(FILES_IN_ALL);
        }
        out.truncate(limit.saturating_sub(fallback.is_some() as usize));
        out.append(&mut files);
        out.sort_by(|a, b| b.score.cmp(&a.score).then_with(|| a.title.cmp(&b.title)));
        out.extend(fallback);
        out
    }

    /// Records a launch. Apps, system commands and files count towards
    /// ranking; calculator answers and web searches are one-offs.
    pub fn record_launch(&self, id: &str, now: u64) {
        if ["app:", "system:", "file:"]
            .iter()
            .any(|prefix| id.starts_with(prefix))
        {
            self.usage.record(id, now);
        }
    }
}

/// Icons already read and encoded, by cache file: a keystroke re-lists mostly
/// the same few apps, and reading and encoding them each time is wasted work.
static ICONS: Mutex<Option<HashMap<PathBuf, String>>> = Mutex::new(None);
/// Past this many (a few hundred KB), the cache starts over.
const ICONS_KEPT: usize = 400;

fn icon_data_uri(path: &Path) -> Option<String> {
    if let Some(hit) = ICONS
        .lock()
        .ok()
        .and_then(|icons| icons.as_ref()?.get(path).cloned())
    {
        return Some(hit);
    }
    let bytes = std::fs::read(path).ok()?;
    let uri = format!(
        "data:image/png;base64,{}",
        base64::engine::general_purpose::STANDARD.encode(bytes)
    );
    if let Ok(mut icons) = ICONS.lock() {
        let icons = icons.get_or_insert_with(HashMap::new);
        if icons.len() >= ICONS_KEPT {
            icons.clear();
        }
        icons.insert(path.to_path_buf(), uri.clone());
    }
    Some(uri)
}

fn to_item(c: Candidate) -> ResultItem {
    let icon = c.icon_path.as_deref().and_then(icon_data_uri);
    ResultItem {
        id: c.id,
        title: c.title,
        subtitle: c.subtitle,
        kind: c.kind,
        action: c.action,
        actions: c.actions,
        icon,
        confirm: c.confirm,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::providers::apps::{AppEntry, AppsProvider};
    use crate::providers::{calc::CalcProvider, system::SystemProvider, web::WebSearchProvider};

    fn app(name: &str) -> AppEntry {
        AppEntry {
            name: name.into(),
            target: format!("C:\\{name}.lnk"),
            location: "Start Menu".into(),
        }
    }

    fn engine() -> Engine {
        Engine::new(
            vec![
                Box::new(CalcProvider),
                Box::new(AppsProvider::with_entries(vec![
                    app("Notepad"),
                    app("Notepad++"),
                    app("Node.js"),
                    app("Google Chrome"),
                ])),
                Box::new(SystemProvider),
                Box::new(WebSearchProvider),
            ],
            UsageStore::in_memory(),
        )
    }

    fn titles(c: &[Candidate]) -> Vec<&str> {
        c.iter().map(|c| c.title.as_str()).collect()
    }

    #[test]
    fn only_offered_actions_are_accepted() {
        let e = engine();
        let items = e.search("lock", Scope::Commands, 8, 0);
        let item = &items[0];
        assert!(!e.is_offered(&item.id, &item.action));
        e.offer(&items);
        assert!(e.is_offered(&item.id, &item.action));
        // Same id with a different action, or an unknown id, is refused.
        let other = Action::Launch {
            target: "C:\\evil.exe".into(),
        };
        assert!(!e.is_offered(&item.id, &other));
        assert!(!e.is_offered("app:evil", &other));
        // The next search replaces the list.
        e.offer(&[]);
        assert!(!e.is_offered(&item.id, &item.action));
    }

    #[test]
    fn a_search_replaced_by_a_newer_one_gives_up() {
        let e = engine();
        assert!(e.search_unless("no", Scope::All, 8, 0, &|| true).is_empty());
        assert!(!e.search_unless("no", Scope::All, 8, 0, &|| false).is_empty());
    }

    #[test]
    fn icons_are_read_once_and_served_from_memory() {
        let dir = std::env::temp_dir().join(format!("wisp-icons-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let file = dir.join("a.png");
        std::fs::write(&file, b"png").unwrap();
        let first = icon_data_uri(&file).unwrap();
        assert!(first.starts_with("data:image/png;base64,"));
        // Gone from disk, still answered: it came from memory.
        std::fs::remove_dir_all(&dir).unwrap();
        assert_eq!(icon_data_uri(&file), Some(first));
        assert_eq!(icon_data_uri(&dir.join("missing.png")), None);
    }

    #[test]
    fn web_fallback_is_always_last() {
        let e = engine();
        let r = e.rank("no", Scope::All, 3, 0);
        assert_eq!(r.len(), 3);
        assert_eq!(r.last().unwrap().kind, Kind::Web);
        let r = e.rank("qqqqq", Scope::All, 8, 0);
        assert_eq!(titles(&r), ["Search Google for \u{201c}qqqqq\u{201d}"]);
    }

    #[test]
    fn calculator_result_comes_first() {
        let r = engine().rank("2+2", Scope::All, 8, 0);
        assert_eq!(r[0].kind, Kind::Calc);
        assert_eq!(r[0].title, "4");
    }

    #[test]
    fn frequency_boost_changes_order() {
        let e = engine();
        let before = e.rank("note", Scope::All, 8, 0);
        assert_eq!(before[0].title, "Notepad");
        for _ in 0..5 {
            e.record_launch("app:notepad++", 0);
        }
        let after = e.rank("note", Scope::All, 8, 0);
        assert_eq!(after[0].title, "Notepad++");
    }

    #[test]
    fn empty_query_shows_frequent_apps() {
        let e = engine();
        assert!(e.rank("", Scope::All, 8, 0).is_empty());
        e.record_launch("app:google chrome", 0);
        e.record_launch("web:google", 0); // not tracked
        let r = e.rank("  ", Scope::All, 8, 0);
        assert_eq!(titles(&r), ["Google Chrome"]);
    }

    #[test]
    fn scope_limits_providers() {
        let e = engine();
        let r = e.rank("lock", Scope::Commands, 8, 0);
        assert!(r.iter().all(|c| c.kind == Kind::System) && !r.is_empty());
        assert!(e.rank("qqqqq", Scope::Apps, 8, 0).is_empty());
        let all_apps = e.rank("", Scope::Apps, 8, 0);
        assert_eq!(all_apps.len(), 4);
        assert!(all_apps.iter().all(|c| c.kind == Kind::App));
    }

    #[test]
    fn files_get_extra_rows_and_need_two_letters_at_root() {
        struct Many;
        impl Provider for Many {
            fn name(&self) -> &'static str {
                "many"
            }
            fn scope(&self) -> Scope {
                Scope::Files
            }
            fn query(&self, _: &str, _: &QueryCtx) -> Vec<Candidate> {
                (0..10)
                    .map(|i| {
                        let path = format!("C:\\no{i}.txt");
                        crate::providers::files::candidate(&path, false, 500)
                    })
                    .collect()
            }
        }
        let e = Engine::new(
            vec![
                Box::new(Many),
                Box::new(AppsProvider::with_entries(vec![app("Notepad")])),
                Box::new(WebSearchProvider),
            ],
            UsageStore::in_memory(),
        );
        let r = e.rank("no", Scope::All, 3, 0);
        let kinds: Vec<_> = r.iter().map(|c| c.kind).collect();
        assert_eq!(kinds.iter().filter(|k| **k == Kind::File).count(), 4);
        assert!(kinds.contains(&Kind::App), "{kinds:?}");
        assert_eq!(kinds.last(), Some(&Kind::Web));
        assert!(e
            .rank("n", Scope::All, 8, 0)
            .iter()
            .all(|c| c.kind != Kind::File));
        assert_eq!(e.rank("n", Scope::Files, 8, 0).len(), 10);
    }
}
