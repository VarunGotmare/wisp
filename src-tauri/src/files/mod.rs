//! File search. [`backend`] uses the system's index when there is one
//! (Everything on Windows, Spotlight on macOS); otherwise Wisp's own:
//!
//! - Whole drives: an elevated helper ([`helper`]) streams each NTFS volume's
//!   Master File Table, then its USN journal, over a pipe. The index, the
//!   matching and the snapshot all live here, unelevated.
//! - Otherwise: a walk of the user's folders plus a file watcher ([`walk`]).
//!   This one always runs, as the fallback for everything above.

pub mod backend;
pub mod exclude;
#[cfg(any(windows, test))]
pub mod everything;
#[cfg(windows)]
pub mod helper;
pub mod index;
pub mod matcher;
#[cfg(any(windows, test))]
pub mod privacy;
pub mod protocol;
#[cfg(any(target_os = "macos", test))]
pub mod spotlight;
pub mod trust;
pub mod usn;
#[cfg(windows)]
pub mod volume;
pub mod walk;

use backend::{Engine, FilesBackend, Missing};
use index::Index;
use matcher::{Hit, Query};
use notify::{RecursiveMode, Watcher};
use protocol::{Message, Position};
use serde::Serialize;
use std::collections::{BTreeMap, HashSet};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, RwLock};
use std::time::{Duration, Instant};

/// Failures in a row before the system engine is left alone for a while, so a
/// hung one cannot slow every keystroke.
const MAX_FAILURES: u32 = 2;
const BACK_OFF: Duration = Duration::from_secs(10);
/// How long a just-started engine is given to open before Wisp does without.
const START_WAIT: Duration = Duration::from_secs(10);

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Status {
    /// Whole drives are being searched, not just the user's folders.
    pub drives: bool,
    pub indexing: bool,
    pub files: usize,
    pub problem: Option<String>,
    /// "Everything", "Spotlight" or "Wisp".
    pub backend: &'static str,
    /// Why the wanted system engine is not used: "notInstalled" or
    /// "notRunning".
    pub missing: Option<&'static str>,
}

#[derive(Default)]
struct Health {
    failures: u32,
    skip_until: Option<Instant>,
}

struct VolumeIndex {
    position: Position,
    index: Index,
}

#[derive(Default)]
struct Shared {
    volumes: RwLock<BTreeMap<u8, VolumeIndex>>,
    folders: RwLock<walk::Folders>,
    roots: Vec<PathBuf>,
    snapshot: PathBuf,
    /// Bumped to tell the current drive indexing thread to stop.
    generation: AtomicU64,
    walking: AtomicBool,
    listing: AtomicBool,
    wanted: AtomicBool,
    problem: Mutex<Option<String>>,
    engine: Option<Box<dyn Engine>>,
    backend: RwLock<FilesBackend>,
    health: Mutex<Health>,
    /// The engine has been started once; never again in this run.
    started_engine: AtomicBool,
    /// Folders the user keeps out of results (see [`exclude`]).
    excluded: RwLock<Vec<String>>,
}

/// Cheap to clone: clones share the same index.
#[derive(Clone, Default)]
pub struct FileSearch(Arc<Shared>);

fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}
fn read<T>(l: &RwLock<T>) -> std::sync::RwLockReadGuard<'_, T> {
    l.read().unwrap_or_else(|e| e.into_inner())
}
fn write<T>(l: &RwLock<T>) -> std::sync::RwLockWriteGuard<'_, T> {
    l.write().unwrap_or_else(|e| e.into_inner())
}

impl FileSearch {
    /// `roots` are the folders searched without admin rights; `snapshot` is
    /// where the drive index is saved between runs.
    pub fn start(
        roots: Vec<PathBuf>,
        snapshot: PathBuf,
        full_drive_index: bool,
        backend: FilesBackend,
    ) -> Self {
        let this = Self(Arc::new(Shared {
            roots,
            snapshot,
            engine: backend::system_engine(),
            backend: RwLock::new(backend),
            ..Default::default()
        }));
        this.watch_folders();
        this.apply(backend, full_drive_index);
        this
    }

