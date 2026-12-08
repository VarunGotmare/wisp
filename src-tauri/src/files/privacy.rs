//! Keeps other people's files out of what the elevated helper sends. Reading
//! the Master File Table ignores folder permissions, so the helper has to.

use super::index::{Record, DIR, NO_PARENT};
use super::usn::ROOT_ID;
use std::collections::{HashMap, HashSet};

/// Folders under the profiles folder that belong to nobody in particular.
const SHARED: [&str; 4] = ["public", "default", "default user", "all users"];

/// Which folders directly inside `parent` are hidden.
#[derive(Debug)]
pub struct Rule {
    /// Folder names from the drive root, lower-cased.
    parent: Vec<String>,
    names: Names,
}

#[derive(Debug)]
enum Names {
    AllBut(Vec<String>),
    Only(String),
}

/// `C:\Users\me` on drive `C` is `["users", "me"]`.
fn components(path: &str, letter: u8) -> Option<Vec<String>> {
    let b = path.as_bytes();
    if b.len() < 2 || !b[0].eq_ignore_ascii_case(&letter) || b[1] != b':' {
        return None;
    }
    Some(
        path[2..]
            .split('\\')
            .filter(|c| !c.is_empty())
            .map(str::to_lowercase)
            .collect(),
    )
}

/// The rules for one drive. `profiles` is the folder profiles live in, `mine`
/// the asking user's profile and `others` every other account's.
pub fn rules(
    letter: u8,
    sid: &str,
    profiles: &str,
    mine: Option<&str>,
    others: &[String],
) -> Vec<Rule> {
    let mine = mine.and_then(|m| components(m, letter));
    let mut out = vec![Rule {
        parent: vec!["$recycle.bin".into()],
        names: Names::AllBut(vec![sid.to_lowercase()]),
    }];
    if let Some(profiles) = components(profiles, letter) {
        let mut open: Vec<String> = SHARED.iter().map(|s| s.to_string()).collect();
        // My profile's name, when it sits directly in the profiles folder.
        if let Some((name, parent)) = mine.as_deref().and_then(<[String]>::split_last) {
            if parent == profiles {
                open.push(name.clone());
            }
        }
        // And the same for profiles left by the previous Windows.
        let old = std::iter::once("windows.old".to_string())
            .chain(profiles.iter().cloned())
            .collect();
        for parent in [profiles, old] {
            out.push(Rule {
                parent,
                names: Names::AllBut(open.clone()),
            });
        }
    }
    // Profiles kept elsewhere.
    for mut other in others.iter().filter_map(|o| components(o, letter)) {
        // Never one that holds mine.
        if mine.as_ref().is_some_and(|m| m.starts_with(&other)) {
            continue;
        }
        if let Some(name) = other.pop() {
            out.push(Rule {
                parent: other,
                names: Names::Only(name),
            });
        }
    }
    out
}

/// Applies the rules to one volume's records, which refer to folders by id.
pub struct Shield {
    rules: Vec<Rule>,
    /// Folders on the way to a rule's parent: id → names from the root.
    known: HashMap<u64, Vec<String>>,
    hidden: HashSet<u64>,
}

impl Shield {
    pub fn new(rules: Vec<Rule>) -> Self {
        Self {
            rules,
            known: HashMap::from([(ROOT_ID, Vec::new())]),
            hidden: HashSet::new(),
        }
    }

    /// Takes in a volume's folders, in any order.
    pub fn learn(&mut self, folders: &[Record]) {
        let mut children: HashMap<u64, Vec<&Record>> = HashMap::new();
        for r in folders.iter().filter(|r| r.parent != NO_PARENT) {
            children.entry(r.parent).or_default().push(r);
        }
        // Top down, so a parent is judged before what is in it.
        let mut queue = vec![ROOT_ID];
        while let Some(id) = queue.pop() {
            for r in children.remove(&id).unwrap_or_default() {
                self.hides(r);
                queue.push(r.id);
            }
        }
    }

