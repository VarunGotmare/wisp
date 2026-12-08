//! voidtools Everything, through its documented `WM_COPYDATA` IPC (the
//! `QUERY2` messages of `everything_ipc.h` from the MIT-licensed Everything
//! SDK). Nothing to link or ship: no `Everything64.dll`, no crate.
//!
//! This file is the pure part (search syntax and reply format); the window
//! messages are in [`ipc`].

#[cfg(windows)]
mod ipc;

use super::backend::{Found, CANDIDATES};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

const SORT_DATE_MODIFIED_DESCENDING: u32 = 14;
const REQUEST_NAME: u32 = 0x01;
const REQUEST_PATH: u32 = 0x02;
const REQUEST_SIZE: u32 = 0x10;
const REQUEST_DATE_MODIFIED: u32 = 0x40;
const REQUEST: u32 = REQUEST_NAME | REQUEST_PATH | REQUEST_SIZE | REQUEST_DATE_MODIFIED;
const ITEM_FOLDER: u32 = 0x01;

/// Folders Kit never shows, excluded here so they do not fill the candidates.
const NOISE: &str = r#"!path:"\node_modules\" !path:"\.git\" !path:"\$recycle.bin\" !path:"\appdata\local\" !path:"c:\windows\""#;

/// Kit's keywords in Everything's search syntax: every word somewhere in the
/// path, at least one in the name. Words are quoted so that `!`, `|`, `<`, `:`
/// and spaces are taken literally.
fn search_text(words: &[String], loose: bool) -> Option<String> {
    let terms: Vec<String> = words
        .iter()
        // No file name has these, and quotes do not stop `*` and `?`.
        .map(|w| w.replace(['"', '*', '?'], ""))
        .filter(|w| !w.is_empty())
        .map(|w| {
            if loose && w.chars().count() > 1 {
                let spread: String = w.chars().map(|c| format!("{c}*")).collect();
                format!("\"*{spread}\"")
            } else {
                format!("\"{w}\"")
            }
        })
        .collect();
    let words = match terms.as_slice() {
        [] => return None,
        [one] => one.clone(),
        many => {
            let anywhere: Vec<String> = many.iter().map(|t| format!("path:{t}")).collect();
            format!("{} <{}>", anywhere.join(" "), many.join("|"))
        }
    };
    Some(format!("{words} {NOISE}"))
}

/// An `EVERYTHING_IPC_QUERY2W`: seven `u32`s then the search, UTF-16.
fn request(reply_window: u32, reply_id: u32, search: &str, max: u32) -> Vec<u8> {
    let header = [
        reply_window,
        reply_id,
        0, // search flags: no case, whole word, path or regex
        0, // offset
        max,
        REQUEST,
        SORT_DATE_MODIFIED_DESCENDING,
    ];
    let mut out: Vec<u8> = header.iter().flat_map(|v| v.to_le_bytes()).collect();
    out.extend(
        search
            .encode_utf16()
            .chain([0])
            .flat_map(|c| c.to_le_bytes()),
    );
    out
}

#[derive(Debug, PartialEq, Eq)]
struct Reply {
    /// Matches in the whole index, not just those returned.
    total: usize,
    items: Vec<Found>,
}

/// Bounds-checked reader over the (packed, unaligned) reply.
struct Bytes<'a>(&'a [u8], usize);

impl Bytes<'_> {
    fn take<const N: usize>(&mut self) -> Option<[u8; N]> {
        let end = self.1.checked_add(N)?;
        let out = self.0.get(self.1..end)?.try_into().ok()?;
        self.1 = end;
        Some(out)
    }

    fn u32(&mut self) -> Option<u32> {
        self.take().map(u32::from_le_bytes)
    }

    fn u64(&mut self) -> Option<u64> {
        self.take().map(u64::from_le_bytes)
    }

    /// A length in characters, the text, then a terminating zero.
    fn text(&mut self) -> Option<String> {
        let len = self.u32()? as usize;
        let end = self.1.checked_add(len.checked_mul(2)?)?;
        let units: Vec<u16> = self
            .0
            .get(self.1..end)?
            .chunks_exact(2)
            .map(|c| u16::from_le_bytes([c[0], c[1]]))
            .collect();
        self.1 = end.checked_add(2)?;
        Some(String::from_utf16_lossy(&units))
    }
}

/// 100 ns ticks since 1601, as a `FILETIME`. Zero and all-ones mean unknown.
fn file_time(ticks: u64) -> Option<SystemTime> {
    const TICKS_PER_SECOND: u64 = 10_000_000;
    const UNIX_EPOCH_TICKS: u64 = 11_644_473_600 * TICKS_PER_SECOND;
    if ticks == u64::MAX {
        return None;
    }
    let since = ticks.checked_sub(UNIX_EPOCH_TICKS)?;
    UNIX_EPOCH.checked_add(Duration::new(
        since / TICKS_PER_SECOND,
        (since % TICKS_PER_SECOND) as u32 * 100,
    ))
}

