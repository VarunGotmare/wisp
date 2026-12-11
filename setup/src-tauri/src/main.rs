//! Wisp Setup: a small glass window that installs Wisp for everyone on this
//! PC. It runs as the signed-in user and drives the per-machine NSIS installer
//! (baked in at build time, see build.rs) silently and elevated underneath.

#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod plan;
#[cfg(windows)]
#[allow(dead_code)]
#[path = "../../../src-tauri/src/win/backdrop.rs"]
mod backdrop;
#[cfg(windows)]
mod sys;

use plan::{CopyMeter, Stage};
use serde::Serialize;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Mutex;
use std::time::{Duration, Instant};
use tauri::{Manager, WebviewWindow};

/// The Wisp NSIS installer (empty if the setup was built without one).
static PAYLOAD: &[u8] = include_bytes!(env!("WISP_PAYLOAD"));
const VERSION: &str = env!("CARGO_PKG_VERSION");
/// Wisp's identifier: the name of its data folders.
const APP_ID: &str = "app.wisp.launcher";
const LICENCE_URL: &str = "https://github.com/VarunGotmare/wisp/blob/main/LICENSE";

/// True while the installer (or uninstaller) runs: the window can't close.
static BUSY: AtomicBool = AtomicBool::new(false);
/// The window got its rounded glass backdrop.
static BACKDROP: AtomicBool = AtomicBool::new(false);
static PROGRESS: Mutex<Progress> = Mutex::new(Progress::idle());

#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
struct Progress {
    /// "idle", "running", "done", "failed" or "cancelled" (UAC said no).
    state: &'static str,
    pct: f64,
    step: &'static str,
    error: Option<String>,
}

impl Progress {
    const fn idle() -> Self {
        Self { state: "idle", pct: 0.0, step: "", error: None }
    }
}

