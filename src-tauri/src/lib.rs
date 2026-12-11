//! Wisp: a keyboard launcher for Windows.
//!
//! Layout:
//! - `providers/` result sources behind the [`providers::Provider`] trait
//! - `search`     merges and ranks provider results (with frequency boost)
//! - `files/`     file search: Everything / Spotlight, or Wisp's own index
//!   (NTFS MFT + USN journal, folder fallback)
//! - `usage`      launch-frequency store (`usage.json`)
//! - `brightness` monitor brightness: DDC/CI and WMI, on a worker thread
//! - `color`      colour conversion, formats and pick history
//! - `settings`   user settings (`settings.json`)
//! - `launcher`   window show/hide/positioning, hotkey and tray
//! - `flyout`     the tray flyout window; `settings_win` the Settings window
//! - `dock/`      the search bar docked to file dialogs and Explorer
//! - `win/`       Windows shell glue (launching, Store apps, icons)

mod audio;
mod awake;
mod brightness;
mod color;
mod dock;
mod env;
mod files;
mod flyout;
mod fuzzy;
mod launcher;
mod migrate;
mod power;
mod providers;
mod search;
mod settings;
mod settings_win;
mod trace;
mod updates;
mod usage;
mod win;

use brightness::{Brightness, MonitorInfo};
use files::backend::FilesBackend;
use files::FileSearch;
use providers::apps::AppsProvider;
use providers::files::FilesProvider;
use providers::{
    brightness::BrightnessProvider, calc::CalcProvider, color::ColorProvider,
    settings::SettingsProvider, system::SystemProvider, web::WebSearchProvider, Action, Scope,
};
use search::{Engine, ResultItem};
use launcher::Slot;
use settings::{Accent, Settings, Theme};
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Mutex;
use tauri::{AppHandle, Emitter, Manager, State};
use tauri_plugin_clipboard_manager::ClipboardExt;
use win::picker::Choice;

pub struct AppState {
    engine: Engine,
    apps: AppsProvider,
    files: FileSearch,
    settings: Mutex<Settings>,
    settings_path: PathBuf,
    colors: color::History,
    /// Counts searches; a search that is no longer the latest gives up.
    search_ticket: AtomicU64,
}

// `async` keeps searching off the UI thread.
#[tauri::command(async)]
fn search(query: String, scope: Scope, state: State<'_, AppState>) -> Vec<ResultItem> {
    let limit = state
        .settings
        .lock()
        .map(|s| s.max_results)
        .unwrap_or(8)
        .clamp(1, 20);
    let ticket = state.search_ticket.fetch_add(1, Ordering::SeqCst) + 1;
    let stale = || state.search_ticket.load(Ordering::SeqCst) != ticket;
    let items = state
        .engine
        .search_unless(&query, scope, limit, usage::now(), &stale);
    // Only the latest search says what can be run.
    if !stale() {
        state.engine.offer(&items);
    }
    items
}

/// Runs an action of a result the latest search returned. The webview names
/// the result and the action; anything else is refused, so a compromised page
/// cannot launch arbitrary targets.
#[tauri::command]
fn run_action(
    id: String,
    action: Action,
    app: AppHandle,
    state: State<'_, AppState>,
) -> Result<(), String> {
    if !state.engine.is_offered(&id, &action) {
        log::warn!("refused an action that was not offered ({id})");
        return Err("That action is no longer available".into());
    }
    // Hide first so focus returns to the previous window before the target
    // opens (otherwise the launched app can open behind it).
    launcher::hide(&app);
    let result = match action {
        Action::Launch { target } => win::shell::shell_open(&target),
        Action::OpenUrl { url } => win::shell::shell_open(&url),
        Action::Copy { text } => app.clipboard().write_text(text).map_err(|e| e.to_string()),
        Action::System { command } => win::shell::run_system(command),
        Action::Reveal { path } => win::shell::reveal(&path),
        Action::RunAsAdmin { path } => win::shell::run_as_admin(&path),
        Action::IndexDrives => save_drive_index(&app, &state, true),
        Action::PickColor => {
            pick_color(&app);
            Ok(())
        }
        Action::ShowBrightness => {
            flyout::show(&app, None);
            Ok(())
        }
        Action::ShowSettings => {
            settings_win::open(&app, None);
            Ok(())
        }
        // The UI opens the colour view itself.
        Action::ShowColor { .. } => Ok(()),
    };
    if result.is_ok() {
        state.engine.record_launch(&id, usage::now());
    }
    result
}

