//! Monitor brightness: external monitors over DDC/CI, the laptop panel over WMI.
//!
//! DDC/CI is slow (tens to hundreds of ms per call, and it can fail), so every
//! call to the monitors happens on one worker thread. The UI only ever reads
//! the cached values and queues writes; the worker sends the newest value per
//! monitor once a slider pauses (see [`coalesce`]).

mod coalesce;
#[cfg(windows)]
mod sys;
#[cfg(windows)]
pub mod hdr;

use coalesce::Coalescer;
use serde::Serialize;
use std::collections::HashMap;
use std::sync::mpsc::{self, Receiver, RecvTimeoutError, Sender};
use std::sync::{Arc, Condvar, Mutex, MutexGuard};
use std::time::{Duration, Instant};

/// A refresh (hot-plugged monitor) is started by `list` when the cache is older.
const STALE_AFTER: Duration = Duration::from_secs(30);
/// How long `list` waits for the first enumeration.
const FIRST_LIST_WAIT: Duration = Duration::from_secs(20);

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Kind {
    Internal,
    External,
}

/// One monitor, as the UI sees it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct MonitorInfo {
    /// Stable across restarts and re-enumeration.
    pub id: String,
    pub name: String,
    pub kind: Kind,
    /// The last value read or written, in `min..=max`.
    pub value: u32,
    pub min: u32,
    pub max: u32,
    /// False for monitors that answer neither DDC/CI nor WMI.
    pub supported: bool,
}

/// What the worker needs from the system; the Windows one is in `sys`.
pub trait Backend {
    /// Finds the monitors and reads their current values.
    fn enumerate(&mut self) -> Vec<MonitorInfo>;
    /// Sets the monitor's brightness (already inside its `min..=max`).
    fn write(&mut self, id: &str, value: u32) -> Result<(), String>;
    /// Reads the monitor's brightness.
    fn read(&mut self, id: &str) -> Option<u32>;
}

/// No monitors: other platforms.
#[cfg(not(windows))]
struct NoBackend;

#[cfg(not(windows))]
impl Backend for NoBackend {
    fn enumerate(&mut self) -> Vec<MonitorInfo> {
        Vec::new()
    }
    fn write(&mut self, _: &str, _: u32) -> Result<(), String> {
        Err("not supported on this platform".into())
    }
    fn read(&mut self, _: &str) -> Option<u32> {
        None
    }
}

#[derive(Default)]
struct Cache {
    /// `None` until the first enumeration has finished.
    monitors: Option<Vec<MonitorInfo>>,
    refreshed: Option<Instant>,
}

#[derive(Default)]
struct Shared {
    cache: Mutex<Cache>,
    ready: Condvar,
}

impl Shared {
    fn lock(&self) -> MutexGuard<'_, Cache> {
        self.cache.lock().unwrap_or_else(|e| e.into_inner())
    }
}

enum Msg {
    Set { id: String, value: u32 },
    Refresh,
    Shutdown,
}

/// Handle to the worker; cheap to use from any thread, never blocks on a monitor.
pub struct Brightness {
    shared: Arc<Shared>,
    tx: Sender<Msg>,
    /// What `adjust_all` last asked of each monitor, so a held shortcut keeps
    /// climbing while the monitor's own value is still catching up.
    asked: Mutex<HashMap<String, (u32, Instant)>>,
}

/// How long an asked-for value stands in for a monitor's real one.
const ASKED_FOR: Duration = Duration::from_secs(2);

impl Brightness {
    /// Starts the worker for this machine's monitors. `on_change` runs on the
    /// worker after the list or any value changed.
    pub fn start(on_change: impl Fn(&[MonitorInfo]) + Send + 'static) -> Self {
        #[cfg(windows)]
        return Self::with_backend(sys::Windows::new, on_change);
        #[cfg(not(windows))]
        Self::with_backend(|| NoBackend, on_change)
    }

    /// `make` runs on the worker thread (COM must be set up there).
    pub fn with_backend<B: Backend>(
        make: impl FnOnce() -> B + Send + 'static,
        on_change: impl Fn(&[MonitorInfo]) + Send + 'static,
    ) -> Self {
        let shared = Arc::new(Shared::default());
        let (tx, rx) = mpsc::channel();
        let worker = shared.clone();
        std::thread::Builder::new()
            .name("brightness".into())
            .spawn(move || run(make(), rx, &worker, &on_change))
            .expect("brightness thread");
        Self {
            shared,
            tx,
            asked: Mutex::default(),
        }
    }