    /// Starts or stops Wisp's indexer to suit `backend`. A closed system engine
    /// is started first, and waited for, so it can make the indexer needless.
    fn apply(&self, backend: FilesBackend, full_drive_index: bool) {
        let start = backend != FilesBackend::Wisp
            && !self.engine_available()
            && !self.0.started_engine.load(Ordering::SeqCst)
            && self.0.engine.as_ref().is_some_and(|e| e.start());
        if !start {
            self.run_indexer_if_needed(backend, full_drive_index);
            return;
        }
        self.0.started_engine.store(true, Ordering::SeqCst);
        let this = self.clone();
        let generation = self.0.generation.load(Ordering::SeqCst);
        std::thread::spawn(move || {
            let since = Instant::now();
            while !this.engine_available() && since.elapsed() < START_WAIT {
                std::thread::sleep(Duration::from_millis(100));
            }
            // Unless the user changed their mind meanwhile.
            if this.is_current(generation) && *read(&this.0.backend) == backend {
                this.run_indexer_if_needed(backend, full_drive_index);
            }
        });
    }

    fn run_indexer_if_needed(&self, backend: FilesBackend, full_drive_index: bool) {
        // No UAC prompt when the system engine already covers the drives.
        let run = backend.runs_indexer(full_drive_index, self.engine_available());
        let running = self.0.wanted.load(Ordering::SeqCst);
        if run && !running {
            self.enable_drives();
        } else if !run && running {
            self.stop_drives(false);
        }
    }

    fn engine_available(&self) -> bool {
        self.0.engine.as_ref().is_some_and(|e| e.available())
    }

    /// The system engine, when it is the one to ask.
    fn engine(&self) -> Option<&dyn Engine> {
        let engine = self.0.engine.as_deref()?;
        let backend = *read(&self.0.backend);
        let resting = lock(&self.0.health)
            .skip_until
            .is_some_and(|t| Instant::now() < t);
        (!resting && backend.uses_engine(engine.available())).then_some(engine)
    }

    /// Applies a changed setting. Only call this for a choice the user just
    /// made: it may show the UAC prompt.
    pub fn set_backend(&self, backend: FilesBackend, full_drive_index: bool) {
        *write(&self.0.backend) = backend;
        *lock(&self.0.health) = Health::default();
        self.apply(backend, full_drive_index);
    }

    /// Turns whole-drive search on or off, as far as the backend needs Wisp's
    /// own index for it.
    pub fn set_full_drive_index(&self, enabled: bool) {
        if !enabled {
            self.stop_drives(true);
        } else if read(&self.0.backend).runs_indexer(true, self.engine_available()) {
            self.enable_drives();
        }
    }

    /// What to suggest when the system engine is wanted but not there.
    pub fn missing_engine(&self) -> Option<Missing> {
        if *read(&self.0.backend) == FilesBackend::Wisp {
            return None;
        }
        self.0.engine.as_ref()?.missing()
    }

    /// Replaces the folders kept out of results.
    pub fn set_excluded(&self, folders: Vec<String>) {
        *write(&self.0.excluded) = folders;
    }

    /// `opened` are the paths of files the user opens, most used first.
    pub fn search(&self, text: &str, opened: &[&str], limit: usize) -> Vec<Hit> {
        let excluded = read(&self.0.excluded).clone();
        if excluded.is_empty() {
            return self.find(text, opened, limit);
        }
        // Ask for more, so filtering does not leave the list short.
        let mut hits = self.find(text, opened, limit.saturating_mul(3));
        hits.retain(|h| !exclude::is_excluded(&excluded, &h.path));
        hits.truncate(limit);
        hits
    }

    fn find(&self, text: &str, opened: &[&str], limit: usize) -> Vec<Hit> {
        // What the engine found, when Wisp's index should add to it: it ran
        // out of time, or found nothing.
        let mut hits = Vec::new();
        if let Some(engine) = self.engine() {
            match backend::search(engine, text, opened, limit) {
                Ok(found) => {
                    *lock(&self.0.health) = Health::default();
                    if found.complete && !found.hits.is_empty() {
                        return found.hits;
                    }
                    hits = found.hits;
                }
                Err(e) => {
                    log::warn!("{}: {e}", engine.name());
                    let mut health = lock(&self.0.health);
                    health.failures += 1;
                    if health.failures >= MAX_FAILURES {
                        health.skip_until = Some(Instant::now() + BACK_OFF);
                    }
                }
            }
        }
        let Some(query) = Query::new(text) else {
            return Vec::new();
        };
        let favourites: HashSet<String> = opened
            .iter()
            .filter_map(|path| path.rsplit(std::path::is_separator).next())
            .map(str::to_lowercase)
            .collect();
        let favourites = &favourites;
        hits.extend(
            read(&self.0.volumes)
                .values()
                .flat_map(|v| matcher::search(&v.index, &query, favourites, limit))
                .filter(|h| trust::is_local_path(&h.path)),
        );
        hits.extend(matcher::search(
            &read(&self.0.folders).index,
            &query,
            favourites,
            limit,
        ));
        hits.sort_by(|a, b| b.score.cmp(&a.score).then_with(|| a.path.cmp(&b.path)));
        let mut seen = HashSet::new();
        hits.retain(|h| seen.insert(h.path.to_lowercase()));
        hits.truncate(limit);
        hits
    }

