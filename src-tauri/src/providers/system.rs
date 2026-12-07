//! Built-in system commands (lock, sleep, restart, shut down, empty bin).

use super::{Action, Candidate, Kind, Provider, QueryCtx, Scope};
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum SystemCommand {
    Lock,
    Sleep,
    Restart,
    Shutdown,
    EmptyRecycleBin,
}

struct Spec {
    command: SystemCommand,
    title: &'static str,
    subtitle: &'static str,
    /// Extra words that should also match ("reboot" for restart).
    aliases: &'static [&'static str],
    /// Confirmation prompt for destructive commands.
    confirm: Option<&'static str>,
}

const COMMANDS: &[Spec] = &[
    Spec {
        command: SystemCommand::Lock,
        title: "Lock",
        subtitle: "Lock this PC",
        aliases: &["lock screen", "lock computer"],
        confirm: None,
    },
    Spec {
        command: SystemCommand::Sleep,
        title: "Sleep",
        subtitle: "Put this PC to sleep",
        aliases: &["suspend", "standby"],
        confirm: None,
    },
    Spec {
        command: SystemCommand::Restart,
        title: "Restart",
        subtitle: "Restart this PC",
        aliases: &["reboot"],
        confirm: Some("Restart now? Unsaved work in open apps may be lost."),
    },
    Spec {
        command: SystemCommand::Shutdown,
        title: "Shut Down",
        subtitle: "Turn off this PC",
        aliases: &["shutdown", "power off", "turn off"],
        confirm: Some("Shut down now? Unsaved work in open apps may be lost."),
    },
    Spec {
        command: SystemCommand::EmptyRecycleBin,
        title: "Empty Recycle Bin",
        subtitle: "Permanently delete everything in the Recycle Bin",
        aliases: &["empty trash", "clear recycle bin"],
        confirm: Some("Permanently delete everything in the Recycle Bin?"),
    },
];

pub struct SystemProvider;

impl Provider for SystemProvider {
    fn name(&self) -> &'static str {
        "system"
    }

    fn scope(&self) -> Scope {
        Scope::Commands
    }

    fn browse(&self, _frequent_ids: &[String]) -> Vec<Candidate> {
        COMMANDS.iter().map(|spec| candidate(spec, 0)).collect()
    }

    fn query(&self, query: &str, ctx: &QueryCtx) -> Vec<Candidate> {
        let pattern = ctx.fuzzy.pattern(query);
        COMMANDS
            .iter()
            .filter_map(|spec| {
                let haystacks = std::iter::once(spec.title).chain(spec.aliases.iter().copied());
                let score = ctx.fuzzy.best_score(&pattern, haystacks)?;
                Some(candidate(spec, score))
            })
            .collect()
    }
}

fn candidate(spec: &Spec, score: i64) -> Candidate {
    Candidate {
        id: format!("system:{:?}", spec.command).to_lowercase(),
        title: spec.title.into(),
        subtitle: spec.subtitle.into(),
        kind: Kind::System,
        action: Action::System {
            command: spec.command,
        },
        actions: Vec::new(),
        icon_path: None,
        confirm: spec.confirm.map(Into::into),
        score,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fuzzy::Fuzzy;

    fn run(q: &str) -> Vec<Candidate> {
        let fuzzy = Fuzzy::new();
        SystemProvider.query(
            q,
            &QueryCtx {
                fuzzy: &fuzzy,
                frequent: &[],
            },
        )
    }

    #[test]
    fn matches_titles_and_aliases() {
        assert_eq!(run("lock")[0].title, "Lock");
        assert!(run("reboot").iter().any(|c| c.title == "Restart"));
        assert!(run("xyzzy").is_empty());
    }

    #[test]
    fn destructive_commands_need_confirmation() {
        for c in run("restart")
            .iter()
            .chain(&run("shut down"))
            .chain(&run("recycle"))
        {
            if matches!(
                c.action,
                Action::System {
                    command: SystemCommand::Restart
                        | SystemCommand::Shutdown
                        | SystemCommand::EmptyRecycleBin
                }
            ) {
                assert!(c.confirm.is_some(), "{} should confirm", c.title);
            }
        }
        assert!(run("lock")[0].confirm.is_none());
    }
}
