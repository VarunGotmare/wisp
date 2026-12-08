//! The "Pick colour" command and CSS colour names typed in the search field.
//! (Colour codes like `#6fd69a` open the colour view directly in the UI.)

use super::{Action, Candidate, ItemAction, Kind, Provider, QueryCtx, Scope};
use crate::color::{self, Format};

pub struct ColorProvider;

fn pick_command(score: i64) -> Candidate {
    Candidate {
        id: "system:pickcolor".into(),
        title: "Pick colour".into(),
        subtitle: "Grab any colour on screen".into(),
        kind: Kind::Picker,
        action: Action::PickColor,
        actions: Vec::new(),
        icon_path: None,
        confirm: None,
        score,
    }
}

/// A typed colour name.
fn named(query: &str, score: i64) -> Option<Candidate> {
    let rgb = color::named(query)?;
    let hex = rgb.hex();
    let copy = |label: &str, format| {
        ItemAction::new(
            label,
            Action::Copy {
                text: rgb.format(format),
            },
        )
    };
    Some(Candidate {
        id: format!("color:{hex}"),
        title: query.to_lowercase(),
        subtitle: format!("{hex} · {}", rgb.format(Format::Rgb)),
        kind: Kind::Color,
        action: Action::ShowColor { hex: hex.clone() },
        actions: vec![copy("Copy HEX", Format::Hex), copy("Copy RGB", Format::Rgb)],
        icon_path: None,
        confirm: None,
        score,
    })
}

impl Provider for ColorProvider {
    fn name(&self) -> &'static str {
        "color"
    }

    fn scope(&self) -> Scope {
        Scope::Commands
    }

    fn browse(&self, _frequent_ids: &[String]) -> Vec<Candidate> {
        vec![pick_command(0)]
    }

    fn query(&self, query: &str, ctx: &QueryCtx) -> Vec<Candidate> {
        let pattern = ctx.fuzzy.pattern(query);
        let aliases = [
            "Pick colour",
            "pick color",
            "color picker",
            "colour picker",
            "eyedropper",
        ];
        ctx.fuzzy
            .best_score(&pattern, aliases)
            .map(pick_command)
            .into_iter()
            // Just under an exact app match, above scattered letters.
            .chain(named(
                query,
                ctx.fuzzy.best_score(&pattern, [query]).map_or(0, |s| s - 1),
            ))
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fuzzy::Fuzzy;

    fn run(q: &str) -> Vec<Candidate> {
        let fuzzy = Fuzzy::new();
        ColorProvider.query(
            q,
            &QueryCtx {
                fuzzy: &fuzzy,
                frequent: &[],
            },
        )
    }

    #[test]
    fn finds_the_command_and_colour_names() {
        assert_eq!(run("color picker")[0].action, Action::PickColor);
        assert_eq!(run("pick col")[0].action, Action::PickColor);
        let tomato = run("Tomato");
        assert!(tomato
            .iter()
            .any(|c| c.kind == Kind::Color && c.subtitle.starts_with("#FF6347")));
        assert!(run("xyzzy").is_empty());
    }
}