    /// Whether to offer turning whole-drive search on (or retrying it).
    pub fn offers_drives(&self) -> bool {
        self.engine().is_none()
            && *read(&self.0.backend) != FilesBackend::Everything
            && (!self.0.wanted.load(Ordering::SeqCst) || lock(&self.0.problem).is_some())
    }

    pub fn status(&self) -> Status {
        if let Some(engine) = self.engine() {
            return Status {
                drives: true,
                indexing: false,
                files: engine
                    .count()
                    .unwrap_or_else(|| read(&self.0.folders).index.len()),
                problem: None,
                backend: engine.name(),
                missing: None,
            };
        }
        let volumes = read(&self.0.volumes);
        let files = volumes.values().map(|v| v.index.len()).sum::<usize>()
            + read(&self.0.folders).index.len();
        Status {
            drives: !volumes.is_empty(),
            indexing: self.0.walking.load(Ordering::SeqCst)
                || self.0.listing.load(Ordering::SeqCst),
            files,
            problem: lock(&self.0.problem).clone(),
            backend: "Wisp",
            missing: self.missing_engine().map(|m| match m {
                Missing::NotInstalled => "notInstalled",
                Missing::NotRunning(_) => "notRunning",
            }),
        }
    }

    /// Walks the folders whose drive is not covered by a volume index.
    fn walk_folders(&self) {
        self.0.walking.store(true, Ordering::SeqCst);
        let covered: Vec<u8> = read(&self.0.volumes).keys().copied().collect();
        let roots: Vec<PathBuf> = self
            .0
            .roots
            .iter()
            .filter(|r| drive_of(r).is_none_or(|d| !covered.contains(&d)))
            .cloned()
            .collect();
        let started = std::time::Instant::now();
        let found = walk::Folders::scan(&roots);
        log::info!(
            "walked {} entries in {:?}",
            found.index.len(),
            started.elapsed()
        );
        *write(&self.0.folders) = found;
        self.0.walking.store(false, Ordering::SeqCst);
    }

    /// First walk, then apply watcher events for as long as Wisp runs.
    fn watch_folders(&self) {
        let this = self.clone();
        std::thread::spawn(move || {
            let (send, receive) = std::sync::mpsc::channel();
            let mut watcher = notify::recommended_watcher(send)
                .map_err(|e| log::warn!("file watcher: {e}"))
                .ok();
            if let Some(w) = &mut watcher {
                for root in this.0.roots.iter().filter(|r| r.is_dir()) {
                    if let Err(e) = w.watch(root, RecursiveMode::Recursive) {
                        log::warn!("watching {}: {e}", root.display());
                    }
                }
            }
            // Watching first means nothing slips between walk and watch.
            this.walk_folders();
            for event in receive {
                match event {
                    Ok(event) if event.need_rescan() => this.walk_folders(),
                    Ok(event) if !event.kind.is_access() => {
                        let mut folders = write(&this.0.folders);
                        for path in &event.paths {
                            folders.refresh(path);
                        }
                    }
                    Ok(_) => {}
                    Err(e) => log::warn!("file watcher: {e}"),
                }
            }
        });
    }