/// An `EVERYTHING_IPC_LIST2`. `None` if it is cut short or not what was asked.
fn parse(reply: &[u8]) -> Option<Reply> {
    let mut head = Bytes(reply, 0);
    let total = head.u32()? as usize;
    let count = head.u32()? as usize;
    let _offset = head.u32()?;
    let fields = head.u32()?;
    let _sort = head.u32()?;
    // Without name and path there is nothing to show; an unknown field would
    // shift the ones after it.
    let named = REQUEST_NAME | REQUEST_PATH;
    if count > 0 && (fields & named != named || fields & !REQUEST != 0) {
        return None;
    }
    let mut items = Vec::with_capacity(count.min(CANDIDATES));
    for _ in 0..count {
        let flags = head.u32()?;
        let mut data = Bytes(reply, head.u32()? as usize);
        let name = data.text()?;
        let folder = data.text()?;
        let size = match fields & REQUEST_SIZE {
            0 => None,
            _ => Some(data.u64()?),
        };
        let modified = match fields & REQUEST_DATE_MODIFIED {
            0 => None,
            _ => file_time(data.u64()?),
        };
        let is_dir = flags & ITEM_FOLDER != 0;
        // A drive itself has no folder above it.
        let path = if folder.is_empty() {
            format!("{name}\\")
        } else {
            format!("{}\\{name}", folder.trim_end_matches('\\'))
        };
        items.push(Found {
            path,
            is_dir,
            // Folder sizes are not indexed by default (reported as all ones).
            size: size.filter(|&s| s != u64::MAX),
            modified,
        });
    }
    Some(Reply { total, items })
}

#[cfg(windows)]
pub use engine::Everything;

#[cfg(windows)]
mod engine {
    use super::super::backend::{Engine, Found, Missing, CANDIDATES, TIMEOUT};
    use super::{ipc, parse, search_text, Reply};
    use std::path::PathBuf;
    use std::time::Instant;

    pub struct Everything;

    fn run(search: &str, max: usize, deadline: Instant) -> Result<Reply, String> {
        let reply = ipc::query(
            |window, id| super::request(window, id, search, max as u32),
            deadline,
        )?;
        parse(&reply).ok_or_else(|| "Everything sent an unreadable reply".into())
    }

    impl Engine for Everything {
        fn name(&self) -> &'static str {
            "Everything"
        }

        fn available(&self) -> bool {
            ipc::find().is_some()
        }

        fn query(
            &self,
            words: &[String],
            loose: bool,
            deadline: Instant,
        ) -> Result<Vec<Found>, String> {
            match search_text(words, loose) {
                Some(search) => Ok(run(&search, CANDIDATES, deadline)?.items),
                None => Ok(Vec::new()),
            }
        }

        fn count(&self) -> Option<usize> {
            // No results wanted, only the total for "match all".
            run("", 0, Instant::now() + TIMEOUT).ok().map(|r| r.total)
        }

