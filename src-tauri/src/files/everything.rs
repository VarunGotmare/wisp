//! voidtools Everything, through its documented `WM_COPYDATA` IPC (the
//! `QUERY2` messages of `everything_ipc.h` from the MIT-licensed Everything
//! SDK). Nothing to link or ship: no `Everything64.dll`, no crate.
//!
//! This file is the pure part (search syntax and reply format); the window
//! messages are in [`ipc`].

#[cfg(windows)]
mod ipc;

use super::backend::{Found, Pass, CANDIDATES};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Mutex, MutexGuard, TryLockError};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

const SORT_DATE_MODIFIED_DESCENDING: u32 = 14;
const REQUEST_NAME: u32 = 0x01;
const REQUEST_PATH: u32 = 0x02;
const REQUEST_SIZE: u32 = 0x10;
const REQUEST_DATE_MODIFIED: u32 = 0x40;
const REQUEST: u32 = REQUEST_NAME | REQUEST_PATH | REQUEST_SIZE | REQUEST_DATE_MODIFIED;
const ITEM_FOLDER: u32 = 0x01;

/// Folders Wisp never shows (see `matcher::is_noise_dir`), excluded here so
/// they do not fill the candidates. Costs next to nothing at the end of a query.
const NOISE: &str = concat!(
    r#"!path:"\node_modules\" !path:"\.git\" !path:"\$recycle.bin\" "#,
    r#"!path:"\system volume information\" !path:"c:\windows\" "#,
    r#"!path:"\appdata\local\" !path:"\appdata\locallow\" "#,
    r#"!<path:"\appdata\roaming\" path:"cache"> "#,
    r#"!path:"\target\" !path:"\dist\" !path:"\__pycache__\" !path:"\.next\" "#,
    r#"!path:"\.venv\" !path:"\.cargo\registry\" !path:"\.rustup\toolchains\""#,
);

/// A keyword that names a kind of file, and the extensions it stands for. Each
/// extension contains the keyword's letters, so the matcher accepts it too.
const KINDS: &[(&str, &str)] = &[
    ("ppt", "ppt;pptx;pptm"),
    ("doc", "doc;docx;docm"),
    ("xls", "xls;xlsx;xlsm"),
    ("jpg", "jpg;jpeg"),
    ("pdf", "pdf"),
    ("png", "png"),
    ("txt", "txt"),
    ("md", "md"),
    ("csv", "csv"),
    ("zip", "zip"),
    ("mp3", "mp3"),
    ("mp4", "mp4"),
];

/// One pass over Wisp's keywords in Everything's search syntax, or `None` if the
/// pass has nothing to add. `home` is the user's profile folder.
///
/// Name tests go first and `path:` last: Everything tests terms left to right,
/// and building paths is what costs. Words are quoted so that `!`, `|`, `<`,
/// `:` and spaces are taken literally.
fn search_text(words: &[String], pass: Pass, home: Option<&str>) -> Option<String> {
    let words: Vec<String> = words
        .iter()
        // No file name has these, and quotes do not stop `*` and `?`.
        .map(|w| w.replace(['"', '*', '?'], ""))
        .filter(|w| !w.is_empty())
        .collect();
    if words.is_empty() {
        return None;
    }
    let in_path = |skip: Option<usize>| -> Vec<String> {
        words
            .iter()
            .enumerate()
            .filter(|&(i, _)| Some(i) != skip)
            .map(|(_, w)| format!("path:\"{w}\""))
            .collect()
    };
    // Every word somewhere in the path, at least one in the name.
    let exact = || match words.as_slice() {
        [one] => format!("\"{one}\""),
        many => {
            let any: Vec<String> = many.iter().map(|w| format!("\"{w}\"")).collect();
            format!("<{}> {}", any.join("|"), in_path(None).join(" "))
        }
    };
    let terms = match pass {
        Pass::Exact => exact(),
        // The same among the user's own files, so that newer matches elsewhere
        // cannot push them past the candidate cap.
        Pass::Mine => format!("{} \"{}\\\"", exact(), home?.trim_end_matches('\\')),
        // "ppt q3": only presentations, with "q3" anywhere in the path.
        Pass::Extension => {
            if words.len() < 2 {
                return None;
            }
            let (at, extensions) = words.iter().enumerate().find_map(|(i, w)| {
                let kind = KINDS.iter().find(|(k, _)| k == w)?;
                Some((i, kind.1))
            })?;
            format!("ext:{extensions} {}", in_path(Some(at)).join(" "))
        }
        // "kit rd": the last word abbreviates a name that starts like it, the
        // others are folders.
        Pass::Loose => {
            let (at, word) = words
                .iter()
                .enumerate()
                .rev()
                .find(|(_, w)| w.chars().count() > 1)?;
            let first = word.chars().next()?;
            let spread: String = word.chars().map(|c| format!("{c}*")).collect();
            let name = format!("<startwith:\"{first}\" \"*{spread}\">");
            [vec![name], in_path(Some(at))].concat().join(" ")
        }
    };
    Some(format!("{terms} {NOISE}"))
}