/// What the colour view receives after a pick.
#[derive(Clone, serde::Serialize)]
#[serde(rename_all = "camelCase")]
struct Picked {
    hex: String,
    /// The text put on the clipboard, when auto-copy is on.
    copied: Option<String>,
}

/// Opens the screen colour picker. A picked colour is remembered; then a
/// middle click (Space, Ctrl+C) copies it and shows a toast, while a left click
/// (Enter) copies it if wanted and shows it in the launcher.
pub fn pick_color(app: &AppHandle) {
    launcher::hide(app);
    flyout::hide(app);
    let app = app.clone();
    std::thread::spawn(move || {
        let state = app.state::<AppState>();
        let (format, auto_copy) = state
            .settings
            .lock()
            .map(|s| (s.color_format, s.color_auto_copy))
            .unwrap_or_default();
        let Some((rgb, choice)) = win::picker::pick(format) else {
            return;
        };
        state.colors.add(rgb);
        let copy_only = choice == Choice::Copy;
        let copied = (copy_only || auto_copy)
            .then(|| rgb.format(format))
            .filter(|text| {
                app.clipboard()
                    .write_text(text.clone())
                    .map_err(|e| log::warn!("clipboard: {e}"))
                    .is_ok()
            });
        if copy_only {
            let message = match copied {
                // CSS and XAML can run long; the toast stays small.
                Some(text) if text.len() <= 40 => format!("Copied {text}"),
                Some(_) => format!("Copied {}", format.label()),
                None => "Could not copy the colour".into(),
            };
            win::picker::toast(&message, rgb);
            return;
        }
        let handle = app.clone();
        let _ = app.run_on_main_thread(move || {
            launcher::show(&handle);
            let picked = Picked {
                hex: rgb.hex(),
                copied,
            };
            let _ = handle.emit_to("main", "launcher://color", picked);
        });
    });
}

#[tauri::command]
fn start_color_pick(app: AppHandle) {
    pick_color(&app);
}

/// Monitors with their cached brightness; answers from the cache, so it only
/// waits for the very first scan. Changes also arrive as `brightness://changed`.
#[tauri::command(async)]
fn brightness_list(brightness: State<'_, Brightness>) -> Vec<MonitorInfo> {
    brightness.list()
}

/// Queues `value` (in the monitor's own `min..=max`); returns at once.
#[tauri::command]
fn brightness_set(id: String, value: u32, brightness: State<'_, Brightness>) -> Result<(), String> {
    brightness.set(&id, value)
}

/// Sets every supported monitor to `value` percent of its own range.
#[tauri::command]
fn brightness_set_all(value: u32, brightness: State<'_, Brightness>) {
    brightness.set_all(value);
}

/// HDR state of each monitor that supports it, by brightness monitor id.
#[tauri::command(async)]
fn hdr_list(brightness: State<'_, Brightness>) -> Vec<brightness::hdr::HdrInfo> {
    let ids: Vec<String> = brightness.list().into_iter().map(|m| m.id).collect();
    brightness::hdr::list(&ids)
}

/// Turns HDR on or off on the display of brightness monitor `id`.
#[tauri::command(async)]
fn hdr_set(id: String, on: bool) -> Result<(), String> {
    brightness::hdr::set(&id, on)
}

#[tauri::command]
fn color_info(input: String) -> Option<color::Info> {
    color::parse(&input).map(color::info)
}

#[tauri::command]
fn color_from_hsl(h: f64, s: f64, l: f64) -> color::Info {
    color::info_from_hsl(h, s, l)
}

#[tauri::command]
fn color_history(state: State<'_, AppState>) -> Vec<String> {
    state.colors.list()
}

#[tauri::command]
fn clear_color_history(state: State<'_, AppState>) -> Vec<String> {
    state.colors.clear()
}

/// Copies one format of a colour, remembers the colour and hides the launcher.
#[tauri::command]
fn copy_color(
    hex: String,
    format: color::Format,
    app: AppHandle,
    state: State<'_, AppState>,
) -> Result<(), String> {
    let rgb = color::parse(&hex).ok_or("Not a colour")?;
    app.clipboard()
        .write_text(rgb.format(format))
        .map_err(|e| e.to_string())?;
    state.colors.add(rgb);
    launcher::hide(&app);
    Ok(())
}