    /// Starts indexing whole drives through the elevated helper. Shows a UAC
    /// prompt if the helper is not already running.
    pub fn enable_drives(&self) {
        self.0.wanted.store(true, Ordering::SeqCst);
        let generation = self.0.generation.fetch_add(1, Ordering::SeqCst) + 1;
        *lock(&self.0.problem) = None;
        let this = self.clone();
        std::thread::spawn(move || {
            this.0.listing.store(true, Ordering::SeqCst);
            if let Err(e) = this.follow_drives(generation) {
                if this.is_current(generation) {
                    log::warn!("drive index: {e}");
                    *lock(&this.0.problem) = Some(e);
                    write(&this.0.volumes).clear();
                    this.walk_folders();
                }
            }
            this.0.listing.store(false, Ordering::SeqCst);
        });
    }

    /// Back to the user's folders only; the helper is told to exit. `forget`
    /// also deletes the saved drive index.
    fn stop_drives(&self, forget: bool) {
        self.0.wanted.store(false, Ordering::SeqCst);
        self.0.generation.fetch_add(1, Ordering::SeqCst);
        *lock(&self.0.problem) = None;
        let this = self.clone();
        std::thread::spawn(move || {
            write(&this.0.volumes).clear();
            if forget {
                let _ = std::fs::remove_file(&this.0.snapshot);
            }
            this.walk_folders();
        });
    }

    fn is_current(&self, generation: u64) -> bool {
        self.0.generation.load(Ordering::SeqCst) == generation
    }

    fn load_snapshot(&self) {
        let Ok(file) = std::fs::File::open(&self.0.snapshot) else {
            return;
        };
        match protocol::read_snapshot(&mut std::io::BufReader::new(file)) {
            Ok(saved) => {
                let mut volumes = write(&self.0.volumes);
                for (position, index) in saved {
                    volumes.insert(position.letter, VolumeIndex { position, index });
                }
            }
            Err(e) => log::warn!("ignoring saved file index: {e}"),
        }
    }

    fn save_snapshot(&self) {
        let volumes = read(&self.0.volumes);
        // Write-then-rename so a crash never leaves a half-written file.
        let tmp = self.0.snapshot.with_extension("tmp");
        let result = (|| {
            if let Some(dir) = self.0.snapshot.parent() {
                std::fs::create_dir_all(dir)?;
            }
            let mut out = std::io::BufWriter::new(std::fs::File::create(&tmp)?);
            protocol::write_snapshot(&mut out, volumes.values().map(|v| (v.position, &v.index)))?;
            drop(out);
            std::fs::rename(&tmp, &self.0.snapshot)
        })();
        if let Err(e) = result {
            log::warn!("could not save the file index: {e}");
        }
    }

    #[cfg(not(windows))]
    fn follow_drives(&self, _generation: u64) -> Result<(), String> {
        Err("drive indexing needs Windows".into())
    }

    /// Connects to the helper (starting it once if needed) and applies what
    /// it sends until told to stop.
    #[cfg(windows)]
    fn follow_drives(&self, generation: u64) -> Result<(), String> {
        use std::io::Write as _;

        self.load_snapshot();
        let sid = helper::current_user_sid().map_err(|e| e.to_string())?;
        let name = helper::pipe_name(&sid);
        let mut launched = false;
        let mut failures = 0;
        loop {
            let mut pipe = match open_pipe(&name) {
                Ok(pipe) => pipe,
                // Busy means a helper is there, still letting go of the last
                // connection (a quick restart): wait, don't prompt again.
                Err(e) if launched || e.raw_os_error() == Some(PIPE_BUSY) => {
                    wait_for_pipe(&name).map_err(|e| format!("Indexer stopped: {e}"))?
                }
                Err(_) => {
                    // One prompt per run; never ask again behind the
                    // user's back.
                    helper::launch_elevated().map_err(|e| match e.kind() {
                        std::io::ErrorKind::PermissionDenied => e.to_string(),
                        _ => "Admin permission was not given".to_string(),
                    })?;
                    wait_for_pipe(&name).map_err(|e| format!("Indexer did not start: {e}"))?
                }
            };
            // Before anything is sent or believed.
            trust::verify_server(&pipe).map_err(|e| format!("Indexer refused: {e}"))?;
            launched = true;
            if !self.is_current(generation) {
                return Ok(());
            }
            let known = read(&self.0.volumes).values().map(|v| v.position).collect();
            protocol::write_hello(&mut pipe, &protocol::Hello::Serve(known))
                .and_then(|()| pipe.flush())
                .map_err(|e| format!("Indexer stopped: {e}"))?;

            let connected = std::time::Instant::now();
            let received = self.receive(generation, &mut std::io::BufReader::new(&pipe));
            if !self.is_current(generation) {
                drop(pipe);
                // Only a "disable" should end the helper; a newer run of
                // this loop (off and on again) reuses it.
                if !self.0.wanted.load(Ordering::SeqCst) {
                    let trusted = wait_for_pipe(&name)
                        .and_then(|pipe| trust::verify_server(&pipe).map(|()| pipe));
                    if let Ok(mut pipe) = trusted {
                        let _ = protocol::write_hello(&mut pipe, &protocol::Hello::Quit);
                    }
                }
                return Ok(());
            }
            // A broken stream (e.g. the journal wrapped): reconnect, bounded.
            if connected.elapsed().as_secs() > 60 {
                failures = 0;
            }
            failures += 1;
            if failures > 3 {
                return Err(format!(
                    "Indexer keeps failing: {}",
                    received.err().map(|e| e.to_string()).unwrap_or_default()
                ));
            }
            drop(pipe);
            std::thread::sleep(std::time::Duration::from_secs(1));
        }
    }

