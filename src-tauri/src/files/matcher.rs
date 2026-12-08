//! Listary-style matching: every keyword must hit the name or a folder above
//! it, preferring word starts and abbreviations ("kit rd" → `kit\README.md`,
//! "ppt q3" → `Q3 deck.pptx`). Noise folders are skipped here, so the index
//! itself stays a faithful copy of the volume.

use super::index::{char_mask, Entry, Index, DIR, HIDDEN, NO_PARENT, SYSTEM};
use std::collections::{HashMap, HashSet};

const MAX_TOKENS: usize = 6;
/// At least the most the launch history can add later (see `usage`).
const FAVOURITE_BOOST: i32 = 80;
/// Folders this deep are rare; longer chains are broken loops.
const MAX_DEPTH: usize = 128;
/// Taken off anything installed rather than made by the user. More than the
/// recency boost, so a freshly updated program does not outrank their files.
const INSTALLED_PENALTY: i32 = 40;
/// Below this many entries one thread is faster than several.
const PARALLEL_FROM: usize = 50_000;

pub struct Query {
    tokens: Vec<(Vec<char>, u64)>,
}

impl Query {
    /// The keywords of a query, lower-cased.
    pub fn words(text: &str) -> Vec<String> {
        text.to_lowercase()
            .split(|c: char| c.is_whitespace() || c == '\\' || c == '/')
            .filter(|t| !t.is_empty())
            .take(MAX_TOKENS)
            .map(str::to_string)
            .collect()
    }

    pub fn new(text: &str) -> Option<Self> {
        let tokens: Vec<_> = Self::words(text)
            .iter()
            .map(|t| (t.chars().collect(), char_mask(t)))
            .collect();
        (!tokens.is_empty()).then_some(Self { tokens })
    }
}

/// Reused per thread: the name being scored, lower-cased, with word starts.
#[derive(Default)]
struct Name {
    chars: Vec<char>,
    start: Vec<bool>,
}

impl Name {
    fn load(&mut self, name: &str) {
        self.chars.clear();
        self.start.clear();
        let mut prev: Option<char> = None;
        for c in name.chars() {
            let start = c.is_alphanumeric()
                && prev.is_none_or(|p| {
                    !p.is_alphanumeric()
                        || (p.is_lowercase() && c.is_uppercase())
                        || p.is_numeric() != c.is_numeric()
                });
            // A leading dot or symbol can still be typed.
            self.start.push(start || prev.is_none());
            self.chars.push(c.to_lowercase().next().unwrap_or(c));
            prev = Some(c);
        }
    }

    /// 0 when the token does not match.
    fn score(&self, token: &[char]) -> u8 {
        let (n, m) = (self.chars.len(), token.len());
        if m == 0 || m > n {
            return 0;
        }
        let at = |i: usize| self.chars[i..].starts_with(token);
        if at(0) {
            let stem = self.chars.iter().rposition(|&c| c == '.').unwrap_or(n);
            return if m == n || m == stem { 100 } else { 85 };
        }
        let mut inside = false;
        for (i, &start) in self.start.iter().enumerate().take(n - m + 1).skip(1) {
            if at(i) {
                if start {
                    return 70;
                }
                inside = true;
            }
        }
        if self.is_abbreviation(token) {
            return 60;
        }
        if inside {
            return 45;
        }
        if m >= 2 && self.is_loose(token) {
            // Abbreviating how the name begins ("rd" for readme) is likelier.
            let from_the_start = self.is_loose_at(0, token);
            return if from_the_start { 40 } else { 25 };
        }
        0
    }

    /// Every character either starts a word or continues the previous one:
    /// "vsc" → "Visual Studio Code", "viscode" too.
    fn is_abbreviation(&self, token: &[char]) -> bool {
        let n = self.chars.len();
        // reach[i]: the token so far can end on character i.
        let mut reach: Vec<bool> = (0..n)
            .map(|i| self.start[i] && self.chars[i] == token[0])
            .collect();
        for &t in &token[1..] {
            let mut next = vec![false; n];
            let mut earlier = false;
            for i in 1..n {
                let adjacent = reach[i - 1];
                earlier |= adjacent;
                next[i] = self.chars[i] == t && (adjacent || (self.start[i] && earlier));
            }
            reach = next;
        }
        reach.contains(&true)
    }