        fn missing(&self) -> Option<Missing> {
            if self.available() {
                return None;
            }
            Some(installed().map_or(Missing::NotInstalled, Missing::NotRunning))
        }
    }

    /// The usual install folders. A portable copy is only found while running.
    fn installed() -> Option<PathBuf> {
        let places = [
            ("ProgramFiles", "Everything\\Everything.exe"),
            ("ProgramFiles", "Everything 1.5a\\Everything64.exe"),
            ("ProgramFiles(x86)", "Everything\\Everything.exe"),
            ("LOCALAPPDATA", "Everything\\Everything.exe"),
            ("LOCALAPPDATA", "Programs\\Everything\\Everything.exe"),
        ];
        places
            .iter()
            .filter_map(|(var, rest)| Some(PathBuf::from(std::env::var_os(var)?).join(rest)))
            .find(|p| p.is_file())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn words(w: &[&str]) -> Vec<String> {
        w.iter().map(|s| s.to_string()).collect()
    }

    fn syntax(w: &[&str], loose: bool) -> String {
        let text = search_text(&words(w), loose).unwrap();
        text.strip_suffix(NOISE).unwrap().trim_end().to_string()
    }

    #[test]
    fn one_word_matches_the_name() {
        assert_eq!(syntax(&["report"], false), r#""report""#);
        assert!(search_text(&words(&["report"]), false)
            .unwrap()
            .contains(r#"!path:"\node_modules\""#));
    }

    #[test]
    fn several_words_all_match_the_path_and_one_the_name() {
        assert_eq!(
            syntax(&["kit", "rd"], false),
            r#"path:"kit" path:"rd" <"kit"|"rd">"#
        );
    }

    #[test]
    fn loose_words_only_keep_the_order() {
        assert_eq!(
            syntax(&["rd", "q"], true),
            r#"path:"*r*d*" path:"q" <"*r*d*"|"q">"#
        );
    }

    #[test]
    fn operators_are_literal_and_wildcards_dropped() {
        assert_eq!(syntax(&["!a|b"], false), r#""!a|b""#);
        assert_eq!(syntax(&["ext:*.rs?"], false), r#""ext:.rs""#);
        assert_eq!(syntax(&["\"x\""], false), r#""x""#);
        assert_eq!(search_text(&words(&["*", "\""]), false), None);
    }

    #[test]
    fn request_layout() {
        let bytes = request(7, 9, "a", 500);
        let u32_at = |i: usize| u32::from_le_bytes(bytes[i * 4..i * 4 + 4].try_into().unwrap());
        assert_eq!(
            [0, 1, 2, 3, 4, 5, 6].map(u32_at),
            [7, 9, 0, 0, 500, 0x53, 14]
        );
        assert_eq!(&bytes[28..], [b'a', 0, 0, 0]);
    }

    /// Builds an `EVERYTHING_IPC_LIST2` as Everything would.
    fn list(items: &[(u32, &str, &str, u64, u64)]) -> Vec<u8> {
        let mut head: Vec<u8> = [100, items.len() as u32, 0, REQUEST, 14]
            .iter()
            .flat_map(|v: &u32| v.to_le_bytes())
            .collect();
        let mut data = Vec::new();
        let data_start = head.len() + items.len() * 8;
        for &(flags, name, folder, size, ticks) in items {
            head.extend(flags.to_le_bytes());
            head.extend(((data_start + data.len()) as u32).to_le_bytes());
            for text in [name, folder] {
                let units: Vec<u16> = text.encode_utf16().collect();
                data.extend((units.len() as u32).to_le_bytes());
                data.extend(units.iter().chain([&0]).flat_map(|u| u.to_le_bytes()));
            }
            data.extend(size.to_le_bytes());
            data.extend(ticks.to_le_bytes());
        }
        head.extend(data);
        head
    }

    #[test]
    fn parses_results() {
        // 2020-01-01T00:00:00Z
        let ticks = 132_223_104_000_000_000;
        let reply = parse(&list(&[
            (0, "né 😀.txt", "C:\\Users\\me", 42, ticks),
            (ITEM_FOLDER, "kit", "D:", u64::MAX, u64::MAX),
        ]))
        .unwrap();
        assert_eq!(reply.total, 100);
        assert_eq!(
            reply.items,
            [
                Found {
                    path: "C:\\Users\\me\\né 😀.txt".into(),
                    is_dir: false,
                    size: Some(42),
                    modified: Some(UNIX_EPOCH + Duration::from_secs(1_577_836_800)),
                },
                Found {
                    path: "D:\\kit".into(),
                    is_dir: true,
                    size: None,
                    modified: None,
                },
            ]
        );
    }

    #[test]
    fn rejects_damaged_replies() {
        let good = list(&[(0, "a.txt", "C:", 1, 0)]);
        assert!(parse(&good).is_some());
        for cut in [0, 10, 24, good.len() - 1] {
            assert_eq!(parse(&good[..cut]), None, "cut at {cut}");
        }
        // A count far beyond the data, and an offset pointing outside it.
        let mut lies = good.clone();
        lies[4..8].copy_from_slice(&u32::MAX.to_le_bytes());
        assert_eq!(parse(&lies), None);
        let mut stray = good;
        stray[24..28].copy_from_slice(&u32::MAX.to_le_bytes());
        assert_eq!(parse(&stray), None);
    }

    /// Needs Everything running:
    /// `cargo test queries_running_everything -- --ignored --nocapture`
    #[test]
    #[ignore]
    #[cfg(windows)]
    fn queries_running_everything() {
        use super::super::backend::{self, Engine as _};
        let engine = Everything;
        assert!(engine.available(), "start Everything first");
        println!("{:?} entries indexed", engine.count());
        for q in ["readme", "kit rd", "ppt q3"] {
            let started = std::time::Instant::now();
            let hits = backend::search(&engine, q, &[], 5).expect(q);
            println!("{q:?}: {:?} in {:?}", hits, started.elapsed());
        }
        let hits = backend::search(&engine, "notepad", &[], 5).unwrap();
        assert!(!hits.is_empty());
        assert!(hits.iter().any(|h| h.modified.is_some()));
    }
}