/// Saves the settings and tells every window (they apply changes live).
fn commit(app: &AppHandle, state: &AppState, settings: &Settings) -> Result<(), String> {
    settings
        .save(&state.settings_path)
        .map_err(|e| e.to_string())?;
    let _ = app.emit("settings://changed", settings);
    Ok(())
}

#[tauri::command]
fn set_color_options(
    format: color::Format,
    auto_copy: bool,
    app: AppHandle,
    state: State<'_, AppState>,
) -> Result<Settings, String> {
    let mut settings = state.settings.lock().map_err(|e| e.to_string())?;
    settings.color_format = format;
    settings.color_auto_copy = auto_copy;
    commit(&app, &state, &settings)?;
    Ok(settings.clone())
}

#[tauri::command]
fn set_appearance(
    theme: Theme,
    accent: Accent,
    app: AppHandle,
    state: State<'_, AppState>,
) -> Result<Settings, String> {
    let mut settings = state.settings.lock().map_err(|e| e.to_string())?;
    settings.theme = theme;
    settings.accent = accent;
    commit(&app, &state, &settings)?;
    Ok(settings.clone())
}

#[tauri::command]
fn set_brightness_options(
    linked: bool,
    step: u32,
    app: AppHandle,
    state: State<'_, AppState>,
) -> Result<Settings, String> {
    let mut settings = state.settings.lock().map_err(|e| e.to_string())?;
    settings.brightness_linked = linked;
    settings.brightness_step = step.clamp(1, 50);
    commit(&app, &state, &settings)?;
    Ok(settings.clone())
}

/// Settings > About: look for updates on startup and every 6 hours.
#[tauri::command]
fn set_auto_update(
    enabled: bool,
    app: AppHandle,
    state: State<'_, AppState>,
) -> Result<Settings, String> {
    let mut settings = state.settings.lock().map_err(|e| e.to_string())?;
    settings.auto_update = enabled;
    commit(&app, &state, &settings)?;
    Ok(settings.clone())
}

/// Folders (or `**\name` patterns) kept out of file results.
#[tauri::command]
fn set_excluded_folders(
    folders: Vec<String>,
    app: AppHandle,
    state: State<'_, AppState>,
) -> Result<Settings, String> {
    let mut seen = std::collections::HashSet::new();
    let folders: Vec<String> = folders
        .into_iter()
        .map(|f| f.trim().to_string())
        .filter(|f| !f.is_empty() && seen.insert(f.to_lowercase()))
        .collect();
    let mut settings = state.settings.lock().map_err(|e| e.to_string())?;
    state.files.set_excluded(folders.clone());
    settings.excluded_folders = folders;
    commit(&app, &state, &settings)?;
    Ok(settings.clone())
}

#[tauri::command]
fn autostart_enabled() -> bool {
    win::autostart::is_enabled()
}

#[tauri::command]
fn set_autostart(enabled: bool) -> Result<bool, String> {
    win::autostart::set(enabled)?;
    Ok(win::autostart::is_enabled())
}

#[derive(serde::Serialize)]
#[serde(rename_all = "camelCase")]
struct ShortcutStatus {
    launcher: launcher::Status,
    color: launcher::Status,
    brightness_up: launcher::Status,
    brightness_down: launcher::Status,
}

#[tauri::command]
fn shortcut_status(shortcuts: State<'_, launcher::Shortcuts>) -> ShortcutStatus {
    ShortcutStatus {
        launcher: shortcuts.status(launcher::Slot::Launcher),
        color: shortcuts.status(launcher::Slot::Color),
        brightness_up: shortcuts.status(launcher::Slot::BrightnessUp),
        brightness_down: shortcuts.status(launcher::Slot::BrightnessDown),
    }
}

fn slot_hotkey(settings: &Settings, slot: Slot) -> &str {
    match slot {
        Slot::Launcher => &settings.hotkey,
        Slot::Color => &settings.color_hotkey,
        Slot::BrightnessUp => &settings.brightness_up_hotkey,
        Slot::BrightnessDown => &settings.brightness_down_hotkey,
    }
}

fn slot_hotkey_mut(settings: &mut Settings, slot: Slot) -> &mut String {
    match slot {
        Slot::Launcher => &mut settings.hotkey,
        Slot::Color => &mut settings.color_hotkey,
        Slot::BrightnessUp => &mut settings.brightness_up_hotkey,
        Slot::BrightnessDown => &mut settings.brightness_down_hotkey,
    }
}

