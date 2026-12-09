//! Kit: a keyboard launcher for Windows.
//!
//! Layout:
//! - `providers/` result sources behind the [`providers::Provider`] trait
//! - `search`     merges and ranks provider results (with frequency boost)
//! - `files/`     file search: Everything / Spotlight, or Kit's own index
//!   (NTFS MFT + USN journal, folder fallback)
//! - `usage`      launch-frequency store (`usage.json`)
//! - `brightness` monitor brightness: DDC/CI and WMI, on a worker thread
//! - `color`      colour conversion, formats and pick history
//! - `settings`   user settings (`settings.json`)
//! - `launcher`   window show/hide/positioning, hotkey and tray
//! - `dock/`      the search bar docked to file dialogs and Explorer
//! - `win/`       Windows shell glue (launching, Store apps, icons)

mod brightness;
mod color;
mod dock;
mod files;
mod fuzzy;
mod launcher;
mod providers;
mod search;
mod settings;
mod usage;
mod win;

use brightness::{Brightness, MonitorInfo};
use files::backend::FilesBackend;
use files::FileSearch;
use providers::apps::AppsProvider;
use providers::files::FilesProvider;
use providers::{
    brightness::BrightnessProvider, calc::CalcProvider, color::ColorProvider,
    system::SystemProvider, web::WebSearchProvider, Action, Scope,
};
use search::{Engine, ResultItem};
use settings::Settings;
use std::path::PathBuf;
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
    state.engine.search(&query, scope, limit, usage::now())
}

