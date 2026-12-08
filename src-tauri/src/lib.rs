//! Kit: a keyboard launcher for Windows.
//!
//! Layout:
//! - `providers/` result sources behind the [`providers::Provider`] trait
//! - `search`     merges and ranks provider results (with frequency boost)
//! - `files/`     file search: Everything / Spotlight, or Kit's own index
//!   (NTFS MFT + USN journal, folder fallback)
//! - `usage`      launch-frequency store (`usage.json`)
//! - `settings`   user settings (`settings.json`)
//! - `launcher`   window show/hide/positioning, hotkey and tray
//! - `win/`       Windows shell glue (launching, Store apps, icons)

mod files;
mod fuzzy;
mod launcher;
mod providers;
mod search;
mod settings;
mod usage;
mod win;

use files::backend::FilesBackend;
use files::FileSearch;
use providers::apps::AppsProvider;
use providers::files::FilesProvider;
use providers::{
    calc::CalcProvider, system::SystemProvider, web::WebSearchProvider, Action, Scope,
};
use search::{Engine, ResultItem};
use settings::Settings;
use std::path::PathBuf;
use std::sync::Mutex;
use tauri::{AppHandle, Manager, State};
use tauri_plugin_clipboard_manager::ClipboardExt;

pub struct AppState {
    engine: Engine,
    apps: AppsProvider,
    files: FileSearch,
    settings: Mutex<Settings>,
    settings_path: PathBuf,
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
    };
    if result.is_ok() {
        state.engine.record_launch(&id, usage::now());
    }
    result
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
    launcher::replace_hotkey(&app, &settings.hotkey, &hotkey)?;
    settings.hotkey = hotkey;
    settings
        .save(&state.settings_path)
        .map_err(|e| e.to_string())?;
    Ok(settings.clone())
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        .plugin(launcher::hotkey_plugin())
        .plugin(tauri_plugin_clipboard_manager::init())
        .setup(|app| {
            let data_dir = app.path().app_data_dir()?;
            let config_dir = app.path().app_config_dir()?;
            let cache_dir = app.path().app_cache_dir()?;

            let settings_path = settings::path_in(config_dir);
            let settings = Settings::load(&settings_path);

            let apps = AppsProvider::new(cache_dir.join("icons"));
            apps.reindex();
            let demo = demo_folder();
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
                    Box::new(FilesProvider(files.clone())),
                    Box::new(WebSearchProvider),
                ],
                usage::UsageStore::load(demo.unwrap_or(data_dir).join("usage.json")),
            );

            if let Err(e) = launcher::register_hotkey(app.handle(), &settings.hotkey) {
                log::error!("hotkey {}: {e}; falling back to default", settings.hotkey);
                let _ = launcher::register_hotkey(app.handle(), settings::DEFAULT_HOTKEY);
            }
            app.manage(AppState {
                engine,
                apps,
                files,
                settings: Mutex::new(settings),
                settings_path,
            });
            launcher::setup_window(app.handle());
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
            get_settings,
            set_hotkey,
            set_drive_index,
            set_files_backend,
            index_status
        ])
        .run(tauri::generate_context!())
        .expect("error while running Kit");
}