    /// Whether `r` must not be sent. Folders are remembered, so changes must
    /// arrive in journal order.
    pub fn hides(&mut self, r: &Record) -> bool {
        let is_dir = r.flags & DIR != 0;
        if r.parent == NO_PARENT {
            return false;
        }
        let mut hidden = self.hidden.contains(&r.parent);
        let mut path = None;
        if !hidden && is_dir {
            if let Some(parent) = self.known.get(&r.parent) {
                let name = r.name.to_lowercase();
                hidden = self.rules.iter().any(|rule| {
                    rule.parent == *parent
                        && match &rule.names {
                            Names::AllBut(open) => !open.contains(&name),
                            Names::Only(one) => *one == name,
                        }
                });
                let mut here = parent.clone();
                here.push(name);
                path = Some(here).filter(|p| self.rules.iter().any(|r| r.parent.starts_with(p)));
            }
        }
        if is_dir {
            // It may have been moved or renamed.
            match path {
                Some(path) if !hidden => self.known.insert(r.id, path),
                _ => self.known.remove(&r.id),
            };
            if hidden {
                self.hidden.insert(r.id);
            } else {
                self.hidden.remove(&r.id);
            }
        }
        hidden
    }
}

#[cfg(test)]
mod tests {
    use super::super::index::tests::rec;
    use super::*;

    fn shield() -> Shield {
        Shield::new(rules(
            b'C',
            "S-1-5-21-1-1001",
            "C:\\Users",
            Some("C:\\Users\\me"),
            &["C:\\Users\\bob".into(), "C:\\Profiles\\carol".into()],
        ))
    }

    #[test]
    fn hides_other_profiles_and_everything_in_them() {
        let mut s = shield();
        // Deliberately children first.
        let folders = [
            rec(31, 30, "secret", DIR),
            rec(30, 10, "Bob", DIR),
            rec(20, 10, "me", DIR),
            rec(21, 10, "Public", DIR),
            rec(22, 10, "leftover-account", DIR),
            rec(10, ROOT_ID, "Users", DIR),
            rec(40, ROOT_ID, "Profiles", DIR),
            rec(41, 40, "carol", DIR),
            rec(42, 40, "shared stuff", DIR),
            rec(50, ROOT_ID, "$Recycle.Bin", DIR),
            rec(51, 50, "S-1-5-21-1-1001", DIR),
            rec(52, 50, "S-1-5-21-1-1002", DIR),
            rec(60, ROOT_ID, "Games", DIR),
            rec(61, 60, "bob", DIR),
        ];
        s.learn(&folders);
        for shown in [10, 20, 21, 40, 42, 50, 51, 60, 61] {
            let r = folders.iter().find(|r| r.id == shown).unwrap();
            assert!(!s.hides(r), "{}", r.name);
        }
        for hidden in [30, 31, 22, 41, 52] {
            let r = folders.iter().find(|r| r.id == hidden).unwrap();
            assert!(s.hides(r), "{}", r.name);
        }
        assert!(s.hides(&rec(90, 31, "payslip.pdf", 0)));
        assert!(s.hides(&rec(91, 52, "$R1", 0)));
        assert!(!s.hides(&rec(92, 20, "mine.txt", 0)));
        assert!(!s.hides(&rec(93, 10, "desktop.ini", 0)));
    }

    #[test]
    fn follows_later_changes() {
        let mut s = shield();
        // A profile made while the helper runs, before it knew of Users.
        assert!(!s.hides(&rec(10, ROOT_ID, "Users", DIR)));
        assert!(s.hides(&rec(70, 10, "newcomer", DIR)));
        assert!(s.hides(&rec(71, 70, "a.txt", 0)));
        // A folder moved into a hidden one, and back out.
        assert!(s.hides(&rec(80, 70, "project", DIR)));
        assert!(s.hides(&rec(81, 80, "b.txt", 0)));
        assert!(!s.hides(&rec(80, ROOT_ID, "project", DIR)));
        assert!(!s.hides(&rec(81, 80, "b.txt", 0)));
    }

    #[test]
    fn unknown_own_profile_hides_every_profile() {
        let mut s = Shield::new(rules(b'C', "S-1-5-21-9", "C:\\Users", None, &[]));
        s.learn(&[rec(10, ROOT_ID, "Users", DIR)]);
        assert!(s.hides(&rec(20, 10, "me", DIR)));
        assert!(!s.hides(&rec(21, 10, "Public", DIR)));
    }
}