/// Fails when another Wisp shortcut already uses these keys.
fn ensure_distinct(settings: &Settings, slot: Slot, new: &str) -> Result<(), String> {
    let new = launcher::parse_hotkey(new)?;
    let clash = Slot::ALL
        .into_iter()
        .filter(|&other| other != slot)
        .map(|other| slot_hotkey(settings, other))
        .any(|other| !other.is_empty() && launcher::parse_hotkey(other).ok() == Some(new));
    if clash {
        return Err("That shortcut is already used by Wisp".into());
    }
    Ok(())
}

/// Registers the new shortcut (keeping the old one if it fails) and saves it.
/// Empty turns a brightness shortcut off.
fn rebind(
    app: &AppHandle,
    state: &AppState,
    slot: Slot,
    hotkey: String,
) -> Result<Settings, String> {
    let mut settings = state.settings.lock().map_err(|e| e.to_string())?;
    if hotkey.trim().is_empty() {
        if matches!(slot, Slot::Launcher | Slot::Color) {
            return Err("This shortcut cannot be empty".into());
        }
        launcher::unbind(app, slot);
    } else {
        ensure_distinct(&settings, slot, &hotkey)?;
        // Choosing the same keys again retries `RegisterHotKey`.
        launcher::bind(app, slot, &hotkey)?;
    }
    *slot_hotkey_mut(&mut settings, slot) = hotkey.trim().to_string();
    commit(app, state, &settings)?;
    Ok(settings.clone())
}

#[tauri::command]
fn set_color_hotkey(
    hotkey: String,
    app: AppHandle,
    state: State<'_, AppState>,
) -> Result<Settings, String> {
    rebind(&app, &state, Slot::Color, hotkey)
}

#[tauri::command]
fn set_brightness_hotkey(
    up: bool,
    hotkey: String,
    app: AppHandle,
    state: State<'_, AppState>,
) -> Result<Settings, String> {
    let slot = if up { Slot::BrightnessUp } else { Slot::BrightnessDown };
    rebind(&app, &state, slot, hotkey)
}

/// Raises (`1`) or lowers (`-1`) every monitor by the configured step.
pub fn step_brightness(app: &AppHandle, direction: i32) {
    let step = app
        .try_state::<AppState>()
        .and_then(|s| s.settings.lock().ok().map(|s| s.brightness_step))
        .unwrap_or(settings::DEFAULT_BRIGHTNESS_STEP)
        .clamp(1, 50) as i32;
    if let Some(brightness) = app.try_state::<Brightness>() {
        brightness.adjust_all(direction * step);
    }
}

/// Drags a result into another app; hides the launcher once it is dropped.
#[tauri::command]
async fn start_drag(
    id: String,
    target: String,
    app: AppHandle,
    state: State<'_, AppState>,
) -> Result<bool, String> {
    let is_app = id.starts_with("app:");
    let (send, receive) = std::sync::mpsc::channel();
    let handle = app.clone();
    // OLE needs the thread that owns the window.
    app.run_on_main_thread(move || {
        let result = win::dragout::start(&target, is_app);
        match result {
            Ok(true) => launcher::hide(&handle),
            // Cancelled: take the keyboard back.
            _ => launcher::refocus(&handle),
        }
        let _ = send.send(result);
    })
    .map_err(|e| e.to_string())?;
    let dropped = receive.recv().map_err(|e| e.to_string())??;
    if dropped {
        state.engine.record_launch(&id, usage::now());
    }
    Ok(dropped)
}

/// Saves the choice and starts or stops the elevated indexer.
fn save_drive_index(app: &AppHandle, state: &AppState, enabled: bool) -> Result<(), String> {
    let mut settings = state.settings.lock().map_err(|e| e.to_string())?;
    settings.full_drive_index = enabled;
    commit(app, state, &settings)?;
    state.files.set_full_drive_index(enabled);
    Ok(())
}

#[tauri::command]
fn set_files_backend(
    backend: FilesBackend,
    app: AppHandle,
    state: State<'_, AppState>,
) -> Result<Settings, String> {
    let mut settings = state.settings.lock().map_err(|e| e.to_string())?;
    settings.files_backend = backend;
    commit(&app, &state, &settings)?;
    state.files.set_backend(backend, settings.full_drive_index);
    Ok(settings.clone())
}

