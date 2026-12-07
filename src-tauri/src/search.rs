//! Runs every provider, merges and ranks their candidates.

use crate::fuzzy::Fuzzy;
use crate::providers::{Action, Candidate, Kind, Provider, QueryCtx, Scope};
use crate::usage::UsageStore;
use base64::Engine as _;
use serde::Serialize;

/// What the UI receives for each row.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ResultItem {
    pub id: String,
    pub title: String,
    pub subtitle: String,
    pub kind: Kind,
    pub action: Action,
    /// `data:image/png;base64,…`, when an icon is cached.
    pub icon: Option<String>,
    pub confirm: Option<String>,
}

/// Rows returned inside a scope.
const SCOPED_LIMIT: usize = 30;

pub struct Engine {
    providers: Vec<Box<dyn Provider>>,
    fuzzy: Fuzzy,
    pub usage: UsageStore,
}

impl Engine {
    pub fn new(providers: Vec<Box<dyn Provider>>, usage: UsageStore) -> Self {
        let names: Vec<_> = providers.iter().map(|p| p.name()).collect();
        log::debug!("search providers: {names:?}");
        Self {
            providers,
            fuzzy: Fuzzy::new(),
            usage,
        }
    }

    pub fn search(&self, query: &str, scope: Scope, limit: usize, now: u64) -> Vec<ResultItem> {
        self.rank(query, scope, limit, now)
            .into_iter()
            .map(to_item)
            .collect()
    }

    /// Ranked candidates without icon loading (separate so it is testable).
    pub fn rank(&self, query: &str, scope: Scope, limit: usize, now: u64) -> Vec<Candidate> {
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

        let ctx = QueryCtx { fuzzy: &self.fuzzy };
        let mut out: Vec<Candidate> = providers().flat_map(|p| p.query(query, &ctx)).collect();
        // Only launched ids have usage, so this is a no-op for calc/web.
        for c in &mut out {
            c.score += self.usage.boost(&c.id, now);
        }
        // Stable sort: ties keep provider order, then title order.
        out.sort_by(|a, b| b.score.cmp(&a.score).then_with(|| a.title.cmp(&b.title)));

        // Keep the web fallback even when there are more matches than fit.
        let fallback_at = out.iter().position(|c| c.kind == Kind::Web);
        let fallback = fallback_at.map(|i| out.remove(i));
        out.truncate(limit.saturating_sub(fallback.is_some() as usize));
        out.extend(fallback);
        out
    }

    /// Records a launch. Only apps and system commands count towards
    /// ranking; calculator answers and web searches are one-offs.
    pub fn record_launch(&self, id: &str, now: u64) {
        if id.starts_with("app:") || id.starts_with("system:") {
            self.usage.record(id, now);
        }
    }
}

fn to_item(c: Candidate) -> ResultItem {
    let icon = c
        .icon_path
        .as_deref()
        .and_then(|p| std::fs::read(p).ok())
        .map(|bytes| {
            format!(
                "data:image/png;base64,{}",
                base64::engine::general_purpose::STANDARD.encode(bytes)
            )
        });
    ResultItem {
        id: c.id,
        title: c.title,
        subtitle: c.subtitle,
        kind: c.kind,
        action: c.action,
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
}