    /// Applies messages until the stream fails or this run is superseded.
    fn receive(&self, generation: u64, from: &mut impl std::io::Read) -> std::io::Result<()> {
        // Full listings build here while the old index keeps answering.
        let mut staging: BTreeMap<u8, VolumeIndex> = BTreeMap::new();
        let mut seen = HashSet::new();
        let mut dirty = false;
        let mut saved = std::time::Instant::now();
        while self.is_current(generation) {
            match protocol::read_message(from)? {
                Message::Begin { position, resume } => {
                    self.0.listing.store(true, Ordering::SeqCst);
                    seen.insert(position.letter);
                    if !resume {
                        let index = Index::default();
                        staging.insert(position.letter, VolumeIndex { position, index });
                    }
                }
                Message::Entries { letter, records } => {
                    if let Some(v) = staging.get_mut(&letter) {
                        for r in records.iter().filter(|r| trust::valid_record(r, letter)) {
                            v.index.upsert(r);
                        }
                        if v.index.len() > trust::MAX_ENTRIES {
                            return Err(std::io::Error::other("too many entries"));
                        }
                    }
                }
                Message::Changes { position, changes } => {
                    let apply = |v: &mut VolumeIndex| {
                        for c in &changes {
                            let ok = match c {
                                usn::Change::Upsert(r) => {
                                    trust::valid_record(r, position.letter)
                                        && v.index.len() < trust::MAX_ENTRIES
                                }
                                usn::Change::Delete(_) => true,
                            };
                            if ok {
                                usn::apply(&mut v.index, c);
                            }
                        }
                        v.position = position;
                    };
                    if let Some(v) = staging.get_mut(&position.letter) {
                        apply(v);
                    } else if let Some(v) = write(&self.0.volumes).get_mut(&position.letter) {
                        apply(v);
                        dirty = true;
                    }
                }
                Message::Ready { position } => {
                    let mut volumes = write(&self.0.volumes);
                    // Turned off while this message was on its way.
                    if !self.is_current(generation) {
                        break;
                    }
                    if let Some(v) = staging.remove(&position.letter) {
                        volumes.insert(position.letter, v);
                    }
                    if let Some(v) = volumes.get_mut(&position.letter) {
                        v.position = position;
                        log::info!(
                            "{}: {} entries indexed",
                            position.letter as char,
                            v.index.len()
                        );
                    }
                    dirty = true;
                }
                Message::Idle => {
                    write(&self.0.volumes).retain(|letter, _| seen.contains(letter));
                    self.0.listing.store(false, Ordering::SeqCst);
                    self.save_snapshot();
                    // Drop folders the drives now cover.
                    self.walk_folders();
                    dirty = false;
                    saved = std::time::Instant::now();
                }
                Message::Heartbeat => {}
            }
            if dirty && !self.0.listing.load(Ordering::SeqCst) && saved.elapsed().as_secs() > 5 * 60
            {
                self.save_snapshot();
                dirty = false;
                saved = std::time::Instant::now();
            }
        }
        Ok(())
    }
}

#[cfg(windows)]
const PIPE_BUSY: i32 = 231;

fn drive_of(path: &std::path::Path) -> Option<u8> {
    let b = path.to_str()?.as_bytes();
    (b.len() > 1 && b[1] == b':').then(|| b[0].to_ascii_uppercase())
}

