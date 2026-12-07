//! Thin wrapper over `nucleo-matcher` so providers share one matcher.

use nucleo_matcher::pattern::{AtomKind, CaseMatching, Normalization, Pattern};
use nucleo_matcher::{Config, Matcher, Utf32Str};
use std::sync::Mutex;

pub struct Fuzzy {
    matcher: Mutex<Matcher>,
}

impl Default for Fuzzy {
    fn default() -> Self {
        Self::new()
    }
}

impl Fuzzy {
    pub fn new() -> Self {
        let mut config = Config::DEFAULT;
        config.prefer_prefix = true;
        Self {
            matcher: Mutex::new(Matcher::new(config)),
        }
    }

    /// Compiles a query once so it can be scored against many haystacks.
    pub fn pattern(&self, query: &str) -> Pattern {
        Pattern::new(
            query,
            CaseMatching::Ignore,
            Normalization::Smart,
            AtomKind::Fuzzy,
        )
    }

    /// Score `haystack` against `pattern`; `None` means no match.
    pub fn score(&self, pattern: &Pattern, haystack: &str) -> Option<i64> {
        let mut buf = Vec::new();
        let mut matcher = self.matcher.lock().unwrap_or_else(|e| e.into_inner());
        let hay = Utf32Str::new(haystack, &mut buf);
        pattern.score(hay, &mut matcher).map(|s| s as i64)
    }

    /// Best score over several haystacks (e.g. a title and its aliases).
    pub fn best_score<'a>(
        &self,
        pattern: &Pattern,
        haystacks: impl IntoIterator<Item = &'a str>,
    ) -> Option<i64> {
        haystacks
            .into_iter()
            .filter_map(|h| self.score(pattern, h))
            .max()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn matches_subsequence_case_insensitively() {
        let f = Fuzzy::new();
        let p = f.pattern("vsc");
        assert!(f.score(&p, "Visual Studio Code").is_some());
        assert!(f.score(&p, "Notepad").is_none());
    }

    #[test]
    fn prefix_beats_scattered_match() {
        let f = Fuzzy::new();
        let p = f.pattern("note");
        let prefix = f.score(&p, "Notepad").unwrap();
        let scattered = f.score(&p, "Network Operations Tool Editor").unwrap_or(0);
        assert!(prefix > scattered, "{prefix} <= {scattered}");
    }
}
