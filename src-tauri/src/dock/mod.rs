//! A small search bar docked to file dialogs and File Explorer windows, like
//! Listary's: type a few letters, pick a folder, and the dialog or Explorer
//! window goes there.
//!
//! - `classify`  which windows get a bar, where it sits, path handling (pure)
//! - `store`     favourite and recent folders (`dock.json`)
//! - `win`       the event-hook thread and the bar window's placement
//! - `nav`       dialog and Explorer navigation (window messages and COM)
//!
//! The bar is one frameless Tauri window (`dock`) that follows the file dialog in
//! front and hides when none is. In File Explorer it only comes up when the
//! activation key is pressed, in the window it was pressed in.

pub mod classify;
#[cfg(windows)]
mod nav;
mod store;
#[cfg(windows)]
mod win;

use crate::providers::{Action, Kind, Scope};
use crate::search::ResultItem;
use crate::settings::Settings;
use crate::AppState;
use std::path::Path;
use std::sync::Mutex;
use tauri::{AppHandle, Manager, State};

pub const LABEL: &str = "dock";
/// Rows in the results list: Ctrl+1 to Ctrl+9.
const ROWS: usize = 9;

pub struct Dock {
    store: store::Store,
    /// The paths of the rows the bar last showed, and whether each is a folder.
    /// The page may only act on these: what it sends back is looked up here
    /// instead of being trusted as a path, and a folder never gets `stat`ed
    /// (on a network share that blocks and signs in to the server).
    offered: Mutex<Vec<(String, bool)>>,
}

impl Dock {
    /// Remembers the rows just sent to the page, replacing the earlier ones.
    fn offer(&self, rows: &[ResultItem]) {
        let paths = rows
            .iter()
            .filter_map(|r| match &r.action {
                Action::Launch { target } => Some((target.clone(), r.kind == Kind::Folder)),
                _ => None,
            })
            .collect();
        *self.offered.lock().unwrap_or_else(|e| e.into_inner()) = paths;
    }

    /// Whether `path` is a folder, if it is one of the rows on offer.
    fn resolve(&self, path: &str) -> Option<bool> {
        self.offered
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .iter()
            .find(|(p, _)| same_path(p, path))
            .map(|(_, is_dir)| *is_dir)
    }
}

/// The folders the user keeps out of file results (Settings > Search).
fn excluded_folders(state: &AppState) -> Vec<String> {
    state
        .settings
        .lock()
        .map(|s| s.excluded_folders.clone())
        .unwrap_or_default()
}

/// Starts the bar: its window is built in the background (so start-up does not
/// wait for another webview) and listening starts once it exists. Call once,
/// from setup.
pub fn setup(app: &AppHandle, settings: &Settings, data_dir: &Path) -> tauri::Result<()> {
    app.manage(Dock {
        store: store::Store::load(data_dir.join("dock.json")),
        offered: Mutex::default(),
    });
    #[cfg(windows)]
    {
        win::set_enabled(
            settings.dialog_bar.enabled,
            settings.explorer_bar.enabled,
            &settings.activation_key,
        );
        let app = app.clone();
        // Building a window from the event loop's own thread can deadlock.
        std::thread::spawn(move || {
            if let Err(e) = build(&app) {
                log::warn!("docked bar: {e}");
            }
        });
    }
    #[cfg(not(windows))]
    let _ = settings;
    Ok(())
}