    /// The monitors with their cached values. Waits for the first enumeration,
    /// then answers at once; an old cache is refreshed in the background.
    pub fn list(&self) -> Vec<MonitorInfo> {
        let mut cache = self.shared.lock();
        let deadline = Instant::now() + FIRST_LIST_WAIT;
        while cache.monitors.is_none() {
            let left = deadline.saturating_duration_since(Instant::now());
            if left.is_zero() {
                return Vec::new();
            }
            cache = self
                .shared
                .ready
                .wait_timeout(cache, left)
                .unwrap_or_else(|e| e.into_inner())
                .0;
        }
        if cache.refreshed.is_some_and(|t| t.elapsed() > STALE_AFTER) {
            let _ = self.tx.send(Msg::Refresh);
        }
        cache.monitors.clone().unwrap_or_default()
    }

    /// Queues a write of `value` (clamped to the monitor's range).
    pub fn set(&self, id: &str, value: u32) -> Result<(), String> {
        let cache = self.shared.lock();
        let monitor = cache
            .monitors
            .iter()
            .flatten()
            .find(|m| m.id == id)
            .ok_or("No such monitor")?;
        if !monitor.supported {
            return Err(format!(
                "{} does not support brightness control",
                monitor.name
            ));
        }
        let value = value.clamp(monitor.min, monitor.max);
        drop(cache);
        self.tx
            .send(Msg::Set {
                id: id.to_owned(),
                value,
            })
            .map_err(|e| e.to_string())
    }

    /// Sets every supported monitor to `percent` (0 to 100) of its own range.
    pub fn set_all(&self, percent: u32) {
        let targets: Vec<_> = self
            .shared
            .lock()
            .monitors
            .iter()
            .flatten()
            .filter(|m| m.supported)
            .map(|m| (m.id.clone(), at_percent(m, percent)))
            .collect();
        for (id, value) in targets {
            let _ = self.tx.send(Msg::Set { id, value });
        }
    }
}

impl Brightness {
    /// Moves every supported monitor by `delta` percent of its own range (at
    /// least one step), staying inside the range.
    pub fn adjust_all(&self, delta: i32) {
        let now = Instant::now();
        let monitors = self.shared.lock().monitors.clone().unwrap_or_default();
        let mut asked = self.asked.lock().unwrap_or_else(|e| e.into_inner());
        for m in monitors.iter().filter(|m| m.supported) {
            let current = asked
                .get(&m.id)
                .filter(|(_, at)| now.duration_since(*at) < ASKED_FOR)
                .map_or(m.value, |(value, _)| *value);
            let span = m.max.saturating_sub(m.min) as f64;
            let mut step = (span * delta as f64 / 100.0).round() as i64;
            if step == 0 {
                step = delta.signum() as i64;
            }
            let next = (current as i64 + step).clamp(m.min as i64, m.max as i64) as u32;
            asked.insert(m.id.clone(), (next, now));
            let _ = self.tx.send(Msg::Set {
                id: m.id.clone(),
                value: next,
            });
        }
    }
}

impl Drop for Brightness {
    fn drop(&mut self) {
        let _ = self.tx.send(Msg::Shutdown);
    }
}

fn at_percent(m: &MonitorInfo, percent: u32) -> u32 {
    let span = (m.max - m.min) as f64;
    m.min + (span * percent.min(100) as f64 / 100.0).round() as u32
}

fn run<B: Backend>(
    mut backend: B,
    rx: Receiver<Msg>,
    shared: &Shared,
    on_change: &impl Fn(&[MonitorInfo]),
) {
    let mut pending = Coalescer::default();
    let publish = |monitors: Vec<MonitorInfo>, refreshed: bool| {
        {
            let mut cache = shared.lock();
            cache.monitors = Some(monitors.clone());
            if refreshed {
                cache.refreshed = Some(Instant::now());
            }
        }
        shared.ready.notify_all();
        on_change(&monitors);
    };
    publish(backend.enumerate(), true);

    loop {
        let msg = match pending.wait(Instant::now()) {
            None => rx.recv().ok(),
            Some(wait) => match rx.recv_timeout(wait) {
                Ok(msg) => Some(msg),
                Err(RecvTimeoutError::Timeout) => None,
                Err(RecvTimeoutError::Disconnected) => break,
            },
        };
        let mut writes = Vec::new();
        match msg {
            Some(Msg::Set { id, value }) => pending.push(&id, value, Instant::now()),
            // A rescan resets handles; wait until the slider is idle.
            Some(Msg::Refresh) if pending.is_empty() => publish(backend.enumerate(), true),
            Some(Msg::Refresh) => {}
            Some(Msg::Shutdown) => {
                writes = pending.take_all();
                apply(&mut backend, shared, &writes);
                break;
            }
            None if pending.wait(Instant::now()).is_none() => break,
            None => {}
        }
        if writes.is_empty() {
            writes = pending.take_due(Instant::now());
        }
        if !writes.is_empty() {
            apply(&mut backend, shared, &writes);
            let monitors = shared.lock().monitors.clone().unwrap_or_default();
            on_change(&monitors);
        }
    }
}

