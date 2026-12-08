//! The launcher window: show/hide/positioning, global hotkey and tray icon.

use crate::win::{appearance, dragout};
use crate::AppState;
use std::time::Duration;
use tauri::menu::{Menu, MenuItem, PredefinedMenuItem};
use tauri::tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent};
use tauri::{
    AppHandle, Emitter, LogicalSize, Manager, PhysicalPosition, WebviewWindow, WindowEvent,
};
use tauri_plugin_global_shortcut::{GlobalShortcutExt, Shortcut, ShortcutState};

const WINDOW: &str = "main";
/// Logical width of the launcher.
const WIDTH: f64 = 750.0;
/// Top edge sits this far down the monitor (upper third).
const TOP_FRACTION: f64 = 0.22;
/// Re-scan installed apps when the launcher opens if the index is older.
const REINDEX_AFTER: Duration = Duration::from_secs(10 * 60);

pub fn hotkey_plugin() -> tauri::plugin::TauriPlugin<tauri::Wry> {
    tauri_plugin_global_shortcut::Builder::new()
        .with_handler(|app, shortcut, event| {
            if event.state() != ShortcutState::Pressed {
                return;
            }
            let picker = app
                .try_state::<AppState>()
                .and_then(|s| s.settings.lock().ok().map(|s| s.color_hotkey.clone()))
                .and_then(|h| parse_hotkey(&h).ok());
            if picker.as_ref() == Some(shortcut) {
                // With the launcher hidden the loupe can appear at once.
                let on_screen = window(app).is_some_and(|w| w.is_visible().unwrap_or(false));
                crate::pick_color(app, on_screen);
            } else {
                toggle(app);
            }
        })
        .build()
}

pub fn parse_hotkey(hotkey: &str) -> Result<Shortcut, String> {
    hotkey
        .parse::<Shortcut>()
        .map_err(|e| format!("\"{hotkey}\" is not a valid shortcut: {e}"))
}

pub fn register_hotkey(app: &AppHandle, hotkey: &str) -> Result<(), String> {
    let shortcut = parse_hotkey(hotkey)?;
    app.global_shortcut()
        .register(shortcut)
        .map_err(|e| format!("could not register {hotkey} (in use by another app?): {e}"))
}

/// Swaps the global hotkey; on failure the old one stays registered.
pub fn replace_hotkey(app: &AppHandle, old: &str, new: &str) -> Result<(), String> {
    let new_shortcut = parse_hotkey(new)?;
    let old_shortcut = parse_hotkey(old).ok();
    if old_shortcut == Some(new_shortcut) {
        return Ok(());
    }
    let gs = app.global_shortcut();
    if let Some(old) = old_shortcut {
        let _ = gs.unregister(old);
    }
    if let Err(e) = gs.register(new_shortcut) {
        if let Some(old) = old_shortcut {
            let _ = gs.register(old);
        }
        return Err(format!(
            "could not register {new} (in use by another app?): {e}"
        ));
    }
    Ok(())
}

fn window(app: &AppHandle) -> Option<WebviewWindow> {
    app.get_webview_window(WINDOW)
}

/// `KIT_DEV_SHOW=1` in a debug build keeps the window up for visual checks.
pub fn pinned() -> bool {
    cfg!(debug_assertions) && std::env::var_os("KIT_DEV_SHOW").is_some()
}

pub fn setup_window(app: &AppHandle) {
    let Some(win) = window(app) else { return };
    appearance::setup_frame(&win);
    appearance::apply_glass(&win);
    let handle = app.clone();
    win.on_window_event(move |event| match event {
        WindowEvent::Resized(_) | WindowEvent::ScaleFactorChanged { .. } => appearance::resized(),
        // Dismiss when the user clicks elsewhere, but not during a drag out.
        WindowEvent::Focused(false) if !pinned() && !dragout::active() => {
            // A button held down may be the start of a drag into the launcher.
            if dragout::button_down() {
                hide_unless_dropped(handle.clone());
            } else {
                hide(&handle);
            }
        }
        // Alt+F4 must not destroy the only window; Quit lives in the tray.
        WindowEvent::CloseRequested { api, .. } => {
            api.prevent_close();
            hide(&handle);
        }
        _ => {}
    });
}

fn cursor_inside(win: &WebviewWindow) -> bool {
    let (Ok(at), Ok(pos), Ok(size)) = (
        win.cursor_position(),
        win.outer_position(),
        win.outer_size(),
    ) else {
        return false;
    };
    let (x, y) = (at.x - pos.x as f64, at.y - pos.y as f64);
    x >= 0.0 && y >= 0.0 && x < size.width as f64 && y < size.height as f64
}