#[cfg(windows)]
fn build(app: &AppHandle) -> Result<(), String> {
    use tauri::{WebviewUrl, WebviewWindowBuilder};
    let window =
        WebviewWindowBuilder::new(app, LABEL, WebviewUrl::App("index.html?view=dock".into()))
            .title("Wisp bar")
            .inner_size(classify::BAR_WIDTH_CAP, win::BAR_H)
            .decorations(false)
            .transparent(true)
            .shadow(false)
            .resizable(false)
            .skip_taskbar(true)
            .always_on_top(true)
            .visible(false)
            .focused(false)
            .additional_browser_args(crate::win::BROWSER_ARGS)
            .build()
            .map_err(|e| e.to_string())?;
    let styled = window.clone();
    let (done, finished) = std::sync::mpsc::channel();
    app.run_on_main_thread(move || {
        style_window(&styled);
        crate::win::present::no_transitions(&styled);
        styled.on_window_event(|event| {
            // A move to a screen of another scale resizes the window by itself.
            if matches!(event, tauri::WindowEvent::ScaleFactorChanged { .. }) {
                win::refresh_layout();
            }
        });
        let _ = done.send(());
    })
    .map_err(|e| e.to_string())?;
    let _ = finished.recv();
    let hwnd = window.hwnd().map_err(|e| e.to_string())?;
    win::start(app.clone(), hwnd.0 as isize)
}

/// Keeps the bar out of Alt+Tab, gives it the system's rounded corners and
/// the same glass as the launcher.
#[cfg(windows)]
fn style_window(window: &tauri::WebviewWindow) {
    use tauri::window::{Effect, EffectsBuilder};
    use windows::Win32::Foundation::HWND;
    use windows::Win32::Graphics::Dwm::{
        DwmSetWindowAttribute, DWMWA_WINDOW_CORNER_PREFERENCE, DWMWCP_ROUND,
    };
    use windows::Win32::UI::WindowsAndMessaging::{
        GetWindowLongPtrW, SetWindowLongPtrW, GWL_EXSTYLE, WS_EX_TOOLWINDOW,
    };
    let Ok(hwnd) = window.hwnd() else { return };
    let hwnd = HWND(hwnd.0);
    // SAFETY: style changes on our own window.
    unsafe {
        let ex = GetWindowLongPtrW(hwnd, GWL_EXSTYLE);
        SetWindowLongPtrW(hwnd, GWL_EXSTYLE, ex | WS_EX_TOOLWINDOW.0 as isize);
        let corner = DWMWCP_ROUND;
        let _ = DwmSetWindowAttribute(
            hwnd,
            DWMWA_WINDOW_CORNER_PREFERENCE,
            &corner as *const _ as *const _,
            size_of_val(&corner) as u32,
        );
    }
    if crate::win::appearance::glass_enabled() {
        let effects = EffectsBuilder::new().effect(Effect::Acrylic).build();
        if let Err(e) = window.set_effects(effects) {
            log::warn!("bar acrylic: {e}");
        }
    }
}

/// The launcher hotkey while a dialog or Explorer window has the keyboard
/// focuses the docked bar instead of opening the launcher. Returns whether it
/// did.
pub fn focus_for_hotkey() -> bool {
    #[cfg(windows)]
    if win::target_has_focus() {
        win::focus_bar();
        return true;
    }
    false
}

fn folder_item(path: &str, label: &str) -> ResultItem {
    ResultItem {
        id: format!("dock:{label}:{path}"),
        title: classify::folder_title(path),
        subtitle: if label.is_empty() {
            path.to_string()
        } else {
            format!("{label} · {path}")
        },
        kind: Kind::Folder,
        action: Action::Launch {
            target: path.to_string(),
        },
        actions: Vec::new(),
        icon: None,
        confirm: None,
    }
}

fn same_path(a: &str, b: &str) -> bool {
    a.trim_end_matches('\\')
        .eq_ignore_ascii_case(b.trim_end_matches('\\'))
}

/// Folders of the open Explorer windows, the front one first.
#[cfg(windows)]
fn explorer_paths() -> Vec<String> {
    let _com = crate::win::ComGuard::new();
    nav::explorer_folders()
        .into_iter()
        .map(|f| f.path)
        .collect()
}

#[cfg(not(windows))]
fn explorer_paths() -> Vec<String> {
    Vec::new()
}