    /// In order from a word start without wandering too far: "rd" → "readme".
    fn is_loose(&self, token: &[char]) -> bool {
        (0..self.chars.len())
            .filter(|&i| self.start[i])
            .any(|i| self.is_loose_at(i, token))
    }

    fn is_loose_at(&self, i: usize, token: &[char]) -> bool {
        let end = (i + token.len() * 2 + 2).min(self.chars.len());
        let mut rest = self.chars[i..end].iter();
        self.chars[i] == token[0] && token.iter().all(|t| rest.any(|c| c == t))
    }
}

/// What a folder passes down to everything inside it.
#[derive(Clone, Copy, Default)]
struct DirInfo {
    scores: [u8; MAX_TOKENS],
    excluded: bool,
    in_app_data: bool,
    installed: bool,
    depth: u8,
}

/// Folders left out of results, with their contents.
pub fn is_noise_dir(name: &str, parent_name: &str, parent_is_drive: bool, app_data: bool) -> bool {
    let is = |s: &str| name.eq_ignore_ascii_case(s);
    is("$recycle.bin")
        || is("node_modules")
        || is(".git")
        || is("system volume information")
        // Build output and package stores.
        || is("target")
        || is("dist")
        || is("__pycache__")
        || is(".next")
        || is(".venv")
        || (parent_name.eq_ignore_ascii_case(".cargo") && is("registry"))
        || (parent_name.eq_ignore_ascii_case(".rustup") && is("toolchains"))
        || (parent_is_drive && (is("windows") || name.starts_with('$')))
        || (parent_name.eq_ignore_ascii_case("appdata") && (is("local") || is("locallow")))
        || (app_data && name.to_ascii_lowercase().contains("cache"))
}

struct Scan<'a> {
    index: &'a Index,
    query: &'a Query,
    dirs: HashMap<u64, Option<DirInfo>>,
    name: Name,
}

