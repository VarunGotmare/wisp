//! The "Brightness" command. Temporary entry point to the brightness sliders
//! until the tray flyout exists; it is not listed, only found by typing.

use super::{Action, Candidate, Kind, Provider, QueryCtx, Scope};

pub struct BrightnessProvider;

impl Provider for BrightnessProvider {
    fn name(&self) -> &'static str {
        "brightness"
    }

    fn scope(&self) -> Scope {
        Scope::Commands
    }

    fn query(&self, query: &str, ctx: &QueryCtx) -> Vec<Candidate> {
        let pattern = ctx.fuzzy.pattern(query);
        ctx.fuzzy
            .best_score(
                &pattern,
                [
                    "Brightness",
                    "monitor brightness",
                    "dim screen",
                    "backlight",
                ],
            )
            .map(|score| Candidate {
                id: "system:brightness".into(),
                title: "Brightness".into(),
                subtitle: "Adjust monitor brightness".into(),
                kind: Kind::System,
                action: Action::ShowBrightness,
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
        BrightnessProvider.query(
            q,
            &QueryCtx {
                fuzzy: &fuzzy,
                frequent: &[],
            },
        )
    }

    #[test]
    fn found_by_typing_but_never_listed() {
        assert_eq!(run("bright")[0].action, Action::ShowBrightness);
        assert_eq!(run("backlight")[0].title, "Brightness");
        assert!(run("xyzzy").is_empty());
        assert!(BrightnessProvider.browse(&[]).is_empty());
        assert!(BrightnessProvider.suggestions(&[]).is_empty());
    }
}