/// Rows for the bar: Explorer's open folders (Quick Switch) on top, then files
/// and folders from Wisp's file search.
#[tauri::command(async)]
pub fn dock_search(
    query: String,
    state: State<'_, AppState>,
    dock: State<'_, Dock>,
) -> Vec<ResultItem> {
    let query = query.trim();
    let needle = query.to_lowercase();
    let excluded = excluded_folders(&state);
    let mut rows: Vec<ResultItem> = Vec::new();
    for path in explorer_paths() {
        if !crate::files::exclude::is_excluded(&excluded, &path)
            && (needle.is_empty() || path.to_lowercase().contains(&needle))
            && !rows
                .iter()
                .any(|r| matches!(&r.action, Action::Launch { target } if same_path(target, &path)))
        {
            rows.push(folder_item(&path, "Open in Explorer"));
        }
    }
    if !query.is_empty() {
        let found = state
            .engine
            .search(query, Scope::Files, ROWS, crate::usage::now());
        for item in found {
            if !matches!(item.kind, Kind::File | Kind::Folder) {
                continue;
            }
            let Action::Launch { target } = &item.action else {
                continue;
            };
            if rows
                .iter()
                .any(|r| matches!(&r.action, Action::Launch { target: t } if same_path(t, target)))
            {
                continue;
            }
            rows.push(item);
        }
    }
    rows.truncate(ROWS);
    dock.offer(&rows);
    crate::trace::mark("dock-focus", "rows ready (dock_search)");
    rows
}

/// `favourites` or `recent`.
#[tauri::command]
pub fn dock_list(which: String, dock: State<'_, Dock>, state: State<'_, AppState>) -> Vec<ResultItem> {
    let (paths, label) = match which.as_str() {
        "favourites" => (dock.store.favourites(), "Favourite"),
        _ => (dock.store.recent(), "Recent"),
    };
    let excluded = excluded_folders(&state);
    let rows: Vec<ResultItem> = paths
        .iter()
        .filter(|p| !crate::files::exclude::is_excluded(&excluded, p))
        .take(ROWS)
        .map(|p| folder_item(p, label))
        .collect();
    dock.offer(&rows);
    rows
}

/// Stars or unstars a folder (a file counts as its folder). Returns whether it
/// is a favourite now. Only a row the bar showed can be starred.
#[tauri::command(async)]
pub fn dock_toggle_favourite(path: String, dock: State<'_, Dock>, state: State<'_, AppState>) -> bool {
    let Some(is_dir) = dock.resolve(&path) else {
        return dock.store.is_favourite(&path);
    };
    let folder = if is_dir {
        Some(path.clone())
    } else {
        classify::parent_folder(&path)
    };
    match folder {
        Some(f)
            if classify::is_plain_path(&f)
                && !crate::files::exclude::is_excluded(&excluded_folders(&state), &f) =>
        {
            dock.store.toggle_favourite(&f)
        }
        _ => dock.store.is_favourite(&path),
    }
}

#[tauri::command]
pub fn dock_is_favourite(path: String, dock: State<'_, Dock>) -> bool {
    dock.store.is_favourite(&path)
}

