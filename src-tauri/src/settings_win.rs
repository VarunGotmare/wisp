//! Wisp's Settings window (see `src/settings`): its own resizable window with
//! the launcher's glass.
//!
//! It is built hidden shortly after startup and only shown and hidden from then
//! on, so opening Settings is a `ShowWindow` and not the better part of a
//! second of creating a webview and loading a page. Closing it puts it away
//! (the page resets itself behind the scenes, see `settings://hidden`).

use crate::win::{appearance, present};
use std::sync::Mutex;
use tauri::{AppHandle, Emitter, Manager, WebviewUrl, WebviewWindow, WebviewWindowBuilder, WindowEvent};

pub const LABEL: &str = "settings";

/// The sidebar ids the page knows. Anything else (from a second `wisp.exe
/// --settings=...` launch or the webview) is ignored, so it never reaches the
/// page's URL.
const SECTIONS: [&str; 7] = [
    "general",
    "search",
    "explorer",
    "color",
    "brightness",
    "shortcuts",
    "about",
];

fn known_section(section: Option<&str>) -> Option<&str> {
    section.filter(|s| SECTIONS.contains(s))
}

/// One build at a time: a click that comes while the start-up build is still
/// running waits for it instead of making a second window.
static BUILDING: Mutex<()> = Mutex::new(());

fn window(app: &AppHandle) -> Option<WebviewWindow> {
    app.get_webview_window(LABEL)
}

/// Builds the hidden window in the background. Call once, from setup.
pub fn prepare(app: &AppHandle) {
    let app = app.clone();
    // Building a window from the event loop's own thread can deadlock.
    std::thread::spawn(move || {
        let _guard = BUILDING.lock().unwrap_or_else(|e| e.into_inner());
        if window(&app).is_none() {
            if let Err(e) = build(&app, None) {
                log::error!("settings window: {e}");
            }
        }
    });
}

/// Opens Settings, or brings the open one to the front. `section` is one of
/// the sidebar ids (`general`, `search`, …).
pub fn open(app: &AppHandle, section: Option<&str>) {
    crate::trace::begin("settings", "open");
    let section = known_section(section);
    // The launcher and the flyout step aside.
    crate::launcher::hide(app);
    crate::flyout::hide(app);
    if let Some(win) = window(app) {
        reveal(&win, section);
        return;
    }
    let app = app.clone();
    let section = section.map(str::to_owned);
    std::thread::spawn(move || {
        let _guard = BUILDING.lock().unwrap_or_else(|e| e.into_inner());
        if window(&app).is_none() {
            if let Err(e) = build(&app, section.as_deref()) {
                log::error!("settings window: {e}");
                return;
            }
        }
        let shown = app.clone();
        let _ = app.run_on_main_thread(move || {
            if let Some(win) = window(&shown) {
                reveal(&win, section.as_deref());
            }
        });
    });
}

fn reveal(win: &WebviewWindow, section: Option<&str>) {
    let _ = win.unminimize();
    present::show(win, None);
    crate::trace::mark("settings", "window shown (SetWindowPos returned)");
    let _ = win.emit("settings://shown", ());
    if let Some(section) = section {
        let _ = win.emit("settings://section", section);
    }
    if !present::activate(win) {
        let _ = win.set_focus();
    }
    crate::trace::mark("settings", "activated (native)");
}

/// Creates the window hidden and gives it its glass. Not on the UI thread.
fn build(app: &AppHandle, section: Option<&str>) -> tauri::Result<()> {
    let url = match section {
        Some(s) => format!("settings.html?section={s}"),
        None => "settings.html".to_string(),
    };
    let win = WebviewWindowBuilder::new(app, LABEL, WebviewUrl::App(url.into()))
        .title("Wisp Settings")
        .inner_size(1000.0, 700.0)
        .min_inner_size(760.0, 520.0)
        .center()
        .decorations(false)
        .transparent(true)
        .shadow(false)
        .resizable(true)
        .visible(false)
        // Never takes the keyboard until `reveal` asks (see `present::adopt`).
        .focused(false)
        .additional_browser_args(crate::win::BROWSER_ARGS)
        .build()?;
    let styled = win.clone();
    let (done, finished) = std::sync::mpsc::channel();
    app.run_on_main_thread(move || {
        appearance::setup_frame(&styled);
        appearance::apply_glass(&styled);
        present::adopt(&styled);
        let watched = styled.clone();
        styled.on_window_event(move |event| match event {
            WindowEvent::Resized(_) | WindowEvent::ScaleFactorChanged { .. } => {
                appearance::resized(&watched);
            }
            // Closing only puts it away; the next open is instant.
            WindowEvent::CloseRequested { api, .. } => {
                api.prevent_close();
                present::hide(&watched);
                let _ = watched.emit("settings://hidden", ());
            }
            _ => {}
        });
        let _ = done.send(());
    })?;
    // Styled before anyone shows it.
    let _ = finished.recv();
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_known_sections_pass() {
        assert_eq!(known_section(Some("color")), Some("color"));
        assert_eq!(known_section(Some("general&x=1")), None);
        assert_eq!(known_section(Some("")), None);
        assert_eq!(known_section(None), None);
    }
}

#[tauri::command]
pub fn open_settings(section: Option<String>, app: AppHandle) {
    open(&app, section.as_deref());
}
