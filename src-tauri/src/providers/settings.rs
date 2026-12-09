//! The "Settings" command, which opens Kit's Settings window. Not listed;
//! found by typing.

use super::{Action, Candidate, Kind, Provider, QueryCtx, Scope};

pub struct SettingsProvider;

impl Provider for SettingsProvider {
    fn name(&self) -> &'static str {
        "settings"
    }

    fn scope(&self) -> Scope {
        Scope::Commands
    }

    fn query(&self, query: &str, ctx: &QueryCtx) -> Vec<Candidate> {
        let pattern = ctx.fuzzy.pattern(query);
        ctx.fuzzy
            .best_score(
                &pattern,
                ["Settings", "Kit settings", "preferences", "options", "hotkey"],
            )
            .map(|score| Candidate {
                id: "system:settings".into(),
                title: "Settings".into(),
                subtitle: "Open Kit's settings".into(),
                kind: Kind::System,
                action: Action::ShowSettings,
                actions: Vec::new(),
                icon_path: None,
                confirm: None,
                score,
            })
            .into_iter()
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fuzzy::Fuzzy;

    fn run(q: &str) -> Vec<Candidate> {
        let fuzzy = Fuzzy::new();
        SettingsProvider.query(
            q,
            &QueryCtx {
                fuzzy: &fuzzy,
                frequent: &[],
            },
        )
    }

    #[test]
    fn found_by_typing_but_never_listed() {
        assert_eq!(run("settings")[0].action, Action::ShowSettings);
        assert_eq!(run("prefer")[0].title, "Settings");
        assert!(run("xyzzy").is_empty());
        assert!(SettingsProvider.browse(&[]).is_empty());
    }
}