/// Lets one query at a time through to Everything, newest search first.
///
/// Everything answers on its window thread, one query at a time, and still
/// works through a query after its sender stopped waiting. Sending every pass
/// of every keystroke at once queued them up there, until each search ran out
/// of time and the engine was benched for Wisp's own index, which only holds
/// the user's folders.
#[cfg_attr(not(windows), allow(dead_code))]
struct Turns {
    /// Bumped by every new search; a pass from an older one gives up its turn.
    search: AtomicU64,
    one: Mutex<()>,
}

/// A pass's go at Everything.
#[cfg_attr(not(windows), allow(dead_code))]
enum Turn<'a> {
    Go(#[allow(dead_code)] MutexGuard<'a, ()>),
    /// A newer search started: nobody wants this answer any more.
    Superseded,
    TimedOut,
}

#[cfg_attr(not(windows), allow(dead_code))]
impl Turns {
    const fn new() -> Self {
        Self {
            search: AtomicU64::new(0),
            one: Mutex::new(()),
        }
    }

    /// Call as a search starts; returns its ticket.
    fn begin(&self) -> u64 {
        self.search.fetch_add(1, Ordering::SeqCst) + 1
    }

    /// The ticket of the latest search.
    fn current(&self) -> u64 {
        self.search.load(Ordering::SeqCst)
    }