fn set_progress(f: impl FnOnce(&mut Progress)) {
    let mut p = PROGRESS.lock().unwrap_or_else(|e| e.into_inner());
    f(&mut p);
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct Installed {
    dir: String,
    version: String,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct Info {
    version: &'static str,
    size_mb: u64,
    default_dir: String,
    installed: Option<Installed>,
    /// "install", or "uninstall" when started with `--uninstall`.
    mode: &'static str,
    hotkey_free: bool,
    has_payload: bool,
    glass: bool,
}

#[tauri::command]
fn info() -> Info {
    let installed = installed();
    let default_dir = installed
        .as_ref()
        .map(|i| i.dir.clone())
        .unwrap_or_else(|| format!("{}\\{}", program_files(), plan::APP_DIR));
    let uninstall = std::env::args().any(|a| a == "--uninstall");
    Info {
        version: VERSION,
        size_mb: (env!("WISP_APP_SIZE").parse::<u64>().unwrap_or(0) + (1 << 19)) >> 20,
        default_dir,
        installed,
        mode: if uninstall { "uninstall" } else { "install" },
        hotkey_free: hotkey_free(),
        has_payload: env!("WISP_PAYLOAD_EMBEDDED") == "true" && !PAYLOAD.is_empty(),
        glass: BACKDROP.load(Ordering::Relaxed) && glass_enabled(),
    }
}

/// The page has drawn: show the window.
#[tauri::command]
fn ready(window: WebviewWindow) {
    let _ = window.show();
    let _ = window.set_focus();
}

#[tauri::command]
fn window_action(window: WebviewWindow, action: String) {
    match action.as_str() {
        "drag" => {
            let _ = window.start_dragging();
        }
        "minimize" => {
            let _ = window.minimize();
        }
        "close" if !BUSY.load(Ordering::SeqCst) => window.app_handle().exit(0),
        _ => {}
    }
}

/// Folder picker; the chosen folder gets `\Wisp` unless it already is one.
#[tauri::command]
async fn pick_folder(app: tauri::AppHandle, current: String) -> Option<String> {
    use tauri_plugin_dialog::DialogExt;
    let start = Path::new(&current).parent().map(Path::to_path_buf);
    let mut dialog = app.dialog().file().set_title("Choose where to install Wisp");
    if let Some(start) = start.filter(|p| p.is_dir()) {
        dialog = dialog.set_directory(start);
    }
    let picked = dialog.blocking_pick_folder()?.into_path().ok()?;
    Some(plan::with_app_dir(&picked))
}

#[tauri::command]
fn check_dir(dir: String) -> Result<String, String> {
    local_dir(&dir)
}

/// `check_dir`, plus: on a fixed local drive.
fn local_dir(dir: &str) -> Result<String, String> {
    let dir = plan::check_dir(dir)?;
    #[cfg(windows)]
    if !sys::is_fixed_drive(&dir[..3]) {
        return Err("Pick a folder on a drive inside this PC.".into());
    }
    // Only inside Program Files: there only admins can change Wisp's files,
    // which later run elevated (the uninstaller, the file indexer).
    let root = format!("{}\\", program_files()).to_ascii_lowercase();
    if !dir.to_ascii_lowercase().starts_with(&root) {
        return Err(format!("Pick a folder inside {}.", program_files()));
    }
    Ok(dir)
}

#[tauri::command]
fn install(dir: String, autostart: bool, desktop: bool) -> Result<(), String> {
    let dir = local_dir(&dir)?;
    if PAYLOAD.is_empty() {
        return Err("This copy of Wisp Setup was built without Wisp inside.".into());
    }
    start(move || run_install(&dir, autostart, desktop))
}

#[tauri::command]
fn uninstall(delete_data: bool) -> Result<(), String> {
    let installed = installed().ok_or("Wisp isn't installed.")?;
    let dir = local_dir(&installed.dir)?;
    start(move || run_uninstall(&dir, delete_data))
}

/// Runs `job` on its own thread; its result ends the progress.
fn start(job: impl FnOnce() -> Result<(), String> + Send + 'static) -> Result<(), String> {
    if BUSY.swap(true, Ordering::SeqCst) {
        return Err("Setup is already running.".into());
    }
    set_progress(|p| *p = Progress { state: "running", ..Progress::idle() });
    std::thread::spawn(move || {
        let result = job();
        set_progress(|p| match result {
            Ok(()) => {
                p.state = "done";
                p.pct = 100.0;
            }
            Err(e) if e == CANCELLED => p.state = "cancelled",
            Err(e) => {
                p.state = "failed";
                p.error = Some(e);
            }
        });
        BUSY.store(false, Ordering::SeqCst);
    });
    Ok(())
}

#[tauri::command]
fn progress() -> Progress {
    PROGRESS.lock().unwrap_or_else(|e| e.into_inner()).clone()
}

/// Starts the installed Wisp as the signed-in user (through Explorer, so
/// never with an admin token), then closes setup.
#[tauri::command]
fn launch(app: tauri::AppHandle) -> Result<(), String> {
    let dir = installed().map(|i| i.dir).ok_or("Wisp isn't installed.")?;
    let exe = Path::new(&local_dir(&dir)?).join("wisp.exe");
    shell_open(exe.as_os_str())?;
    app.exit(0);
    Ok(())
}

#[tauri::command]
fn open_licence() -> Result<(), String> {
    shell_open(LICENCE_URL.as_ref())
}

/// Opens a file or URL through Explorer (the user's own shell).
fn shell_open(target: &std::ffi::OsStr) -> Result<(), String> {
    let windir = std::env::var_os("SystemRoot").unwrap_or_else(|| "C:\\Windows".into());
    std::process::Command::new(Path::new(&windir).join("explorer.exe"))
        .arg(target)
        .spawn()
        .map(|_| ())
        .map_err(|e| format!("Couldn't start it: {e}"))
}

const CANCELLED: &str = "cancelled";

fn run_install(dir: &str, autostart: bool, desktop: bool) -> Result<(), String> {
    let work = TempDir::new()?;
    let installer = work.0.join(format!("Wisp_{VERSION}_x64-setup.exe"));
    std::fs::write(&installer, PAYLOAD).map_err(|e| format!("Couldn't unpack Wisp: {e}"))?;
    // Held open, read-only, until the installer is done: nothing can swap
    // the file between here and the UAC prompt.
    let mut _lock = lock_file(&installer)?;
    // Check what is now locked is still exactly the embedded installer, so a
    // swap between the write and the lock can't reach the UAC prompt.
    {
        use std::io::Read;
        let mut written = Vec::with_capacity(PAYLOAD.len());
        _lock
            .read_to_end(&mut written)
            .map_err(|e| format!("Couldn't unpack Wisp: {e}"))?;
        if written != PAYLOAD {
            return Err("Couldn't unpack Wisp: the installer changed on disk.".into());
        }
    }
    let status = work.0.join("wisp-setup.status");
    let exe = Path::new(dir).join("wisp.exe");
    let payload: u64 = env!("WISP_APP_SIZE").parse().unwrap_or(16 << 20);

    let mut meter = CopyMeter::default();
    let mut ticks = 0u32;
    let mut shown = 0.0f64;
    let code = run_elevated(&installer, &plan::installer_args(&status, desktop, dir), || {
        let stage = plan::stage_of(&std::fs::read_to_string(&status).unwrap_or_default());
        let size = std::fs::metadata(&exe).map(|m| m.len()).unwrap_or(0);
        let copied = meter.observe(size);
        let copied = if stage >= Stage::Copying { copied } else { 0 };
        let (pct, step) = plan::estimate(stage, copied, payload, ticks);
        ticks += 1;
        shown = shown.max(pct);
        set_progress(|p| {
            p.pct = shown;
            p.step = step;
        });
    })?;
    if code != 0 {
        return Err(format!("The installer stopped with code {code}."));
    }
    set_progress(|p| p.step = "Finishing up");
    #[cfg(windows)]
    sys::set_autostart(autostart.then_some(&exe))?;
    #[cfg(not(windows))]
    let _ = autostart;
    Ok(())
}

fn run_uninstall(dir: &str, delete_data: bool) -> Result<(), String> {
    let uninstaller = Path::new(dir).join("uninstall.exe");
    if !uninstaller.is_file() {
        return Err("Wisp's uninstaller is missing.".into());
    }
    let mut ticks = 0u32;
    let creep = |ticks: u32| (4.0 + ticks as f64 * 1.2).min(90.0);
    set_progress(|p| p.step = "Removing Wisp");
    let code = run_elevated(&uninstaller, "/S", || {
        ticks += 1;
        set_progress(|p| p.pct = creep(ticks));
    })?;
    if code != 0 {
        return Err(format!("The uninstaller stopped with code {code}."));
    }
    // The NSIS uninstaller copies itself to %TEMP% and returns at once: wait
    // for Wisp to actually be gone.
    let exe = Path::new(dir).join("wisp.exe");
    let deadline = Instant::now() + Duration::from_secs(120);
    while exe.exists() || installed().is_some() {
        if Instant::now() > deadline {
            return Err("Wisp is taking too long to uninstall.".into());
        }
        std::thread::sleep(Duration::from_millis(200));
        ticks += 1;
        set_progress(|p| p.pct = creep(ticks));
    }
    #[cfg(windows)]
    let _ = sys::set_autostart(None);
    if delete_data {
        set_progress(|p| p.step = "Deleting your data");
        for var in ["APPDATA", "LOCALAPPDATA"] {
            if let Some(base) = std::env::var_os(var).filter(|b| Path::new(b).is_absolute()) {
                let _ = std::fs::remove_dir_all(Path::new(&base).join(APP_ID));
            }
        }
    }
    Ok(())
}

/// Starts `exe` elevated (UAC), calls `tick` every 200ms until it exits and
/// returns its exit code. A "no" at the UAC prompt is `CANCELLED`.
#[cfg(windows)]
fn run_elevated(exe: &Path, args: &str, tick: impl FnMut()) -> Result<u32, String> {
    sys::run_elevated(exe, args, tick).map_err(|e| match e {
        sys::RunError::Cancelled => CANCELLED.to_string(),
        sys::RunError::Other(e) => format!("Couldn't start the installer: {e}"),
    })
}

#[cfg(not(windows))]
fn run_elevated(_: &Path, _: &str, _: impl FnMut()) -> Result<u32, String> {
    Err("Wisp installs on Windows only.".into())
}

fn lock_file(path: &Path) -> Result<std::fs::File, String> {
    let mut open = std::fs::OpenOptions::new();
    open.read(true);
    #[cfg(windows)]
    {
        use std::os::windows::fs::OpenOptionsExt;
        open.share_mode(1); // FILE_SHARE_READ: no writes, renames or deletes
    }
    open.open(path).map_err(|e| format!("Couldn't unpack Wisp: {e}"))
}

/// A fresh, randomly named folder under %TEMP%, deleted when dropped.
struct TempDir(PathBuf);

impl TempDir {
    fn new() -> Result<Self, String> {
        use std::hash::{BuildHasher, Hasher};
        for _ in 0..8 {
            let mut h = std::collections::hash_map::RandomState::new().build_hasher();
            h.write_u128(Instant::now().elapsed().as_nanos());
            h.write_u32(std::process::id());
            let dir = std::env::temp_dir().join(format!("wisp-setup-{:016x}", h.finish()));
            // create_dir (not _all) fails if it is already there.
            if std::fs::create_dir(&dir).is_ok() {
                return Ok(Self(dir));
            }
        }
        Err("Couldn't make a temporary folder.".into())
    }
}

impl Drop for TempDir {
    fn drop(&mut self) {
        // The installer may hold its own file for a moment after it exits.
        for _ in 0..20 {
            if std::fs::remove_dir_all(&self.0).is_ok() || !self.0.exists() {
                return;
            }
            std::thread::sleep(Duration::from_millis(250));
        }
    }
}

fn installed() -> Option<Installed> {
    #[cfg(windows)]
    return sys::installed().map(|(dir, version)| Installed { dir, version });
    #[cfg(not(windows))]
    None
}

fn program_files() -> String {
    #[cfg(windows)]
    if let Some(dir) = sys::program_files() {
        return dir;
    }
    "C:\\Program Files".into()
}

fn hotkey_free() -> bool {
    #[cfg(windows)]
    return sys::alt_space_free();
    #[cfg(not(windows))]
    true
}

fn glass_enabled() -> bool {
    #[cfg(windows)]
    return sys::transparency_on();
    #[cfg(not(windows))]
    false
}

fn main() {
    tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .invoke_handler(tauri::generate_handler![
            info,
            ready,
            window_action,
            pick_folder,
            check_dir,
            install,
            uninstall,
            progress,
            launch,
            open_licence
        ])
        .setup(|app| {
            #[cfg(windows)]
            if let Some(win) = app.get_webview_window("main") {
                BACKDROP.store(sys::setup_frame(&win, glass_enabled()), Ordering::Relaxed);
            }
            #[cfg(not(windows))]
            let _ = app;
            Ok(())
        })
        .on_window_event(|window, event| {
            // Alt+F4 while files are copied does nothing.
            if let tauri::WindowEvent::CloseRequested { api, .. } = event {
                if BUSY.load(Ordering::SeqCst) {
                    api.prevent_close();
                } else {
                    window.app_handle().exit(0);
                }
            }
        })
        .run(tauri::generate_context!())
        .expect("error while running Wisp Setup");
}