/// Sends the window the bar is docked to to `path`, which must be one of the
/// rows the bar showed (the page does not get to name arbitrary paths, `shell:`
/// locations or URLs). Folders are only ever navigated to. `direct`
/// (Shift+Enter) chooses a file at once in an Open dialog; in a Save dialog or
/// folder picker nothing is ever accepted on the user's behalf: the name is
/// typed in and the user presses Enter.
#[tauri::command(async)]
pub fn dock_open(
    path: String,
    direct: bool,
    dock: State<'_, Dock>,
    state: State<'_, AppState>,
) -> Result<(), String> {
    #[cfg(windows)]
    {
        use windows::Win32::Foundation::HWND;
        let mut is_dir = dock
            .resolve(&path)
            .ok_or("that row is no longer in the list")?;
        if !classify::is_plain_path(&path) {
            return Err("not a file or folder path".into());
        }
        if crate::files::exclude::is_excluded(&excluded_folders(&state), &path) {
            return Err("that folder is excluded in Settings".into());
        }
        if !classify::is_unc(&path) && !nav::is_remote_drive(&path) {
            // Local, so cheap to look at: trust the disk over the list.
            is_dir = std::fs::metadata(&path)
                .map_err(|_| "that item no longer exists".to_string())?
                .is_dir();
        }
        let (hwnd, kind) = win::current_target().ok_or("there is no window to send this to")?;
        let top = HWND(hwnd as *mut _);
        let folder = if is_dir {
            Some(path.clone())
        } else {
            classify::parent_folder(&path)
        };
        match kind {
            classify::TargetKind::Dialog if is_dir => {
                nav::dialog_navigate(top, &path)?;
            }
            classify::TargetKind::Dialog if direct => {
                nav::dialog_choose_file(top, &path)?;
            }
            classify::TargetKind::Dialog => {
                let folder = folder.clone().ok_or("not a path")?;
                if nav::dialog_navigate(top, &folder)? {
                    // Let the dialog arrive before naming the file.
                    std::thread::sleep(std::time::Duration::from_millis(350));
                    nav::dialog_fill(top, classify::file_name(&path))?;
                }
            }
            classify::TargetKind::Explorer if is_dir => {
                let _com = crate::win::ComGuard::new();
                nav::explorer_navigate(top, &path)?;
            }
            classify::TargetKind::Explorer if direct => crate::win::shell::reveal(&path)?,
            classify::TargetKind::Explorer => crate::win::shell::shell_open(&path)?,
        }
        if let Some(folder) = folder {
            if !crate::files::exclude::is_excluded(&excluded_folders(&state), &folder) {
                dock.store.touch(&folder);
            }
        }
        win::release();
    }
    #[cfg(not(windows))]
    let _ = (path, direct, dock, state);
    Ok(())
}

/// Esc: hands the keyboard back to the dialog or Explorer window.
#[tauri::command]
pub fn dock_release() {
    #[cfg(windows)]
    win::release();
}

/// The page reports the height of its card (list included, logical px).
#[tauri::command]
pub fn dock_fit(height: f64) {
    #[cfg(windows)]
    win::set_height(height);
    #[cfg(not(windows))]
    let _ = height;
}

/// What the bar is docked to, if anything (the page asks after it loads).
#[tauri::command]
pub fn dock_target() -> Option<classify::TargetKind> {
    #[cfg(windows)]
    return win::current_target().map(|(_, k)| k);
    #[cfg(not(windows))]
    None
}

/// The Tools menu's "Open Wisp" and "Settings".
#[tauri::command]
pub fn dock_open_wisp(settings: bool, app: AppHandle) {
    crate::launcher::show(&app);
    if settings {
        use tauri::Emitter;
        let _ = app.emit_to("main", "launcher://open-settings", ());
    }
}

/// Applies the docked-bar settings to the running bar.
pub fn apply_options(settings: &Settings) {
    #[cfg(windows)]
    win::set_enabled(
        settings.dialog_bar.enabled,
        settings.explorer_bar.enabled,
        &settings.activation_key,
    );
    #[cfg(not(windows))]
    let _ = settings;
}

#[tauri::command]
pub fn set_dock_options(
    dialog_bar: bool,
    explorer_bar: bool,
    activation_key: String,
    app: AppHandle,
    state: State<'_, AppState>,
) -> Result<Settings, String> {
    let key = activation_key.trim();
    if !key.is_empty() && classify::activation_char(key).is_none() {
        return Err("The key must be one symbol such as /, or empty to turn it off".into());
    }
    let mut settings = state.settings.lock().map_err(|e| e.to_string())?;
    settings.dialog_bar.enabled = dialog_bar;
    settings.explorer_bar.enabled = explorer_bar;
    settings.activation_key = key.to_string();
    apply_options(&settings);
    crate::commit(&app, &state, &settings)?;
    Ok(settings.clone())
}
