//! Debounce and coalescing of slider writes: a monitor's DDC/CI bus takes tens
//! to hundreds of milliseconds per write, so a drag must send only the newest
//! value per monitor, and only once the slider has paused briefly.

use std::collections::HashMap;
use std::time::{Duration, Instant};

/// Writes for one monitor wait this long after the last change before going out.
pub const DEBOUNCE: Duration = Duration::from_millis(60);
/// A continuous drag still sends at least this often, so the screen follows.
pub const MAX_WAIT: Duration = Duration::from_millis(250);

#[derive(Debug, Clone, Copy)]
struct Entry {
    value: u32,
    /// When the value last changed.
    last: Instant,
    /// When the oldest unsent change arrived.
    first: Instant,
}

/// The newest wanted value per monitor id.
#[derive(Debug, Default)]
pub struct Coalescer {
    pending: HashMap<String, Entry>,
}

impl Coalescer {
    /// Records `value` for `id`, replacing any older unsent value.
    pub fn push(&mut self, id: &str, value: u32, now: Instant) {
        self.pending
            .entry(id.to_owned())
            .and_modify(|e| {
                e.value = value;
                e.last = now;
            })
            .or_insert(Entry {
                value,
                last: now,
                first: now,
            });
    }

    pub fn is_empty(&self) -> bool {
        self.pending.is_empty()
    }

    fn due(entry: &Entry) -> Instant {
        (entry.last + DEBOUNCE).min(entry.first + MAX_WAIT)
    }

    /// How long until the next value is due (zero if already), or `None` when
    /// nothing is waiting.
    pub fn wait(&self, now: Instant) -> Option<Duration> {
        self.pending
            .values()
            .map(|e| Self::due(e).saturating_duration_since(now))
            .min()
    }

    /// Removes and returns the values that are due, sorted by id.
    pub fn take_due(&mut self, now: Instant) -> Vec<(String, u32)> {
        let mut ready: Vec<_> = self
            .pending
            .iter()
            .filter(|(_, e)| Self::due(e) <= now)
            .map(|(id, e)| (id.clone(), e.value))
            .collect();
        for (id, _) in &ready {
            self.pending.remove(id);
        }
        ready.sort();
        ready
    }

    /// Removes and returns everything, due or not (for shutdown).
    pub fn take_all(&mut self) -> Vec<(String, u32)> {
        let mut all: Vec<_> = self.pending.drain().map(|(id, e)| (id, e.value)).collect();
        all.sort();
        all
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ms(n: u64) -> Duration {
        Duration::from_millis(n)
    }

    #[test]
    fn only_the_latest_value_per_monitor_is_sent() {
        let t0 = Instant::now();
        let mut c = Coalescer::default();
        for (i, v) in [10, 20, 30, 40].into_iter().enumerate() {
            c.push("a", v, t0 + ms(i as u64 * 10));
        }
        c.push("b", 70, t0 + ms(5));
        let due = t0 + ms(30) + DEBOUNCE;
        assert_eq!(c.take_due(due), vec![("a".into(), 40), ("b".into(), 70)]);
        assert!(c.is_empty());
    }

    #[test]
    fn waits_for_the_slider_to_pause() {
        let t0 = Instant::now();
        let mut c = Coalescer::default();
        assert_eq!(c.wait(t0), None);
        c.push("a", 10, t0);
        assert_eq!(c.wait(t0), Some(DEBOUNCE));
        assert!(c.take_due(t0 + DEBOUNCE - ms(1)).is_empty());
        // A new value restarts the wait.
        c.push("a", 11, t0 + ms(40));
        assert!(c.take_due(t0 + DEBOUNCE + ms(1)).is_empty());
        assert_eq!(c.wait(t0 + ms(40)), Some(DEBOUNCE));
        assert_eq!(c.take_due(t0 + ms(40) + DEBOUNCE), vec![("a".into(), 11)]);
    }

    #[test]
    fn a_long_drag_still_updates_the_screen() {
        let t0 = Instant::now();
        let mut c = Coalescer::default();
        // A value every 20ms never lets the debounce expire...
        for i in 0..=12u64 {
            c.push("a", i as u32, t0 + ms(i * 20));
        }
        // ...but MAX_WAIT after the first one it goes out anyway.
        assert_eq!(c.wait(t0 + ms(240)), Some(ms(10)));
        assert_eq!(c.take_due(t0 + MAX_WAIT), vec![("a".into(), 12)]);
    }

    #[test]
    fn monitors_wait_independently() {
        let t0 = Instant::now();
        let mut c = Coalescer::default();
        c.push("a", 1, t0);
        c.push("b", 2, t0 + ms(50));
        assert_eq!(c.take_due(t0 + DEBOUNCE), vec![("a".into(), 1)]);
        assert_eq!(c.wait(t0 + DEBOUNCE), Some(ms(50)));
        assert_eq!(c.take_all(), vec![("b".into(), 2)]);
    }
}
