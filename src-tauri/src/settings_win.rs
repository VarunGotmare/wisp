//! Kit's Settings window (see `src/settings`): its own resizable window with
//! the launcher's glass. Created when first opened and destroyed when closed,
//! so it costs nothing while it is not in use.

use crate::win::appearance;
use tauri::{AppHandle, Emitter, Manager, WebviewUrl, WebviewWindow, WebviewWindowBuilder, WindowEvent};

pub const LABEL: &str = "settings";

fn window(app: &AppHandle) -> Option<WebviewWindow> {
    app.get_webview_window(LABEL)
}

/// Opens Settings, or brings the open one to the front. `section` is one of
/// the sidebar ids (`general`, `search`, …).
pub fn open(app: &AppHandle, section: Option<&str>) {
    // The launcher and the flyout step aside.
    crate::launcher::hide(app);
    crate::flyout::hide(app);
    if let Some(win) = window(app) {
        let _ = win.unminimize();
        let _ = win.show();
        let _ = win.set_focus();
        if let Some(section) = section {
            let _ = win.emit("settings://section", section);
        }
        return;
    }
    let app = app.clone();
    let section = section.map(str::to_owned);
    // Building a window from the event loop's own thread can deadlock.
    std::thread::spawn(move || {
        if let Err(e) = build(&app, section.as_deref()) {
            log::error!("settings window: {e}");
        }
    });
}

fn build(app: &AppHandle, section: Option<&str>) -> tauri::Result<()> {
    let url = match section {
        Some(s) => format!("settings.html?section={s}"),
        None => "settings.html".to_string(),
    };
    let win = WebviewWindowBuilder::new(app, LABEL, WebviewUrl::App(url.into()))
        .title("Kit Settings")
        .inner_size(1000.0, 700.0)
        .min_inner_size(760.0, 520.0)
        .center()
        .decorations(false)
        .transparent(true)
        .shadow(false)
        .resizable(true)
        .visible(false)
        .build()?;
    let styled = win.clone();
    app.run_on_main_thread(move || {
        appearance::setup_frame(&styled);
        appearance::apply_glass(&styled);
        let _ = styled.show();
        let _ = styled.set_focus();
        let watched = styled.clone();
        styled.on_window_event(move |event| match event {
            WindowEvent::Resized(_) | WindowEvent::ScaleFactorChanged { .. } => {
                appearance::resized(&watched);
            }
            WindowEvent::CloseRequested { .. } => appearance::forget(&watched),
            _ => {}
        });
    })?;
    Ok(())
}

#[tauri::command]
pub fn open_settings(section: Option<String>, app: AppHandle) {
    open(&app, section.as_deref());
}
