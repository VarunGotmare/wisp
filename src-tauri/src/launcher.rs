//! The launcher window: show/hide/positioning, global shortcuts and tray icon.

use crate::win::{appearance, dragout, keyhook, present};
use crate::AppState;
use std::sync::{Mutex, MutexGuard};
use std::time::Duration;
use tauri::image::Image;
use tauri::menu::{Menu, MenuItem, PredefinedMenuItem};
use tauri::tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent};
use tauri::{AppHandle, Emitter, LogicalSize, Manager, WebviewWindow, WindowEvent};
use tauri_plugin_global_shortcut::{GlobalShortcutExt, Modifiers, Shortcut, ShortcutState};

const WINDOW: &str = "main";
/// Logical width of the launcher.
const WIDTH: f64 = 750.0;
/// Top edge sits this far down the monitor (upper third).
const TOP_FRACTION: f64 = 0.22;
/// Re-scan installed apps when the launcher opens if the index is older.
const REINDEX_AFTER: Duration = Duration::from_secs(10 * 60);

/// Wisp's global shortcuts; the value is also the keyboard hook slot.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Slot {
    Launcher = 0,
    Color = 1,
    BrightnessUp = 2,
    BrightnessDown = 3,
}

impl Slot {
    pub const ALL: [Slot; keyhook::SLOTS] = [
        Slot::Launcher,
        Slot::Color,
        Slot::BrightnessUp,
        Slot::BrightnessDown,
    ];

    fn from_index(i: usize) -> Slot {
        Self::ALL.get(i).copied().unwrap_or(Slot::Launcher)
    }
}

/// How a shortcut is being listened for.
#[derive(Clone, Default)]
enum Binding {
    #[default]
    Unbound,
    /// `RegisterHotKey`, through the global-shortcut plugin.
    Registered(Shortcut),
    /// The keyboard hook, because registering was refused.
    Hooked,
    Failed(String),
}

#[derive(Default)]
pub struct Shortcuts(Mutex<[Binding; keyhook::SLOTS]>);

impl Shortcuts {
    fn lock(&self) -> MutexGuard<'_, [Binding; keyhook::SLOTS]> {
        self.0.lock().unwrap_or_else(|e| e.into_inner())
    }

    pub fn status(&self, slot: Slot) -> Status {
        match &self.lock()[slot as usize] {
            Binding::Registered(_) => Status::Active,
            Binding::Hooked => Status::Hook,
            Binding::Failed(error) => Status::Failed {
                error: error.clone(),
            },
            Binding::Unbound => Status::Unset,
        }
    }
}

/// What Settings shows for a shortcut.
#[derive(Debug, Clone, serde::Serialize)]
#[serde(tag = "state", rename_all = "camelCase")]
pub enum Status {
    Active,
    Hook,
    /// No keys chosen (only brightness shortcuts can be off).
    Unset,
    Failed { error: String },
}

pub fn hotkey_plugin() -> tauri::plugin::TauriPlugin<tauri::Wry> {
    tauri_plugin_global_shortcut::Builder::new()
        .with_handler(|app, shortcut, event| {
            if event.state() != ShortcutState::Pressed {
                return;
            }
            let slot = app.try_state::<Shortcuts>().and_then(|s| {
                let bindings = s.lock();
                Slot::ALL.into_iter().find(
                    |&slot| matches!(&bindings[slot as usize], Binding::Registered(c) if c == shortcut),
                )
            });
            let slot = slot.unwrap_or(Slot::Launcher);
            if slot == Slot::Launcher {
                crate::trace::begin("launcher", "hotkey");
            }
            run_shortcut(app, slot);
        })
        .build()
}

fn run_shortcut(app: &AppHandle, slot: Slot) {
    match slot {
        // In a file dialog or Explorer the hotkey goes to the docked bar.
        Slot::Launcher if crate::dock::focus_for_hotkey() => {}
        Slot::Launcher => toggle(app),
        Slot::Color => crate::pick_color(app),
        Slot::BrightnessUp => crate::step_brightness(app, 1),
        Slot::BrightnessDown => crate::step_brightness(app, -1),
    }
}

/// Call once, before the first `bind`.
pub fn setup_shortcuts(app: &AppHandle) {
    app.manage(Shortcuts::default());
    let app = app.clone();
    keyhook::init(move |slot| {
        let slot = Slot::from_index(slot);
        if slot == Slot::Launcher {
            crate::trace::begin("launcher", "keyhook");
        }
        let handle = app.clone();
        let _ = app.run_on_main_thread(move || run_shortcut(&handle, slot));
    });
}