impl Scan<'_> {
    /// `None` when the chain up to the root is broken.
    fn dir(&mut self, id: u64, depth: usize) -> Option<DirInfo> {
        if let Some(known) = self.dirs.get(&id) {
            return *known;
        }
        let info = self.compute_dir(id, depth);
        self.dirs.insert(id, info);
        info
    }

    fn compute_dir(&mut self, id: u64, depth: usize) -> Option<DirInfo> {
        let index = self.index;
        let e = *index.get(id)?;
        let name = index.name(&e);
        if e.parent == NO_PARENT {
            // A root is a drive or one of the fallback folders; neither its
            // drive letter nor the path above it takes part in matching.
            let mut info = DirInfo::default();
            let leaf = name.rsplit('\\').next().unwrap_or(name);
            if !leaf.ends_with(':') {
                self.add_scores(&mut info, leaf);
            }
            return Some(info);
        }
        if depth > MAX_DEPTH {
            return None;
        }
        let mut info = self.dir(e.parent, depth + 1)?;
        let parent = index.get(e.parent)?;
        let parent_name = index.name(parent);
        let parent_is_drive = parent.parent == NO_PARENT && parent_name.ends_with(':');
        info.excluded |= is_noise_dir(name, parent_name, parent_is_drive, info.in_app_data);
        info.in_app_data |= name.eq_ignore_ascii_case("appdata");
        info.installed |= info.in_app_data
            || (parent_is_drive
                && ["program files", "program files (x86)", "programdata"]
                    .iter()
                    .any(|p| name.eq_ignore_ascii_case(p)));
        info.depth = info.depth.saturating_add(1);
        self.add_scores(&mut info, name);
        Some(info)
    }

    fn add_scores(&mut self, info: &mut DirInfo, name: &str) {
        self.name.load(name);
        for (i, (token, _)) in self.query.tokens.iter().enumerate() {
            info.scores[i] = info.scores[i].max(self.name.score(token));
        }
    }

    fn entry(&mut self, e: &Entry) -> Option<i32> {
        let query = self.query;
        if !query.tokens.iter().any(|(_, mask)| mask & !e.mask == 0)
            || e.parent == NO_PARENT
            || e.flags & (HIDDEN | SYSTEM) == (HIDDEN | SYSTEM)
        {
            return None;
        }
        let index = self.index;
        let name = index.name(e);
        let mut own = [0u8; MAX_TOKENS];
        self.name.load(name);
        for (i, (token, mask)) in query.tokens.iter().enumerate() {
            if mask & !e.mask == 0 {
                own[i] = self.name.score(token);
            }
        }
        // At least one keyword has to be about the entry itself.
        if own == [0; MAX_TOKENS] {
            return None;
        }
        let above = self.dir(e.parent, 0)?;
        if above.excluded {
            return None;
        }
        if e.flags & DIR != 0 {
            let parent = index.get(e.parent)?;
            let parent_name = index.name(parent);
            let drive = parent.parent == NO_PARENT && parent_name.ends_with(':');
            if is_noise_dir(name, parent_name, drive, above.in_app_data) {
                return None;
            }
        }
        let mut total = 0i32;
        for i in 0..query.tokens.len() {
            // A folder match counts for less than a name match, unless the
            // folder's whole name was typed.
            let s = match (own[i], above.scores[i]) {
                (0, 100) => 90,
                (0, folder) => (folder as u16 * 2 / 3) as u8,
                (name, _) => name,
            };
            if s == 0 {
                return None;
            }
            total += s as i32;
        }
        let length = (name.len() / 8).min(10) as i32;
        let depth = above.depth.min(12) as i32;
        let installed = if above.installed {
            INSTALLED_PENALTY
        } else {
            0
        };
        Some(total * 2 / query.tokens.len() as i32 - length - depth - installed)
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Hit {
    pub path: String,
    pub is_dir: bool,
    pub score: i32,
    /// Set when the index that found it knows.
    pub modified: Option<std::time::SystemTime>,
}

/// Best `limit` matches. Names in `favourites` (lower case) get a head start
/// so often-opened files survive the cut.
pub fn search(
    index: &Index,
    query: &Query,
    favourites: &HashSet<String>,
    limit: usize,
) -> Vec<Hit> {
    let entries = index.entries();
    let threads = if entries.len() < PARALLEL_FROM {
        1
    } else {
        std::thread::available_parallelism().map_or(4, |n| n.get().min(8))
    };
    let chunk = entries.len().div_ceil(threads).max(1);

    let scan_chunk = |part: &[Entry]| {
        let mut scan = Scan {
            index,
            query,
            dirs: HashMap::new(),
            name: Name::default(),
        };
        let mut best: Vec<(i32, u64)> = Vec::new();
        for e in part {
            let Some(mut score) = scan.entry(e) else {
                continue;
            };
            if !favourites.is_empty() && favourites.contains(&index.name(e).to_lowercase()) {
                score += FAVOURITE_BOOST;
            }
            best.push((score, e.id));
            if best.len() >= limit * 8 {
                keep_best(&mut best, limit);
            }
        }
        keep_best(&mut best, limit);
        best
    };

    let mut best: Vec<(i32, u64)> = std::thread::scope(|s| {
        let handles: Vec<_> = entries
            .chunks(chunk)
            .map(|part| s.spawn(move || scan_chunk(part)))
            .collect();
        handles
            .into_iter()
            .flat_map(|h| h.join().unwrap_or_default())
            .collect()
    });
    keep_best(&mut best, limit);
    best.into_iter()
        .filter_map(|(score, id)| {
            Some(Hit {
                path: index.path(id)?,
                is_dir: index.get(id)?.flags & DIR != 0,
                score,
                modified: None,
            })
        })
        .collect()
}

fn keep_best(v: &mut Vec<(i32, u64)>, limit: usize) {
    v.sort_unstable_by(|a, b| b.0.cmp(&a.0).then(a.1.cmp(&b.1)));
    v.truncate(limit);
}

#[cfg(test)]
mod tests {
    use super::super::index::tests::{rec, sample};
    use super::*;

    fn paths(index: &Index, q: &str) -> Vec<String> {
        search(index, &Query::new(q).unwrap(), &HashSet::new(), 10)
            .into_iter()
            .map(|h| h.path)
            .collect()
    }

    fn score(name: &str, token: &str) -> u8 {
        let mut n = Name::default();
        n.load(name);
        n.score(&token.chars().collect::<Vec<_>>())
    }

    #[test]
    fn ranks_match_kinds() {
        assert_eq!(score("notes.txt", "notes"), 100);
        assert_eq!(score("notes.txt", "note"), 85);
        assert_eq!(score("my notes.txt", "note"), 70);
        assert_eq!(score("Visual Studio Code", "vsc"), 60);
        assert_eq!(score("budgetReport", "br"), 60);
        assert_eq!(score("keynotes", "note"), 45);
        assert_eq!(score("README.md", "rd"), 40);
        assert_eq!(score("my README.md", "rd"), 25);
        assert_eq!(score("README.md", "zz"), 0);
        assert_eq!(score("standard", "rd"), 45);
    }

    #[test]
    fn listary_examples() {
        let ix = sample();
        assert_eq!(paths(&ix, "kit rd"), ["C:\\Users\\me\\kit\\README.md"]);
        assert_eq!(paths(&ix, "kit/rd"), ["C:\\Users\\me\\kit\\README.md"]);
        assert_eq!(paths(&ix, "ppt q3"), ["C:\\Users\\me\\Q3 deck.pptx"]);
    }

    #[test]
    fn every_keyword_must_match_and_one_must_hit_the_name() {
        let ix = sample();
        assert!(paths(&ix, "kit zzz").is_empty());
        // "users" is only a folder above these, so they are not results.
        assert_eq!(paths(&ix, "users"), ["C:\\Users"]);
    }

    #[test]
    fn name_matches_beat_looser_ones() {
        let mut ix = sample();
        ix.upsert(&rec(20, 11, "report.txt", 0));
        ix.upsert(&rec(21, 11, "old reports archive.txt", 0));
        ix.upsert(&rec(22, 11, "xreport.txt", 0));
        let got = paths(&ix, "report");
        assert!(got[0].ends_with("\\report.txt"), "{got:?}");
        assert!(got[2].ends_with("\\xreport.txt"), "{got:?}");
    }

    #[test]
    fn favourites_survive_the_cut() {
        let mut ix = sample();
        ix.upsert(&rec(20, 11, "plan.txt", 0));
        ix.upsert(&rec(21, 11, "big plan.txt", 0));
        let fav: HashSet<String> = ["big plan.txt".to_string()].into();
        let hits = search(&ix, &Query::new("plan").unwrap(), &fav, 1);
        assert!(hits[0].path.ends_with("big plan.txt"), "{hits:?}");
    }

    #[test]
    fn skips_noise_folders_and_protected_files() {
        let mut ix = sample();
        for r in [
            rec(30, 12, "node_modules", DIR),
            rec(31, 30, "needle.js", 0),
            rec(32, 5, "Windows", DIR),
            rec(33, 32, "needle.dll", 0),
            rec(34, 5, "$Recycle.Bin", DIR),
            rec(35, 34, "needle.old", 0),
            rec(36, 11, "AppData", DIR),
            rec(37, 36, "Local", DIR),
            rec(38, 37, "needle.tmp", 0),
            rec(39, 36, "Roaming", DIR),
            rec(40, 39, "Cache", DIR),
            rec(41, 40, "needle.bin", 0),
            rec(42, 39, "needle.cfg", 0),
            rec(43, 11, "needle.ini", HIDDEN | SYSTEM),
            rec(44, 12, "Windows", DIR),
            rec(45, 44, "needle.keep", 0),
        ] {
            ix.upsert(&r);
        }
        let mut got = paths(&ix, "needle");
        got.sort();
        assert_eq!(
            got,
            [
                "C:\\Users\\me\\AppData\\Roaming\\needle.cfg",
                "C:\\Users\\me\\kit\\Windows\\needle.keep",
            ]
        );
        assert!(paths(&ix, "node_modules").is_empty());
    }

    #[test]
    fn a_named_folder_and_abbreviation_beat_a_chance_substring() {
        let mut ix = sample();
        for r in [
            rec(50, 11, "Kitchen sounds", DIR),
            rec(51, 50, "Kitchen Chopping Board.mp3", 0),
        ] {
            ix.upsert(&r);
        }
        assert_eq!(paths(&ix, "kit rd")[0], r"C:\Users\me\kit\README.md");
    }

    #[test]
    fn fallback_roots_match_by_folder_name_only() {
        let mut ix = Index::default();
        ix.upsert(&rec(1, NO_PARENT, "C:\\Users\\me\\Documents", DIR));
        ix.upsert(&rec(2, 1, "tax.pdf", 0));
        assert_eq!(paths(&ix, "doc tax"), ["C:\\Users\\me\\Documents\\tax.pdf"]);
        assert!(paths(&ix, "users tax").is_empty());
    }

    #[test]
    fn large_indexes_search_in_parallel() {
        let mut ix = sample();
        for i in 0..PARALLEL_FROM as u64 {
            ix.upsert(&rec(1000 + i, 11, &format!("file{i}.dat"), 0));
        }
        assert_eq!(paths(&ix, "file4242.dat")[0], "C:\\Users\\me\\file4242.dat");
    }
}