#[tauri::command]
fn set_drive_index(
    enabled: bool,
    app: AppHandle,
    state: State<'_, AppState>,
) -> Result<Settings, String> {
    save_drive_index(&app, &state, enabled)?;
    Ok(get_settings(state))
}

#[tauri::command(async)]
fn index_status(state: State<'_, AppState>) -> files::Status {
    state.files.status()
}

/// Folders searched without admin rights.
fn user_folders(app: &tauri::App) -> Vec<PathBuf> {
    let paths = app.path();
    [
        paths.desktop_dir(),
        paths.document_dir(),
        paths.download_dir(),
        paths.picture_dir(),
        paths.video_dir(),
        paths.audio_dir(),
    ]
    .into_iter()
    .filter_map(Result::ok)
    .chain(std::env::var_os("OneDrive").map(PathBuf::from))
    .collect()
}

/// Debug builds only: `WISP_DEV_FILES=<folder>` indexes just that folder, with
/// its own caches, no usage history and no drive indexing, so screenshots show
/// sample data instead of personal files.
fn demo_folder() -> Option<PathBuf> {
    cfg!(debug_assertions)
        .then(|| crate::env::var_os("WISP_DEV_FILES").map(PathBuf::from))
        .flatten()
}

/// The `--indexer` mode of the executable (runs elevated, no UI).
pub fn run_indexer(user_sid: &str) -> i32 {
    #[cfg(windows)]
    return files::helper::run(user_sid);
    #[cfg(not(windows))]
    {
        let _ = user_sid;
        1
    }
}

#[derive(serde::Serialize)]
#[serde(rename_all = "camelCase")]
struct Look {
    glass: bool,
    rounded_backdrop: bool,
}

#[tauri::command]
fn appearance() -> Look {
    Look {
        glass: win::appearance::glass_enabled(),
        rounded_backdrop: win::appearance::rounded_backdrop(),
    }
}

#[tauri::command]
fn fit_window(height: f64, app: AppHandle) {
    launcher::fit(&app, height);
}

#[tauri::command]
fn focus_launcher(app: AppHandle) {
    launcher::refocus(&app);
}

#[tauri::command]
fn hide_launcher(app: AppHandle) {
    launcher::hide(&app);
}

#[tauri::command]
fn get_settings(state: State<'_, AppState>) -> Settings {
    state.settings.lock().map(|s| s.clone()).unwrap_or_default()
}

#[tauri::command]
fn set_hotkey(
    hotkey: String,
    app: AppHandle,
    state: State<'_, AppState>,
) -> Result<Settings, String> {
    rebind(&app, &state, Slot::Launcher, hotkey)
}

/// Every option back to its default. The launch-at-sign-in choice and the
/// recent picks are left as they are.
#[tauri::command(async)]
fn reset_settings(app: AppHandle, state: State<'_, AppState>) -> Result<Settings, String> {
    let defaults = Settings::default();
    let mut problems = Vec::new();
    {
        let mut settings = state.settings.lock().map_err(|e| e.to_string())?;
        *settings = defaults.clone();
    }
    for slot in Slot::ALL {
        let keys = slot_hotkey(&defaults, slot);
        if let Err(e) = launcher::bind(&app, slot, keys) {
            problems.push(e);
        }
    }
    state.files.set_backend(defaults.files_backend, defaults.full_drive_index);
    state.files.set_excluded(Vec::new());
    dock::apply_options(&defaults);
    commit(&app, &state, &defaults)?;
    if problems.is_empty() {
        Ok(defaults)
    } else {
        Err(problems.join("; "))
    }
}

/// Opens the launcher from the flyout.
#[tauri::command]
fn open_launcher(app: AppHandle) {
    flyout::hide(&app);
    launcher::show(&app);
}

#[tauri::command]
fn quit_app(app: AppHandle) {
    app.exit(0);
}

/// Copies a recent pick in the default format; the history keeps its order.
#[tauri::command]
fn copy_color_text(
    hex: String,
    app: AppHandle,
    state: State<'_, AppState>,
) -> Result<String, String> {
    let rgb = color::parse(&hex).ok_or("Not a colour")?;
    let format = state.settings.lock().map(|s| s.color_format).unwrap_or_default();
    let text = rgb.format(format);
    app.clipboard()
        .write_text(text.clone())
        .map_err(|e| e.to_string())?;
    Ok(text)
}

