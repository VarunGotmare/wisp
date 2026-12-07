//! Launch-frequency tracking ("frecency"), stored as `usage.json` in the app
//! data directory.

use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::Mutex;
use std::time::{SystemTime, UNIX_EPOCH};

#[derive(Debug, Clone, Copy, Default, Serialize, Deserialize, PartialEq)]
pub struct Usage {
    pub count: u32,
    /// Unix seconds of the last launch.
    pub last: u64,
}

const DAY: u64 = 86_400;

impl Usage {
    /// Ranking boost: grows with launch count (logarithmically, so a handful of
    /// launches matter but hundreds don't drown out the match quality) and
    /// fades as the last launch gets older.
    pub fn boost(&self, now: u64) -> i64 {
        if self.count == 0 {
            return 0;
        }
        let age = now.saturating_sub(self.last);
        let recency = match age {
            a if a < DAY => 1.0,
            a if a < 7 * DAY => 0.8,
            a if a < 30 * DAY => 0.6,
            _ => 0.4,
        };
        // nucleo scores for a decent match are ~50-250; cap the boost at ~80
        // so a much better textual match still wins.
        let raw = 30.0 * (1.0 + self.count as f64).ln() * recency;
        raw.min(80.0).round() as i64
    }
}

pub struct UsageStore {
    path: Option<PathBuf>,
    data: Mutex<HashMap<String, Usage>>,
}

pub fn now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

impl UsageStore {
    /// Loads from `path`; a missing or corrupt file starts empty.
    pub fn load(path: PathBuf) -> Self {
        let data = std::fs::read(&path)
            .ok()
            .and_then(|bytes| serde_json::from_slice(&bytes).ok())
            .unwrap_or_default();
        Self {
            path: Some(path),
            data: Mutex::new(data),
        }
    }

    #[cfg(test)]
    pub fn in_memory() -> Self {
        Self {
            path: None,
            data: Mutex::new(HashMap::new()),
        }
    }

    pub fn boost(&self, id: &str, now: u64) -> i64 {
        self.lock().get(id).map_or(0, |u| u.boost(now))
    }

    pub fn record(&self, id: &str, now: u64) {
        let snapshot = {
            let mut data = self.lock();
            let u = data.entry(id.to_string()).or_default();
            u.count = u.count.saturating_add(1);
            u.last = now;
            data.clone()
        };
        self.save(&snapshot);
    }

    /// Ids ordered by boost, best first.
    pub fn top(&self, n: usize, now: u64) -> Vec<String> {
        let data = self.lock();
        let mut v: Vec<_> = data
            .iter()
            .map(|(k, u)| (k.clone(), u.boost(now)))
            .collect();
        v.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.cmp(&b.0)));
        v.into_iter().take(n).map(|(k, _)| k).collect()
    }

    fn lock(&self) -> std::sync::MutexGuard<'_, HashMap<String, Usage>> {
        self.data.lock().unwrap_or_else(|e| e.into_inner())
    }

    fn save(&self, data: &HashMap<String, Usage>) {
        let Some(path) = &self.path else { return };
        if let Some(dir) = path.parent() {
            let _ = std::fs::create_dir_all(dir);
        }
        // Write-then-rename so a crash never leaves a half-written file.
        let tmp = path.with_extension("json.tmp");
        match serde_json::to_vec_pretty(data) {
            Ok(bytes) => {
                if std::fs::write(&tmp, bytes).is_ok() {
                    let _ = std::fs::rename(&tmp, path);
                }
            }
            Err(e) => log::warn!("could not save usage: {e}"),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn boost_grows_with_count_and_fades_with_age() {
        let now = 100 * DAY;
        let once = Usage {
            count: 1,
            last: now,
        };
        let often = Usage {
            count: 20,
            last: now,
        };
        let stale = Usage {
            count: 20,
            last: now - 60 * DAY,
        };
        assert!(often.boost(now) > once.boost(now));
        assert!(stale.boost(now) < often.boost(now));
        assert_eq!(Usage::default().boost(now), 0);
        assert!(
            Usage {
                count: 10_000,
                last: now
            }
            .boost(now)
                <= 80
        );
    }

    #[test]
    fn records_and_ranks() {
        let s = UsageStore::in_memory();
        s.record("a", 1000);
        s.record("b", 1000);
        s.record("b", 1000);
        assert_eq!(s.top(5, 1000), ["b", "a"]);
        assert!(s.boost("b", 1000) > s.boost("a", 1000));
        assert_eq!(s.boost("zzz", 1000), 0);
    }

    #[test]
    fn persists_to_disk() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("nested").join("usage.json");
        UsageStore::load(path.clone()).record("app:notepad", 42);
        let reloaded = UsageStore::load(path);
        assert_eq!(reloaded.top(1, 42), ["app:notepad"]);
    }

    #[test]
    fn corrupt_file_starts_empty() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("usage.json");
        std::fs::write(&path, b"{not json").unwrap();
        assert!(UsageStore::load(path).top(5, 0).is_empty());
    }
}