pub fn parse_hotkey(hotkey: &str) -> Result<Shortcut, String> {
    hotkey
        .parse::<Shortcut>()
        .map_err(|e| format!("\"{hotkey}\" is not a valid shortcut: {e}"))
}

fn chord(shortcut: Shortcut) -> Option<keyhook::Chord> {
    let has = |m: Modifiers| shortcut.mods.intersects(m);
    Some(keyhook::Chord {
        mods: keyhook::Mods {
            win: has(Modifiers::SUPER | Modifiers::META),
            shift: has(Modifiers::SHIFT),
            ctrl: has(Modifiers::CONTROL),
            alt: has(Modifiers::ALT),
        },
        vk: keyhook::vk_from_code(&shortcut.key.to_string())?,
    })
}

/// Points `slot` at `hotkey`: registered with Windows if it allows, otherwise
/// through the keyboard hook. On failure a working old shortcut stays.
pub fn bind(app: &AppHandle, slot: Slot, hotkey: &str) -> Result<(), String> {
    let shortcuts = app.state::<Shortcuts>();
    let old = shortcuts.lock()[slot as usize].clone();
    let result = parse_hotkey(hotkey).and_then(|new| {
        // Not held across these calls: the plugin's handler takes the lock.
        if matches!(old, Binding::Registered(s) if s == new) {
            return Ok(Binding::Registered(new));
        }
        let binding = match app.global_shortcut().register(new) {
            Ok(()) => {
                keyhook::set(slot as usize, None)?;
                Binding::Registered(new)
            }
            Err(e) => {
                let chord = chord(new).filter(|c| c.hookable()).ok_or_else(|| {
                    format!("could not register {hotkey} (in use by another app?): {e}")
                })?;
                if chord.clashes_with_altgr(keyhook::altgr_layout()) {
                    return Err(format!(
                        "{hotkey} is taken, and Ctrl+Alt is AltGr on your keyboard layout"
                    ));
                }
                keyhook::set(slot as usize, Some(chord))?;
                Binding::Hooked
            }
        };
        if let Binding::Registered(old) = old {
            let _ = app.global_shortcut().unregister(old);
        }
        Ok(binding)
    });
    let mut bindings = shortcuts.lock();
    match result {
        Ok(binding) => {
            bindings[slot as usize] = binding;
            Ok(())
        }
        Err(e) => {
            if matches!(old, Binding::Unbound | Binding::Failed(_)) {
                bindings[slot as usize] = Binding::Failed(e.clone());
            }
            Err(e)
        }
    }
}

/// Releases a shortcut's keys (used for turning a brightness shortcut off).
pub fn unbind(app: &AppHandle, slot: Slot) {
    let shortcuts = app.state::<Shortcuts>();
    let old = shortcuts.lock()[slot as usize].clone();
    if let Binding::Registered(shortcut) = old {
        let _ = app.global_shortcut().unregister(shortcut);
    }
    let _ = keyhook::set(slot as usize, None);
    shortcuts.lock()[slot as usize] = Binding::Unbound;
}

fn window(app: &AppHandle) -> Option<WebviewWindow> {
    app.get_webview_window(WINDOW)
}

/// `WISP_DEV_SHOW=1` in a debug build keeps the window up for visual checks.
pub fn pinned() -> bool {
    cfg!(debug_assertions) && crate::env::var_os("WISP_DEV_SHOW").is_some()
}

