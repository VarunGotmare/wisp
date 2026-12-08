//! Web search fallback: always offers "Search Google for …" last.

use super::{Action, Candidate, Kind, Provider, QueryCtx};

pub struct WebSearchProvider;

impl Provider for WebSearchProvider {
    fn name(&self) -> &'static str {
        "web"
    }

    fn query(&self, query: &str, _ctx: &QueryCtx) -> Vec<Candidate> {
        // Never offer to send a local path to a search engine.
        if super::files::existing_path(query).is_some() {
            return Vec::new();
        }
        vec![Candidate {
            id: "web:google".into(),
            title: format!("Search Google for \u{201c}{query}\u{201d}"),
            subtitle: "Open in your default browser".into(),
            kind: Kind::Web,
            action: Action::OpenUrl {
                url: format!("https://www.google.com/search?q={}", url_encode(query)),
            },
            actions: Vec::new(),
            icon_path: None,
            confirm: None,
            // Below every real match so it sits at the bottom.
            score: i64::MIN / 2,
        }]
    }
}

/// Percent-encodes a query component (RFC 3986 unreserved set kept as is).
pub fn url_encode(s: &str) -> String {
    let mut out = String::with_capacity(s.len() * 3);
    for b in s.bytes() {
        match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => {
                out.push(b as char)
            }
            b' ' => out.push('+'),
            _ => out.push_str(&format!("%{b:02X}")),
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn encodes_queries() {
        assert_eq!(url_encode("rust tauri"), "rust+tauri");
        assert_eq!(url_encode("a&b=c?"), "a%26b%3Dc%3F");
        assert_eq!(url_encode("café"), "caf%C3%A9");
    }
}