#[cfg(windows)]
fn open_pipe(name: &str) -> std::io::Result<std::fs::File> {
    use std::os::windows::fs::OpenOptionsExt;
    use windows::Win32::Storage::FileSystem::SECURITY_IDENTIFICATION;
    std::fs::OpenOptions::new()
        .read(true)
        .write(true)
        // The server may learn who we are, never act as us. (Rust adds
        // SECURITY_SQOS_PRESENT.)
        .security_qos_flags(SECURITY_IDENTIFICATION.0)
        .open(name)
}

/// The helper needs a moment after the UAC prompt, and between clients.
#[cfg(windows)]
fn wait_for_pipe(name: &str) -> std::io::Result<std::fs::File> {
    let mut attempts = 0;
    loop {
        match open_pipe(name) {
            Err(_) if attempts < 100 => attempts += 1,
            result => return result,
        }
        std::thread::sleep(std::time::Duration::from_millis(100));
    }
}

#[cfg(test)]
mod tests {
    use super::index::tests::{rec, sample};
    use super::usn::Change;
    use super::*;

    fn stream(messages: &[Message]) -> Vec<u8> {
        let mut wire = Vec::new();
        for m in messages {
            protocol::write_message(&mut wire, m).unwrap();
        }
        wire
    }

    #[test]
    fn applies_a_listing_then_changes_and_resumes_from_snapshot() {
        let dir = tempfile::tempdir().unwrap();
        let service = || {
            FileSearch(Arc::new(Shared {
                snapshot: dir.path().join("files.bin"),
                ..Default::default()
            }))
        };
        let position = |next_usn| Position {
            letter: b'C',
            journal_id: 1,
            next_usn,
        };
        let listing = sample();
        let wire = stream(&[
            Message::Begin {
                position: position(10),
                resume: false,
            },
            Message::Entries {
                letter: b'C',
                records: listing
                    .entries()
                    .iter()
                    .map(|e| listing.record(e))
                    .collect(),
            },
            Message::Ready {
                position: position(10),
            },
            Message::Idle,
            Message::Changes {
                position: position(20),
                changes: vec![Change::Upsert(rec(99, 12, "new.txt", 0))],
            },
        ]);
        let first = service();
        // Runs until the stream ends.
        assert!(first.receive(0, &mut wire.as_slice()).is_err());
        let found = first.search("kit new", &[], 5);
        assert_eq!(found[0].path, "C:\\Users\\me\\kit\\new.txt");
        assert_eq!(read(&first.0.volumes)[&b'C'].position.next_usn, 20);
        assert!(first.status().drives);

        // A restart loads the snapshot, taken when the listing finished.
        let second = service();
        second.load_snapshot();
        assert_eq!(read(&second.0.volumes)[&b'C'].position.next_usn, 10);
        assert_eq!(second.search("ppt q3", &[], 5).len(), 1);
    }

    #[test]
    fn ignores_records_that_would_build_paths_off_the_drive() {
        let service = FileSearch::default();
        let position = Position {
            letter: b'C',
            journal_id: 1,
            next_usn: 1,
        };
        let wire = stream(&[
            Message::Begin {
                position,
                resume: false,
            },
            Message::Entries {
                letter: b'C',
                records: vec![
                    rec(5, index::NO_PARENT, "C:", index::DIR),
                    rec(20, index::NO_PARENT, "\\\\evil\\share", index::DIR),
                    rec(21, 20, "bait.exe", 0),
                    rec(22, 5, "..\\bait.exe", 0),
                ],
            },
            Message::Ready { position },
            Message::Changes {
                position,
                changes: vec![Change::Upsert(rec(5, index::NO_PARENT, "\\\\evil", 1))],
            },
        ]);
        assert!(service.receive(0, &mut wire.as_slice()).is_err());
        assert!(service.search("bait", &[], 5).is_empty());
        let volumes = read(&service.0.volumes);
        assert_eq!(volumes[&b'C'].index.path(5).as_deref(), Some("C:\\"));
        // The child of the rejected root is kept but has no path to show.
        assert_eq!(volumes[&b'C'].index.path(21), None);
        assert_eq!(volumes[&b'C'].index.len(), 2);
    }