#[tauri::command]
fn run_action(
    id: String,
    action: Action,
    app: AppHandle,
    state: State<'_, AppState>,
) -> Result<(), String> {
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
        Action::IndexDrives => save_drive_index(&state, true),
        Action::PickColor => {
            pick_color(&app);
            Ok(())
        }
        // The UI opens the colour view itself.
        Action::ShowColor { .. } | Action::ShowBrightness => Ok(()),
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

#[tauri::command]
fn set_color_options(
    format: color::Format,
    auto_copy: bool,
    state: State<'_, AppState>,
) -> Result<Settings, String> {
    let mut settings = state.settings.lock().map_err(|e| e.to_string())?;
    settings.color_format = format;
    settings.color_auto_copy = auto_copy;
    settings
        .save(&state.settings_path)
        .map_err(|e| e.to_string())?;
    Ok(settings.clone())
}

#[derive(serde::Serialize)]
struct ShortcutStatus {
    launcher: launcher::Status,
    color: launcher::Status,
}

#[tauri::command]
fn shortcut_status(shortcuts: State<'_, launcher::Shortcuts>) -> ShortcutStatus {
    ShortcutStatus {
        launcher: shortcuts.status(launcher::Slot::Launcher),
        color: shortcuts.status(launcher::Slot::Color),
    }
}

#[tauri::command]
fn set_color_hotkey(
    hotkey: String,
    app: AppHandle,
    state: State<'_, AppState>,
) -> Result<Settings, String> {
    let mut settings = state.settings.lock().map_err(|e| e.to_string())?;
    ensure_distinct(&hotkey, &settings.hotkey)?;
    // Choosing the same keys again retries `RegisterHotKey`.
    launcher::bind(&app, launcher::Slot::Color, &hotkey)?;
    settings.color_hotkey = hotkey;
    settings
        .save(&state.settings_path)
        .map_err(|e| e.to_string())?;
    Ok(settings.clone())
}

fn ensure_distinct(new: &str, other: &str) -> Result<(), String> {
    if Some(launcher::parse_hotkey(new)?) == launcher::parse_hotkey(other).ok() {
        return Err("That shortcut is already used by Kit".into());
    }
    Ok(())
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
fn save_drive_index(state: &AppState, enabled: bool) -> Result<(), String> {
    let mut settings = state.settings.lock().map_err(|e| e.to_string())?;
    settings.full_drive_index = enabled;
    settings
        .save(&state.settings_path)
        .map_err(|e| e.to_string())?;
    state.files.set_full_drive_index(enabled);
    Ok(())
}

#[tauri::command]
fn set_files_backend(
    backend: FilesBackend,
    state: State<'_, AppState>,
) -> Result<Settings, String> {
    let mut settings = state.settings.lock().map_err(|e| e.to_string())?;
    settings.files_backend = backend;
    settings
        .save(&state.settings_path)
        .map_err(|e| e.to_string())?;
    state.files.set_backend(backend, settings.full_drive_index);
    Ok(settings.clone())
}

#[tauri::command]
fn set_drive_index(enabled: bool, state: State<'_, AppState>) -> Result<Settings, String> {
    save_drive_index(&state, enabled)?;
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

/// Debug builds only: `KIT_DEV_FILES=<folder>` indexes just that folder, with
/// its own caches, no usage history and no drive indexing, so screenshots show
/// sample data instead of personal files.
fn demo_folder() -> Option<PathBuf> {
    cfg!(debug_assertions)
        .then(|| std::env::var_os("KIT_DEV_FILES").map(PathBuf::from))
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

/// Registers the new hotkey (keeping the old one if it fails) and saves it.
#[tauri::command]
fn set_hotkey(
    hotkey: String,
    app: AppHandle,
    state: State<'_, AppState>,
) -> Result<Settings, String> {
    let mut settings = state.settings.lock().map_err(|e| e.to_string())?;
    ensure_distinct(&hotkey, &settings.color_hotkey)?;
    launcher::bind(&app, launcher::Slot::Launcher, &hotkey)?;
    settings.hotkey = hotkey;
    settings
        .save(&state.settings_path)
        .map_err(|e| e.to_string())?;
    Ok(settings.clone())
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        // Must be first: a second launch only brings up the running Kit.
        .plugin(tauri_plugin_single_instance::init(|app, _args, _cwd| {
            launcher::show(app);
        }))
        .plugin(launcher::hotkey_plugin())
        .plugin(tauri_plugin_clipboard_manager::init())
        .setup(|app| {
            let app_data = app.path().app_data_dir()?;
            let config_dir = app.path().app_config_dir()?;
            let cache_dir = app.path().app_cache_dir()?;

            let demo = demo_folder();
            let data_dir = demo.clone().unwrap_or(app_data);
            // Demo runs leave the real settings and histories alone.
            let settings_path = settings::path_in(demo.clone().unwrap_or(config_dir));
            let settings = Settings::load(&settings_path);

            let apps = AppsProvider::new(cache_dir.join("icons"));
            apps.reindex();
            let files = match &demo {
                // Sample data only, so never the system engine.
                Some(dir) => FileSearch::start(
                    vec![dir.join("files")],
                    dir.join("files-index.bin"),
                    false,
                    FilesBackend::Kit,
                ),
                None => FileSearch::start(
                    user_folders(app),
                    app.path().app_local_data_dir()?.join("files-index.bin"),
                    settings.full_drive_index,
                    settings.files_backend,
                ),
            };
            let engine = Engine::new(
                vec![
                    Box::new(CalcProvider),
                    Box::new(apps.clone()),
                    Box::new(SystemProvider),
                    Box::new(BrightnessProvider),
                    Box::new(ColorProvider),
                    Box::new(FilesProvider(files.clone())),
                    Box::new(WebSearchProvider),
                ],
                usage::UsageStore::load(data_dir.join("usage.json")),
            );

            // A Kit killed while picking leaves the crosshair behind.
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
            });
            launcher::setup_window(app.handle());
            let dock_settings = app
                .state::<AppState>()
                .settings
                .lock()
                .map(|s| s.clone())
                .unwrap_or_default();
            dock::setup(app.handle(), &dock_settings, &data_dir)?;
            launcher::setup_tray(app.handle())?;
            // Debug builds only: show at startup and stay open, so the window
            // can be checked without sending keystrokes.
            if launcher::pinned() {
                launcher::show(app.handle());
            }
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
            color_info,
            color_from_hsl,
            color_history,
            clear_color_history,
            copy_color,
            set_color_options,
            set_color_hotkey,
            shortcut_status,
            dock::dock_search,
            dock::dock_list,
            dock::dock_toggle_favourite,
            dock::dock_is_favourite,
            dock::dock_open,
            dock::dock_release,
            dock::dock_fit,
            dock::dock_target,
            dock::dock_open_kit,
            dock::set_dock_options
        ])
        .build(tauri::generate_context!())
        .expect("error while running Kit")
        .run(|_, event| {
            if let tauri::RunEvent::Exit = event {
                win::keyhook::shutdown();
                win::picker::shutdown();
            }
        });
}