/// Waits for the button to be released: released over the launcher (a drop, or
/// a drag that wandered back) keeps it, anywhere else hides it.
fn hide_unless_dropped(app: AppHandle) {
    std::thread::spawn(move || {
        while dragout::button_down() {
            std::thread::sleep(Duration::from_millis(30));
        }
        std::thread::sleep(Duration::from_millis(100));
        let handle = app.clone();
        let _ = app.run_on_main_thread(move || {
            let Some(win) = window(&handle) else { return };
            if win.is_focused().unwrap_or(false) || !win.is_visible().unwrap_or(false) {
                return;
            }
            if cursor_inside(&win) {
                let _ = win.set_focus();
            } else {
                hide(&handle);
            }
        });
    });
}

/// Fits the window and its blur to the card's height (logical px). Must run on
/// the UI thread.
pub fn fit(app: &AppHandle, height: f64) {
    let Some(win) = window(app) else { return };
    // The tolerance stops float noise (96.000008) adding a pixel row.
    let _ = win.set_size(LogicalSize::new(WIDTH, (height - 0.01).ceil()));
    appearance::set_card(WIDTH, height);
}

pub fn toggle(app: &AppHandle) {
    match window(app) {
        Some(win) if win.is_visible().unwrap_or(false) => hide(app),
        Some(_) => show(app),
        None => {}
    }
}

pub fn show(app: &AppHandle) {
    let Some(win) = window(app) else { return };
    place_on_active_monitor(&win);
    // Re-read each time: the transparency setting may have changed.
    appearance::apply_glass(&win);
    let _ = win.show();
    let _ = win.unminimize();
    // A pinned (debug) window must not take the keyboard from other apps.
    if !pinned() {
        let _ = win.set_focus();
    }
    let _ = win.emit("launcher://shown", ());
    if let Some(state) = app.try_state::<AppState>() {
        state.apps.reindex_if_older_than(REINDEX_AFTER);
    }
}

/// Gives a still-open launcher the keyboard again.
pub fn refocus(app: &AppHandle) {
    if let Some(win) = window(app) {
        if win.is_visible().unwrap_or(false) && !pinned() {
            let _ = win.set_focus();
        }
    }
}

pub fn hide(app: &AppHandle) {
    if let Some(win) = window(app) {
        let _ = win.hide();
        let _ = win.emit("launcher://hidden", ());
    }
}

/// Centres the window horizontally in the upper third of the monitor under
/// the mouse cursor (falling back to the primary monitor).
fn place_on_active_monitor(win: &WebviewWindow) {
    let monitor = win
        .cursor_position()
        .ok()
        .and_then(|c| win.monitor_from_point(c.x, c.y).ok().flatten())
        .or_else(|| win.primary_monitor().ok().flatten());
    let Some(m) = monitor else { return };
    let (pos, size) = (m.position(), m.size());
    let width = (WIDTH * m.scale_factor()).round() as i32;
    let x = pos.x + (size.width as i32 - width) / 2;
    let y = pos.y + (size.height as f64 * TOP_FRACTION).round() as i32;
    let _ = win.set_position(PhysicalPosition::new(x, y));
}

pub fn setup_tray(app: &AppHandle) -> tauri::Result<()> {
    let show_item = MenuItem::with_id(app, "show", "Show Kit", true, None::<&str>)?;
    let settings_item = MenuItem::with_id(app, "settings", "Settings…", true, None::<&str>)?;
    let quit_item = MenuItem::with_id(app, "quit", "Quit Kit", true, None::<&str>)?;
    let separator = PredefinedMenuItem::separator(app)?;
    let menu = Menu::with_items(app, &[&show_item, &settings_item, &separator, &quit_item])?;

    let mut builder = TrayIconBuilder::with_id("kit")
        .tooltip("Kit")
        .menu(&menu)
        .show_menu_on_left_click(false)
        .on_menu_event(|app, event| match event.id.as_ref() {
            "show" => show(app),
            "settings" => {
                show(app);
                let _ = app.emit_to(WINDOW, "launcher://open-settings", ());
            }
            "quit" => app.exit(0),
            _ => {}
        })
        .on_tray_icon_event(|tray, event| {
            if let TrayIconEvent::Click {
                button: MouseButton::Left,
                button_state: MouseButtonState::Up,
                ..
            } = event
            {
                show(tray.app_handle());
            }
        });
    if let Some(icon) = app.default_window_icon() {
        builder = builder.icon(icon.clone());
    }
    builder.build(app)?;
    Ok(())
}