#[tauri::command]
fn copy_text(text: String, app: AppHandle) -> Result<(), String> {
    app.clipboard().write_text(text).map_err(|e| e.to_string())
}

const REPOSITORY: &str = "https://github.com/VarunGotmare/wisp";

#[tauri::command]
fn open_repository() -> Result<(), String> {
    win::shell::shell_open(REPOSITORY)
}

/// Settings' "Get Everything" link. Its own command so that window never needs
/// the general-purpose `run_action`.
#[tauri::command]
fn open_everything_site() -> Result<(), String> {
    win::shell::shell_open("https://www.voidtools.com/")
}

#[derive(serde::Serialize)]
#[serde(rename_all = "camelCase")]
struct AppInfo {
    version: String,
    install_dir: String,
}

#[tauri::command]
fn app_info(app: AppHandle) -> AppInfo {
    AppInfo {
        version: app.package_info().version.to_string(),
        install_dir: std::env::current_exe()
            .ok()
            .and_then(|exe| exe.parent().map(|p| p.display().to_string()))
            .unwrap_or_default(),
    }
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    trace::begin("startup", "run()");
    tauri::Builder::default()
        // Must be first: a second launch only brings up the running Wisp.
        .plugin(tauri_plugin_single_instance::init(|app, args, _cwd| {
            // `wisp.exe --flyout` / `--settings` open those surfaces in the
            // running Wisp (also how the timing runs are driven).
            if args.iter().any(|a| a == "--flyout") {
                trace::begin("flyout", "command-line");
                flyout::show(app, None);
            } else if args.iter().any(|a| a == "--settings") {
                settings_win::open(app, None);
            } else {
                trace::begin("launcher", "command-line");
                launcher::show(app);
            }
        }))
        .plugin(launcher::hotkey_plugin())
        .plugin(tauri_plugin_clipboard_manager::init())
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_updater::Builder::new().build())
        .plugin(tauri_plugin_process::init())
        .setup(|app| {
            let app_data = app.path().app_data_dir()?;
            let config_dir = app.path().app_config_dir()?;
            let cache_dir = app.path().app_cache_dir()?;

            let demo = demo_folder();
            // First run after the rename from Kit: bring the old data across.
            // Demo runs keep to their own folder.
            if demo.is_none() {
                migrate::migrate_dir(&app_data);
                migrate::migrate_dir(&config_dir);
                // Debug builds leave the Run key alone: the exe would be a dev copy.
                if !cfg!(debug_assertions) || env::var_os("WISP_DEV_MIGRATE_AUTOSTART").is_some() {
                    win::autostart::migrate_legacy();
                }
            }
            let data_dir = demo.clone().unwrap_or(app_data);
            // Demo runs leave the real settings and histories alone.
            let settings_path = settings::path_in(demo.clone().unwrap_or(config_dir));
            let settings = Settings::load(&settings_path);

            trace::mark("startup", "settings loaded");
            let apps = AppsProvider::new(cache_dir.join("icons"));
            apps.reindex();
            trace::mark("startup", "apps indexing started");
            let files = match &demo {
                // Sample data only, so never the system engine.
                Some(dir) => FileSearch::start(
                    vec![dir.join("files")],
                    dir.join("files-index.bin"),
                    false,
                    FilesBackend::Wisp,
                ),
                None => FileSearch::start(
                    user_folders(app),
                    app.path().app_local_data_dir()?.join("files-index.bin"),
                    settings.full_drive_index,
                    settings.files_backend,
                ),
            };
            trace::mark("startup", "file search started");
            files.set_excluded(settings.excluded_folders.clone());
            let engine = Engine::new(
                vec![
                    Box::new(CalcProvider),
                    Box::new(apps.clone()),
                    Box::new(SystemProvider),
                    Box::new(SettingsProvider),
                    Box::new(BrightnessProvider),
                    Box::new(ColorProvider),
                    Box::new(FilesProvider(files.clone())),
                    Box::new(WebSearchProvider),
                ],
                usage::UsageStore::load(data_dir.join("usage.json")),
            );

            trace::mark("startup", "usage loaded, engine built");
            // A Wisp killed while picking leaves the crosshair behind.
            win::picker::restore_cursor();
            launcher::setup_shortcuts(app.handle());
            let bind = |slot, hotkey: &str| launcher::bind(app.handle(), slot, hotkey);
            if let Err(e) = bind(launcher::Slot::Launcher, &settings.hotkey) {
                log::error!("hotkey {}: {e}; falling back to default", settings.hotkey);
                let _ = bind(launcher::Slot::Launcher, settings::DEFAULT_HOTKEY);
            }
            // Settings shows why; the "Pick colour" command still works.
            if let Err(e) = bind(launcher::Slot::Color, &settings.color_hotkey) {
                log::warn!("colour picker shortcut: {e}");
                eprintln!("colour picker shortcut: {e}");
            }
            // Off when empty; Settings shows why one does not work.
            for slot in [Slot::BrightnessUp, Slot::BrightnessDown] {
                let keys = slot_hotkey(&settings, slot);
                if keys.is_empty() {
                    continue;
                }
                if let Err(e) = bind(slot, keys) {
                    log::warn!("brightness shortcut {keys}: {e}");
                }
            }
            trace::mark("startup", "hotkeys bound");
            let emitter = app.handle().clone();
            app.manage(Brightness::start(move |monitors| {
                let _ = emitter.emit("brightness://changed", monitors);
            }));
            app.manage(AppState {
                colors: color::History::load(data_dir.join("colors.json")),
                engine,
                apps,
                files,
                settings: Mutex::new(settings),
                settings_path,
                search_ticket: AtomicU64::new(0),
            });
            trace::mark("startup", "state ready (index, providers, hotkeys)");
            launcher::setup_window(app.handle());
            trace::mark("startup", "launcher window styled");
            let dock_settings = app
                .state::<AppState>()
                .settings
                .lock()
                .map(|s| s.clone())
                .unwrap_or_default();
            dock::setup(app.handle(), &dock_settings, &data_dir)?;
            flyout::setup(app.handle())?;
            awake::setup(app.handle());
            updates::setup(app.handle());
            {
                let handle = app.handle().clone();
                audio::watch(move || {
                    let _ = handle.emit_to(flyout::LABEL, "audio://changed", ());
                });
            }
            launcher::setup_tray(app.handle())?;
            settings_win::prepare(app.handle());
            // Debug builds only: open Settings at startup (`WISP_DEV_SETTINGS=<section>`).
            if cfg!(debug_assertions) {
                if let Some(section) = crate::env::var_os("WISP_DEV_SETTINGS") {
                    settings_win::open(app.handle(), section.to_str().filter(|s| !s.is_empty()));
                }
            }
            // Debug builds only: show at startup and stay open, so the window
            // can be checked without sending keystrokes.
            if launcher::pinned() {
                launcher::show(app.handle());
            }
            trace::mark("startup", "setup done (hotkey bound, windows created)");
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            search,
            appearance,
            fit_window,
            run_action,
            hide_launcher,
            focus_launcher,
            get_settings,
            set_hotkey,
            set_drive_index,
            set_files_backend,
            index_status,
            start_drag,
            start_color_pick,
            brightness_list,
            brightness_set,
            brightness_set_all,
            hdr_list,
            hdr_set,
            color_info,
            color_from_hsl,
            color_history,
            clear_color_history,
            copy_color,
            set_color_options,
            set_color_hotkey,
            set_brightness_hotkey,
            set_brightness_options,
            set_appearance,
            set_excluded_folders,
            autostart_enabled,
            set_autostart,
            reset_settings,
            open_launcher,
            quit_app,
            copy_color_text,
            copy_text,
            open_repository,
            open_everything_site,
            app_info,
            flyout::flyout_fit,
            flyout::flyout_hide,
            settings_win::open_settings,
            trace::trace_enabled,
            trace::trace_mark,
            shortcut_status,
            dock::dock_search,
            dock::dock_list,
            dock::dock_toggle_favourite,
            dock::dock_is_favourite,
            dock::dock_open,
            dock::dock_release,
            dock::dock_fit,
            dock::dock_target,
            dock::dock_open_wisp,
            dock::set_dock_options,
            awake::awake_status,
            awake::awake_start,
            awake::awake_stop,
            audio::audio_state,
            audio::audio_set_default,
            audio::audio_set_volume,
            audio::audio_set_mute,
            power::power_action,
            updates::update_status,
            updates::update_check,
            set_auto_update
        ])
        .build(tauri::generate_context!())
        .expect("error while running Wisp")
        .run(|app, event| {
            if let tauri::RunEvent::Exit = event {
                awake::shutdown(app);
                audio::shutdown();
                win::keyhook::shutdown();
                win::picker::shutdown();
            }
        });
}