pub fn setup_window(app: &AppHandle) {
    let Some(win) = window(app) else { return };
    appearance::setup_frame(&win);
    appearance::apply_glass(&win);
    present::adopt(&win);
    let handle = app.clone();
    win.on_window_event(move |event| match event {
        WindowEvent::Resized(_) | WindowEvent::ScaleFactorChanged { .. } => {
            if let Some(win) = window(&handle) {
                appearance::resized(&win);
            }
        }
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
    appearance::set_card(&win, WIDTH, height);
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
    crate::trace::mark("launcher", "show() entered");
    let at = position_on_active_monitor(&win);
    crate::trace::mark("launcher", "placed");
    // Re-read each time: the transparency setting may have changed.
    appearance::apply_glass(&win);
    crate::trace::mark("launcher", "glass applied");
    // A pinned (debug) window must not take the keyboard from other apps.
    present::show(&win, at);
    crate::trace::mark("launcher", "window shown (SetWindowPos returned)");
    // Told before the keyboard is handed over, which takes a while (the
    // webview has to take the focus): the page gets ready meanwhile.
    let _ = win.emit("launcher://shown", ());
    if !pinned() && !present::activate(&win) {
        // Windows would not hand the keyboard over; tao has a way around that.
        let _ = win.set_focus();
    }
    crate::trace::mark("launcher", "activated (native)");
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
        present::hide(&win);
        let _ = win.emit("launcher://hidden", ());
    }
}

/// Where the window goes (physical px): centred horizontally in the upper third
/// of the monitor under the mouse cursor, falling back to the primary monitor.
fn position_on_active_monitor(win: &WebviewWindow) -> Option<(i32, i32)> {
    let monitor = win
        .cursor_position()
        .ok()
        .and_then(|c| win.monitor_from_point(c.x, c.y).ok().flatten())
        .or_else(|| win.primary_monitor().ok().flatten());
    let m = monitor?;
    let (pos, size) = (m.position(), m.size());
    let width = (WIDTH * m.scale_factor()).round() as i32;
    let x = pos.x + (size.width as i32 - width) / 2;
    let y = pos.y + (size.height as f64 * TOP_FRACTION).round() as i32;
    Some((x, y))
}

/// The pocket knife for the tray: white on a dark taskbar, black on a light one,
/// drawn for each display scale. See design/logo/final.
fn tray_png(light: bool, dpi: u32) -> &'static [u8] {
    macro_rules! png {
        ($name:literal) => {
            include_bytes!(concat!("../../design/logo/final/", $name))
        };
    }
    // 100, 125, 150 and 200% scaling want 16, 20, 24 and 32px.
    match (light, dpi) {
        (false, ..=108) => png!("tray-dark-16.png"),
        (false, ..=132) => png!("tray-dark-20.png"),
        (false, ..=168) => png!("tray-dark-24.png"),
        (false, _) => png!("tray-dark-32.png"),
        (true, ..=108) => png!("tray-light-16.png"),
        (true, ..=132) => png!("tray-light-20.png"),
        (true, ..=168) => png!("tray-light-24.png"),
        (true, _) => png!("tray-light-32.png"),
    }
}

fn tray_icon(light: bool) -> tauri::Result<Image<'static>> {
    #[cfg(windows)]
    let dpi = unsafe { windows::Win32::UI::HiDpi::GetDpiForSystem() };
    #[cfg(not(windows))]
    let dpi = 96;
    Image::from_bytes(tray_png(light, dpi))
}

pub fn setup_tray(app: &AppHandle) -> tauri::Result<()> {
    let show_item = MenuItem::with_id(app, "show", "Show Wisp", true, None::<&str>)?;
    let settings_item = MenuItem::with_id(app, "settings", "Settings…", true, None::<&str>)?;
    let quit_item = MenuItem::with_id(app, "quit", "Quit Wisp", true, None::<&str>)?;
    let separator = PredefinedMenuItem::separator(app)?;
    let menu = Menu::with_items(app, &[&show_item, &settings_item, &separator, &quit_item])?;

    let builder = TrayIconBuilder::with_id("wisp")
        .tooltip("Wisp")
        .menu(&menu)
        .show_menu_on_left_click(false)
        .on_menu_event(|app, event| match event.id.as_ref() {
            "show" => show(app),
            "settings" => crate::settings_win::open(app, None),
            "quit" => app.exit(0),
            _ => {}
        })
        .on_tray_icon_event(|tray, event| {
            if let TrayIconEvent::Click {
                button: MouseButton::Left,
                button_state: MouseButtonState::Up,
                rect,
                position,
                ..
            } = event
            {
                crate::trace::begin("flyout", "tray-click");
                crate::flyout::toggle(tray.app_handle(), Some((rect, position)));
            }
        });
    let tray = builder
        .icon(tray_icon(appearance::taskbar_is_light())?)
        .build(app)?;
    appearance::watch_taskbar_theme(move |light| {
        if let Err(e) = tray_icon(light).and_then(|icon| tray.set_icon(Some(icon))) {
            log::warn!("tray icon: {e}");
        }
    });
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tray_icon_follows_theme_and_scale() {
        for (dpi, size) in [(96, 16), (120, 20), (144, 24), (192, 32)] {
            for (light, shade) in [(false, 255), (true, 0)] {
                let icon = Image::from_bytes(tray_png(light, dpi)).unwrap();
                assert_eq!((icon.width(), icon.height()), (size, size));
                let mark = icon.rgba().chunks(4).find(|p| p[3] == 255).unwrap();
                assert_eq!(&mark[..3], [shade; 3]);
            }
        }
    }
}