    /// Waits for the previous query to finish, unless a newer search starts or
    /// the deadline passes first.
    fn wait(&self, ticket: u64, deadline: Instant) -> Turn<'_> {
        loop {
            if self.current() != ticket {
                return Turn::Superseded;
            }
            match self.one.try_lock() {
                Ok(guard) => return Turn::Go(guard),
                Err(TryLockError::Poisoned(e)) => return Turn::Go(e.into_inner()),
                Err(TryLockError::WouldBlock) => {}
            }
            if Instant::now() >= deadline {
                return Turn::TimedOut;
            }
            std::thread::sleep(Duration::from_millis(2));
        }
    }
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
    // More than was asked for is not an answer to our query.
    if count > CANDIDATES {
        return None;
    }
    if count > 0 && (fields & named != named || fields & !REQUEST != 0) {
        return None;
    }
    let mut items = Vec::with_capacity(count);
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
    use super::super::backend::{Engine, Found, Missing, Pass, CANDIDATES, TIMEOUT};
    use super::{ipc, parse, search_text, Reply, Turn, Turns};
    use std::path::PathBuf;
    use std::time::Instant;

    pub struct Everything;

    static TURNS: Turns = Turns::new();

    /// `None` if a newer search started before Everything was free.
    fn run(search: &str, max: usize, ticket: u64, deadline: Instant) -> Result<Option<Reply>, String> {
        let _turn = match TURNS.wait(ticket, deadline) {
            Turn::Go(guard) => guard,
            Turn::Superseded => return Ok(None),
            Turn::TimedOut => return Err("Everything is busy".into()),
        };
        let reply = ipc::query(
            |window, id| super::request(window, id, search, max as u32),
            deadline,
        )?;
        parse(&reply)
            .map(Some)
            .ok_or_else(|| "Everything sent an unreadable reply".into())
    }

    impl Engine for Everything {
        fn name(&self) -> &'static str {
            "Everything"
        }

        fn available(&self) -> bool {
            ipc::find().is_some()
        }

        fn passes(&self, words: &[String]) -> Vec<Pass> {
            let home = home();
            // The user's own files first: ties keep this order.
            [Pass::Mine, Pass::Exact, Pass::Extension, Pass::Loose]
                .into_iter()
                .filter(|&pass| search_text(words, pass, home.as_deref()).is_some())
                .collect()
        }

        fn query(
            &self,
            words: &[String],
            pass: Pass,
            deadline: Instant,
        ) -> Result<Vec<Found>, String> {
            let ticket = TURNS.current();
            match search_text(words, pass, home().as_deref()) {
                // Superseded: the caller drops this search anyway, and an
                // error would count against the engine's health.
                Some(search) => Ok(run(&search, CANDIDATES, ticket, deadline)?
                    .map_or_else(Vec::new, |r| r.items)),
                None => Ok(Vec::new()),
            }
        }

        fn begin_search(&self) {
            TURNS.begin();
        }

        /// Only the client has the IPC window; the service alone cannot be
        /// queried. `-startup` opens it in the tray, without a search window.
        fn start(&self) -> bool {
            let Some(Missing::NotRunning(exe)) = self.missing() else {
                return false;
            };
            log::info!("starting {}", exe.display());
            std::process::Command::new(exe)
                .arg("-startup")
                .stdin(std::process::Stdio::null())
                .stdout(std::process::Stdio::null())
                .stderr(std::process::Stdio::null())
                .spawn()
                .map_err(|e| log::warn!("could not start Everything: {e}"))
                .is_ok()
        }

        fn count(&self) -> Option<usize> {
            // No results wanted, only the total for "match all".
            run("", 0, TURNS.current(), Instant::now() + TIMEOUT)
                .ok()
                .flatten()
                .map(|r| r.total)
        }

        fn missing(&self) -> Option<Missing> {
            if self.available() {
                return None;
            }
            Some(installed().map_or(Missing::NotInstalled, Missing::NotRunning))
        }
    }

    fn home() -> Option<String> {
        std::env::var("USERPROFILE").ok()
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

    fn syntax(w: &[&str], pass: Pass) -> String {
        let text = search_text(&words(w), pass, Some("C:\\Users\\me")).unwrap();
        text.strip_suffix(NOISE).unwrap().trim_end().to_string()
    }

    #[test]
    fn one_word_matches_the_name() {
        assert_eq!(syntax(&["report"], Pass::Exact), r#""report""#);
        assert_eq!(
            syntax(&["report"], Pass::Mine),
            r#""report" "C:\Users\me\""#
        );
        for noise in [r"\node_modules\", r"\target\", r"\dist\", r"c:\windows\"] {
            assert!(NOISE.contains(&format!("!path:\"{noise}\"")), "{noise}");
        }
    }

    #[test]
    fn several_words_test_the_name_before_the_path() {
        assert_eq!(
            syntax(&["kit", "rd"], Pass::Exact),
            r#"<"kit"|"rd"> path:"kit" path:"rd""#
        );
        assert_eq!(
            syntax(&["kit", "rd"], Pass::Loose),
            r#"<startwith:"r" "*r*d*"> path:"kit""#
        );
        assert_eq!(
            syntax(&["rd", "q"], Pass::Loose),
            r#"<startwith:"r" "*r*d*"> path:"q""#
        );
    }

    #[test]
    fn a_kind_of_file_becomes_an_extension_filter() {
        assert_eq!(
            syntax(&["ppt", "q3"], Pass::Extension),
            r#"ext:ppt;pptx;pptm path:"q3""#
        );
        for alone in [&["ppt"][..], &["kit", "rd"]] {
            assert_eq!(search_text(&words(alone), Pass::Extension, None), None);
        }
    }

    #[test]
    fn operators_are_literal_and_wildcards_dropped() {
        assert_eq!(syntax(&["!a|b"], Pass::Exact), r#""!a|b""#);
        assert_eq!(syntax(&["ext:*.rs?"], Pass::Exact), r#""ext:.rs""#);
        assert_eq!(syntax(&["\"x\""], Pass::Exact), r#""x""#);
        assert_eq!(search_text(&words(&["*", "\""]), Pass::Exact, None), None);
        assert_eq!(search_text(&words(&["x"]), Pass::Loose, None), None);
        assert_eq!(search_text(&words(&["x"]), Pass::Mine, None), None);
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
    /// `cargo test --release queries_running_everything -- --ignored --nocapture`
    #[test]
    #[ignore]
    #[cfg(windows)]
    fn queries_running_everything() {
        use super::super::backend::{self, Engine as _};
        let engine = Everything;
        assert!(engine.available(), "start Everything first");
        println!("{:?} entries indexed", engine.count());
        for q in ["readme", "kit rd", "ppt q3", "notepad"] {
            let started = std::time::Instant::now();
            let found = backend::search(&engine, q, &[], 5).expect(q);
            let took = started.elapsed();
            println!("{q:?}: {took:?}, complete: {}", found.complete);
            for hit in &found.hits {
                println!("    {:>4}  {}", hit.score, hit.path);
            }
            if q == "notepad" {
                assert!(found.hits.iter().any(|h| h.modified.is_some()));
            }
        }
    }

    #[test]
    fn one_query_at_a_time() {
        let turns = Turns::new();
        let ticket = turns.begin();
        let soon = || Instant::now() + Duration::from_millis(30);
        let first = turns.wait(ticket, soon());
        assert!(matches!(first, Turn::Go(_)));
        // The next pass waits for the first, and gives up at its deadline.
        assert!(matches!(turns.wait(ticket, soon()), Turn::TimedOut));
        drop(first);
        assert!(matches!(turns.wait(ticket, soon()), Turn::Go(_)));
    }

    #[test]
    fn a_newer_search_drops_waiting_passes() {
        let turns = Turns::new();
        let old = turns.begin();
        let busy = turns.wait(old, Instant::now());
        std::thread::scope(|s| {
            let waiting = s.spawn(|| {
                matches!(
                    turns.wait(old, Instant::now() + Duration::from_secs(5)),
                    Turn::Superseded
                )
            });
            std::thread::sleep(Duration::from_millis(20));
            let new = turns.begin();
            assert!(waiting.join().unwrap(), "the old pass kept waiting");
            drop(busy);
            assert!(matches!(turns.wait(new, Instant::now()), Turn::Go(_)));
        });
        // A search that is no longer the latest never sends.
        assert!(matches!(turns.wait(old, Instant::now()), Turn::Superseded));
    }

    /// Typing sends a search per keystroke; the last one must still be answered.
    /// Needs Everything running:
    /// `cargo test --release keeps_up_with_typing -- --ignored --nocapture`
    #[test]
    #[ignore]
    #[cfg(windows)]
    fn keeps_up_with_typing() {
        use super::super::backend;
        let word = "readme";
        let typed: Vec<_> = (1..=word.len())
            .map(|n| {
                std::thread::sleep(Duration::from_millis(60));
                let q = word[..n].to_string();
                std::thread::spawn(move || backend::search(&Everything, &q, &[], 60))
            })
            .collect();
        let last = typed.into_iter().map(|t| t.join().unwrap()).last().unwrap();
        let last = last.expect("the last keystroke's search failed");
        println!("complete: {}, {} hits", last.complete, last.hits.len());
        assert!(last.complete && !last.hits.is_empty());
    }

    /// Needs Everything installed but its client closed (`Everything.exe -exit`):
    /// `cargo test starts_closed_everything -- --ignored --nocapture`
    #[test]
    #[ignore]
    #[cfg(windows)]
    fn starts_closed_everything() {
        use super::super::backend::Engine as _;
        let engine = Everything;
        assert!(!engine.available(), "close the Everything client first");
        assert!(engine.start(), "Everything is not installed");
        let started = std::time::Instant::now();
        while engine.count().is_none() {
            assert!(started.elapsed().as_secs() < 60, "never became ready");
            std::thread::sleep(std::time::Duration::from_millis(100));
        }
        println!("ready after {:?}", started.elapsed());
    }
}