/// Sends the writes and records the result in the cache. A monitor that
/// refuses is read back; one that will not even answer is marked unsupported.
fn apply<B: Backend>(backend: &mut B, shared: &Shared, writes: &[(String, u32)]) {
    for (id, value) in writes {
        let result = backend.write(id, *value);
        let actual = match &result {
            Ok(()) => Some(*value),
            Err(e) => {
                log::warn!("brightness {id}: {e}");
                backend.read(id)
            }
        };
        let mut cache = shared.lock();
        if let Some(m) = cache.monitors.iter_mut().flatten().find(|m| &m.id == id) {
            match actual {
                Some(v) => m.value = v,
                None => m.supported = false,
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicUsize, Ordering};

    fn monitor(id: &str, value: u32, max: u32, supported: bool) -> MonitorInfo {
        MonitorInfo {
            id: id.into(),
            name: id.to_uppercase(),
            kind: Kind::External,
            value,
            min: 0,
            max,
            supported,
        }
    }

    #[derive(Clone, Default)]
    struct Log(Arc<Mutex<Vec<(String, u32)>>>);

    struct Fake {
        log: Log,
        fail: bool,
    }

    impl Backend for Fake {
        fn enumerate(&mut self) -> Vec<MonitorInfo> {
            vec![
                monitor("a", 10, 100, true),
                monitor("b", 0, 255, true),
                monitor("c", 0, 100, false),
            ]
        }
        fn write(&mut self, id: &str, value: u32) -> Result<(), String> {
            self.log.0.lock().unwrap().push((id.into(), value));
            if self.fail {
                Err("busy".into())
            } else {
                Ok(())
            }
        }
        fn read(&mut self, _: &str) -> Option<u32> {
            None
        }
    }

    fn start(fail: bool) -> (Brightness, Log, Arc<AtomicUsize>) {
        let log = Log::default();
        let changes = Arc::new(AtomicUsize::new(0));
        let (l, c) = (log.clone(), changes.clone());
        let b = Brightness::with_backend(
            move || Fake { log: l, fail },
            move |_| {
                c.fetch_add(1, Ordering::SeqCst);
            },
        );
        (b, log, changes)
    }

    #[test]
    fn a_drag_becomes_one_write_with_the_final_value() {
        let (b, log, _) = start(false);
        assert_eq!(b.list().len(), 3);
        for v in 1..=50 {
            b.set("a", v).unwrap();
        }
        b.set("b", 200).unwrap();
        // Dropping the handle flushes anything still waiting.
        drop(b);
        std::thread::sleep(Duration::from_millis(100));
        let writes = log.0.lock().unwrap().clone();
        assert_eq!(writes, vec![("a".to_string(), 50), ("b".to_string(), 200)]);
    }

    #[test]
    fn the_cache_follows_writes_and_values_are_clamped() {
        let (b, _, changes) = start(false);
        b.list();
        b.set("a", 500).unwrap();
        std::thread::sleep(Duration::from_millis(400));
        assert_eq!(b.list()[0].value, 100);
        assert!(changes.load(Ordering::SeqCst) >= 2);
    }

    #[test]
    fn unsupported_and_unknown_monitors_are_rejected() {
        let (b, log, _) = start(false);
        b.list();
        assert!(b.set("c", 5).unwrap_err().contains("does not support"));
        assert!(b.set("zzz", 5).is_err());
        drop(b);
        std::thread::sleep(Duration::from_millis(50));
        assert!(log.0.lock().unwrap().is_empty());
    }

    #[test]
    fn a_monitor_that_stops_answering_becomes_unsupported() {
        let (b, _, _) = start(true);
        b.list();
        b.set("a", 40).unwrap();
        std::thread::sleep(Duration::from_millis(400));
        assert!(!b.list()[0].supported);
    }

    #[test]
    fn a_held_shortcut_keeps_stepping_from_the_last_request() {
        let (b, log, _) = start(false);
        b.list();
        // "a" starts at 10 of 100, "b" at 0 of 255.
        b.adjust_all(10);
        b.adjust_all(10);
        b.adjust_all(-5);
        drop(b);
        std::thread::sleep(Duration::from_millis(100));
        let mut writes = log.0.lock().unwrap().clone();
        writes.sort();
        // 10 + 10 + 10 - 5, and 0 + 26 + 26 - 13 (255 * 10% rounds to 26).
        assert_eq!(writes, vec![("a".to_string(), 25), ("b".to_string(), 39)]);
    }

    #[test]
    fn set_all_maps_a_percentage_onto_each_range() {
        let (b, log, _) = start(false);
        b.list();
        b.set_all(50);
        drop(b);
        std::thread::sleep(Duration::from_millis(100));
        let mut writes = log.0.lock().unwrap().clone();
        writes.sort();
        // "c" is unsupported and left alone.
        assert_eq!(writes, vec![("a".to_string(), 50), ("b".to_string(), 128)]);
    }
}
