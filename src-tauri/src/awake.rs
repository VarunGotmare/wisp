//! Keep awake: stops the PC sleeping and the screen turning off, for a while
//! or until turned off (the flyout's Keep awake tile).
//!
//! `SetThreadExecutionState` is per thread, so one thread owns the request for
//! the whole run: it takes commands from a channel, times out at the deadline
//! and clears the request on expiry, on turn-off and when Wisp exits.

use serde::Serialize;
use std::sync::mpsc::{self, RecvTimeoutError, Sender};
use std::sync::{Arc, Mutex};
use std::thread::JoinHandle;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};
use tauri::{AppHandle, Emitter, Manager, State};

/// The durations the flyout offers, in minutes; `None` is "until turned off".
pub const DURATIONS: [u32; 3] = [30, 60, 120];

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AwakeStatus {
    pub on: bool,
    /// When it stops, in ms since the Unix epoch; `None` while on means
    /// until turned off.
    pub until: Option<u64>,
}

type Reply = Sender<Result<AwakeStatus, String>>;

enum Cmd {
    Start(Option<u32>, Reply),
    Stop(Reply),
    Quit,
}

pub struct Awake {
    tx: Mutex<Sender<Cmd>>,
    status: Arc<Mutex<AwakeStatus>>,
    thread: Mutex<Option<JoinHandle<()>>>,
}

fn lock<T>(m: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}

/// Only the offered durations are accepted.
pub fn valid(minutes: Option<u32>) -> bool {
    minutes.is_none_or(|m| DURATIONS.contains(&m))
}

/// Asks Windows to keep the system and display on (`true`) or clears the
/// request (`false`). False when the call failed.
fn hold(on: bool) -> bool {
    #[cfg(windows)]
    {
        use windows::Win32::System::Power::{
            SetThreadExecutionState, ES_CONTINUOUS, ES_DISPLAY_REQUIRED, ES_SYSTEM_REQUIRED,
        };
        let flags = if on {
            ES_CONTINUOUS | ES_SYSTEM_REQUIRED | ES_DISPLAY_REQUIRED
        } else {
            ES_CONTINUOUS
        };
        // Returns the previous state, or 0 on failure.
        unsafe { SetThreadExecutionState(flags) }.0 != 0
    }
    #[cfg(not(windows))]
    {
        let _ = on;
        true
    }
}

fn epoch_ms(after: Duration) -> u64 {
    (SystemTime::now() + after)
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0)
}

/// Starts the thread and manages the state. Call once, from setup.
pub fn setup(app: &AppHandle) {
    let (tx, rx) = mpsc::channel::<Cmd>();
    let status = Arc::new(Mutex::new(AwakeStatus::default()));
    let shared = status.clone();
    let handle = app.clone();
    let thread = std::thread::Builder::new()
        .name("wisp-awake".into())
        .spawn(move || {
            let publish = |s: AwakeStatus| {
                *lock(&shared) = s;
                let _ = handle.emit("awake://changed", s);
                // Queue the tooltip on the main thread without waiting for it, so
                // this thread never blocks on the main thread (which may be in
                // `shutdown`, waiting for this thread).
                let tip = if s.on { "Wisp · keeping the PC awake" } else { "Wisp" };
                let main = handle.clone();
                let _ = handle.run_on_main_thread(move || {
                    if let Some(tray) = main.tray_by_id("wisp") {
                        let _ = tray.set_tooltip(Some(tip));
                    }
                });
            };
            let mut deadline: Option<Instant> = None;
            loop {
                let cmd = match deadline {
                    Some(d) => match rx.recv_timeout(d.saturating_duration_since(Instant::now())) {
                        Ok(c) => Some(c),
                        Err(RecvTimeoutError::Timeout) => None,
                        Err(RecvTimeoutError::Disconnected) => Some(Cmd::Quit),
                    },
                    None => Some(rx.recv().unwrap_or(Cmd::Quit)),
                };
                match cmd {
                    // Expired.
                    None => {
                        deadline = None;
                        hold(false);
                        publish(AwakeStatus::default());
                    }
                    Some(Cmd::Start(minutes, reply)) => {
                        if !hold(true) {
                            hold(false);
                            deadline = None;
                            publish(AwakeStatus::default());
                            let _ = reply.send(Err("Windows refused the keep-awake request".into()));
                            continue;
                        }
                        let after = minutes.map(|m| Duration::from_secs(u64::from(m) * 60));
                        deadline = after.map(|a| Instant::now() + a);
                        let s = AwakeStatus { on: true, until: after.map(epoch_ms) };
                        publish(s);
                        let _ = reply.send(Ok(s));
                    }
                    Some(Cmd::Stop(reply)) => {
                        deadline = None;
                        hold(false);
                        publish(AwakeStatus::default());
                        let _ = reply.send(Ok(AwakeStatus::default()));
                    }
                    Some(Cmd::Quit) => {
                        hold(false);
                        break;
                    }
                }
            }
        })
        .ok();
    app.manage(Awake { tx: Mutex::new(tx), status, thread: Mutex::new(thread) });
}

impl Awake {
    fn ask(&self, make: impl FnOnce(Reply) -> Cmd) -> Result<AwakeStatus, String> {
        let (reply, answer) = mpsc::channel();
        lock(&self.tx).send(make(reply)).map_err(|_| "keep awake is not running".to_string())?;
        answer
            .recv_timeout(Duration::from_secs(2))
            .map_err(|_| "keep awake did not answer".to_string())?
    }
}

/// Clears the request and stops the thread. Call on exit.
pub fn shutdown(app: &AppHandle) {
    if let Some(awake) = app.try_state::<Awake>() {
        let _ = lock(&awake.tx).send(Cmd::Quit);
        // Wait briefly for the request to be cleared, but never hang the exit:
        // the request belongs to the thread, so Windows drops it once the
        // process ends anyway.
        if let Some(t) = lock(&awake.thread).take() {
            let until = Instant::now() + Duration::from_secs(1);
            while !t.is_finished() && Instant::now() < until {
                std::thread::sleep(Duration::from_millis(10));
            }
            if t.is_finished() {
                let _ = t.join();
            }
        }
    }
}

#[tauri::command]
pub fn awake_status(awake: State<'_, Awake>) -> AwakeStatus {
    *lock(&awake.status)
}

/// Keeps the PC awake for `minutes` (30, 60 or 120), or until turned off.
#[tauri::command(async)]
pub fn awake_start(minutes: Option<u32>, awake: State<'_, Awake>) -> Result<AwakeStatus, String> {
    if !valid(minutes) {
        return Err(format!("unsupported duration: {minutes:?}"));
    }
    awake.ask(|r| Cmd::Start(minutes, r))
}

#[tauri::command(async)]
pub fn awake_stop(awake: State<'_, Awake>) -> Result<AwakeStatus, String> {
    awake.ask(Cmd::Stop)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_offered_durations_are_valid() {
        assert!(valid(None));
        assert!(DURATIONS.iter().all(|&m| valid(Some(m))));
        assert!(!valid(Some(0)));
        assert!(!valid(Some(45)));
        assert!(!valid(Some(u32::MAX)));
    }
}