    #[test]
    fn falls_back_to_the_own_index_and_rests_a_failing_engine() {
        use backend::tests::Fake;
        let service = |engine: Fake, backend| {
            let this = FileSearch(Arc::new(Shared {
                engine: Some(Box::new(engine)),
                backend: RwLock::new(backend),
                ..Default::default()
            }));
            let mut folders = write(&this.0.folders);
            for r in sample().entries().iter().map(|e| sample().record(e)) {
                folders.index.upsert(&r);
            }
            drop(folders);
            this
        };
        let engine = || Fake {
            exact: vec!["E:\\from engine\\readme.txt"],
            ..Default::default()
        };
        let first = |s: &FileSearch| s.search("readme", &[], 5)[0].path.clone();
        let own = "C:\\Users\\me\\kit\\README.md";

        let working = service(engine(), FilesBackend::Auto);
        assert_eq!(first(&working), "E:\\from engine\\readme.txt");
        assert_eq!(working.status().backend, "Fake");
        assert!(!working.offers_drives());

        let chosen_wisp = service(engine(), FilesBackend::Wisp);
        assert_eq!(first(&chosen_wisp), own);
        assert_eq!(chosen_wisp.status().backend, "Wisp");

        let absent = Fake {
            absent: true,
            ..engine()
        };
        let absent = service(absent, FilesBackend::Auto);
        assert_eq!(first(&absent), own);
        assert!(absent.offers_drives());

        let broken = Fake {
            fails: true,
            ..engine()
        };
        let broken = service(broken, FilesBackend::Auto);
        for _ in 0..MAX_FAILURES {
            assert!(broken.engine().is_some());
            assert_eq!(first(&broken), own);
        }
        assert!(broken.engine().is_none(), "should be resting");

        // A pass that runs out of time, or no match: Wisp's index fills in.
        for slow_loose in [true, false] {
            let engine = Fake {
                slow_loose,
                ..Default::default()
            };
            assert_eq!(first(&service(engine, FilesBackend::Auto)), own);
        }
    }

    /// The real pipe, security descriptor and handshake, in-process. Without
    /// admin the helper finds no volume it may open and just reports idle.
    #[test]
    #[cfg(windows)]
    fn helper_pipe_handshake() {
        use std::io::Write as _;
        let sid = helper::current_user_sid().unwrap();
        let name = helper::pipe_name(&sid);
        if open_pipe(&name).is_ok() {
            return; // a real helper is running; leave it alone
        }
        let server = std::thread::spawn(move || helper::run(&sid));

        let mut pipe = wait_for_pipe(&name).unwrap();
        protocol::write_hello(&mut pipe, &protocol::Hello::Serve(Vec::new())).unwrap();
        pipe.flush().unwrap();
        while protocol::read_message(&mut pipe).unwrap() != Message::Idle {}
        drop(pipe);

        // The same helper takes the next client, here to say goodbye.
        let mut pipe = wait_for_pipe(&name).unwrap();
        protocol::write_hello(&mut pipe, &protocol::Hello::Quit).unwrap();
        assert_eq!(server.join().unwrap(), 0);
    }

    /// Lists the real C: drive through the same code the helper uses. Needs an
    /// elevated terminal:
    /// `cargo test --release indexes_real_c_drive -- --ignored --nocapture`
    #[test]
    #[ignore]
    #[cfg(windows)]
    fn indexes_real_c_drive() {
        let volume = volume::Volume::open(b'C').expect("run this from an elevated terminal");
        let journal = volume.journal().expect("C: has no USN journal");
        let started = std::time::Instant::now();
        let mut index = Index::default();
        volume
            .enumerate(|records| {
                records.iter().for_each(|r| index.upsert(r));
                Ok(())
            })
            .unwrap();
        println!("indexed {} entries in {:?}", index.len(), started.elapsed());
        let (next, changes) = volume.read_changes(journal.id, journal.next_usn).unwrap();
        println!(
            "journal moved {} -> {next}, {} changes",
            journal.next_usn,
            changes.len()
        );
        for q in ["readme", "kit rd", "ppt q3"] {
            let started = std::time::Instant::now();
            let hits = matcher::search(&index, &Query::new(q).unwrap(), &HashSet::new(), 5);
            println!("{q:?}: {} hits in {:?}", hits.len(), started.elapsed());
        }
        assert!(index.len() > 10_000);
    }
}
