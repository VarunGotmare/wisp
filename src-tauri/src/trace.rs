//! A lightweight timing trace for how fast each surface opens. Off unless the
//! environment variable `WISP_TRACE=1` is set (in a release build the first
//! instance must also be started with `--trace`, so a stray variable in someone's
//! environment cannot make an installed Wisp write logs); then every surface logs the time
//! from its trigger (hotkey, window event, tray click) to each later step
//! (window shown, page got the event, first frame painted, input focused) to
//! `%TEMP%\wisp-trace.log` (or `WISP_TRACE_FILE`) and to stderr.
//!
//! Off, every call is one relaxed atomic load.

use std::collections::HashMap;
use std::io::Write;
use std::sync::atomic::{AtomicU8, Ordering};
use std::sync::{Mutex, OnceLock};
use std::time::Instant;

static STATE: AtomicU8 = AtomicU8::new(0);
/// Per surface: when its trigger happened and which steps were logged since.
type Origins = HashMap<&'static str, (Instant, Vec<String>)>;
static ORIGINS: OnceLock<Mutex<Origins>> = OnceLock::new();

pub fn enabled() -> bool {
    match STATE.load(Ordering::Relaxed) {
        0 => {
            let var = crate::env::var_os("WISP_TRACE").is_some_and(|v| v != "0" && !v.is_empty());
            let on = var && (cfg!(debug_assertions) || std::env::args().any(|a| a == "--trace"));
            STATE.store(if on { 2 } else { 1 }, Ordering::Relaxed);
            on
        }
        s => s == 2,
    }
}

fn write(line: &str) {
    eprintln!("{line}");
    let path = crate::env::var_os("WISP_TRACE_FILE")
        .map(std::path::PathBuf::from)
        .unwrap_or_else(|| std::env::temp_dir().join("wisp-trace.log"));
    if let Ok(mut file) = std::fs::OpenOptions::new().create(true).append(true).open(path) {
        let _ = writeln!(file, "{line}");
    }
}

/// Starts the clock for `surface` (its trigger just happened).
pub fn begin(surface: &'static str, trigger: &str) {
    begin_ago(surface, trigger, 0);
}

/// Like [`begin`] for a trigger Windows stamped `ago_ms` before Wisp heard of it
/// (window events carry the time they were raised).
pub fn begin_ago(surface: &'static str, trigger: &str, ago_ms: u64) {
    if !enabled() {
        return;
    }
    let origin = Instant::now()
        .checked_sub(std::time::Duration::from_millis(ago_ms))
        .unwrap_or_else(Instant::now);
    let origins = ORIGINS.get_or_init(Default::default);
    if let Ok(mut map) = origins.lock() {
        map.insert(surface, (origin, Vec::new()));
    }
    write(&format!("{surface}\t{:.2}\ttrigger:{trigger}", ago_ms as f64));
}

/// Logs how long after the trigger `label` happened.
pub fn mark(surface: &'static str, label: &str) {
    if !enabled() {
        return;
    }
    let ms = ORIGINS
        .get()
        .and_then(|o| o.lock().ok())
        .and_then(|map| map.get(surface).map(|(t, _)| t.elapsed().as_secs_f64() * 1000.0));
    if let Some(ms) = ms {
        write(&format!("{surface}\t{ms:.2}\t{label}"));
    }
}

/// [`mark`], but only the first time since the trigger (a bar that is placed
/// again after every move would otherwise log each one).
pub fn mark_once(surface: &'static str, label: &str) {
    if !enabled() {
        return;
    }
    let first = ORIGINS
        .get()
        .and_then(|o| o.lock().ok())
        .is_some_and(|mut map| match map.get_mut(surface) {
            Some((_, seen)) if !seen.iter().any(|l| l == label) => {
                seen.push(label.to_string());
                true
            }
            _ => false,
        });
    if first {
        mark(surface, label);
    }
}

/// Whether the pages should report their own steps.
#[tauri::command]
pub fn trace_enabled() -> bool {
    enabled()
}

/// Longest label a page may log (a webview is not trusted with the log's size).
const MAX_LABEL: usize = 120;

/// A step the page saw (event received, painted, focused).
#[tauri::command]
pub fn trace_mark(surface: String, label: String) {
    if !enabled() {
        return;
    }
    // Printable ASCII only, so a label cannot forge extra log lines.
    let label: String = label
        .chars()
        .take(MAX_LABEL)
        .map(|c| if c.is_ascii_graphic() || c == ' ' { c } else { '?' })
        .collect();
    let surface = match surface.as_str() {
        "startup" => "startup",
        "launcher" => "launcher",
        "dock" => "dock",
        "dock-focus" => "dock-focus",
        "flyout" => "flyout",
        "settings" => "settings",
        _ => return,
    };
    mark(surface, &label);
}
