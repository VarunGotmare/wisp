//! The tray flyout: quick tools above the taskbar, opened by a left click on
//! Wisp's tray icon (see `src/flyout`).
//!
//! One small frameless window with the launcher's glass. It is created hidden
//! at startup and only shown and hidden after that, so a click opens it at
//! once and nothing runs while it is closed.

use crate::win::{appearance, present};
use std::sync::Mutex;
use std::time::{Duration, Instant};
use tauri::{
    AppHandle, Emitter, LogicalSize, Manager, PhysicalPosition, WebviewUrl, WebviewWindow,
    WebviewWindowBuilder, WindowEvent,
};

pub const LABEL: &str = "flyout";
/// Logical width of the card.
const WIDTH: f64 = 372.0;
/// Logical gap between the card and the taskbar or screen edge.
const GAP: f64 = 12.0;
/// A click on the tray icon this soon after the flyout lost focus is the click
/// that closed it: Windows takes the focus away before the click is reported.
const REOPEN_GUARD: Duration = Duration::from_millis(450);

/// What the last click on the tray said, in physical pixels.
type Click = (tauri::Rect, PhysicalPosition<f64>);

#[derive(Default)]
struct State {
    /// Logical height of the card, as the page reports it.
    height: Mutex<f64>,
    /// Where the tray icon was, to keep the card next to it as it resizes.
    icon: Mutex<Option<Px>>,
    /// The monitor the card is on.
    cursor: Mutex<Option<(i32, i32)>>,
    blurred_at: Mutex<Option<Instant>>,
}

/// `WISP_DEV_FLYOUT=1` in a debug build opens the flyout at startup and keeps it
/// open, for screenshots.
pub fn pinned() -> bool {
    cfg!(debug_assertions) && crate::env::var_os("WISP_DEV_FLYOUT").is_some()
}

fn lock<T>(m: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}

fn window(app: &AppHandle) -> Option<WebviewWindow> {
    app.get_webview_window(LABEL)
}

/// Makes the flyout's state and builds its hidden window in the background, so
/// start-up does not wait for a second webview. Call once, from setup. Until it
/// exists a click on the tray icon does nothing (it takes a fraction of a second).
pub fn setup(app: &AppHandle) -> tauri::Result<()> {
    app.manage(State::default());
    let app = app.clone();
    // Building a window from the event loop's own thread can deadlock.
    std::thread::spawn(move || {
        if let Err(e) = build(&app) {
            log::error!("flyout window: {e}");
        }
    });
    Ok(())
}

fn build(app: &AppHandle) -> tauri::Result<()> {
    let win = WebviewWindowBuilder::new(app, LABEL, WebviewUrl::App("flyout.html".into()))
        .title("Wisp flyout")
        .inner_size(WIDTH, 420.0)
        .decorations(false)
        .transparent(true)
        .shadow(false)
        .resizable(false)
        .skip_taskbar(true)
        .always_on_top(true)
        .visible(false)
        .focused(false)
        .additional_browser_args(crate::win::BROWSER_ARGS)
        .build()?;
    let handle = app.clone();
    let (done, finished) = std::sync::mpsc::channel();
    app.run_on_main_thread(move || {
        appearance::setup_frame(&win);
        appearance::apply_glass(&win);
        present::adopt(&win);
        let events = handle.clone();
        win.on_window_event(move |event| match event {
            WindowEvent::Resized(_) | WindowEvent::ScaleFactorChanged { .. } => {
                if let Some(win) = window(&events) {
                    appearance::resized(&win);
                }
            }
            WindowEvent::Focused(false) if !pinned() => {
                if window(&events).is_some_and(|w| w.is_visible().unwrap_or(false)) {
                    *lock(&events.state::<State>().blurred_at) = Some(Instant::now());
                    hide(&events);
                }
            }
            // Alt+F4 only puts it away.
            WindowEvent::CloseRequested { api, .. } => {
                api.prevent_close();
                hide(&events);
            }
            _ => {}
        });
        if pinned() {
            show(&handle, None);
        }
        let _ = done.send(());
    })?;
    let _ = finished.recv();
    Ok(())
}

/// Left click on the tray icon (or the command that opens it elsewhere).
pub fn toggle(app: &AppHandle, click: Option<Click>) {
    let Some(win) = window(app) else { return };
    let visible = win.is_visible().unwrap_or(false);
    let state = app.state::<State>();
    let just_closed = lock(&state.blurred_at).is_some_and(|t| t.elapsed() < REOPEN_GUARD);
    if visible {
        hide(app);
        return;
    }
    if just_closed && click.is_some() {
        return;
    }
    show(app, click);
}

pub fn show(app: &AppHandle, click: Option<Click>) {
    let Some(win) = window(app) else { return };
    let state = app.state::<State>();
    let (icon, cursor) = match click {
        Some((rect, at)) => {
            let scale = win.scale_factor().unwrap_or(1.0);
            let pos = rect.position.to_physical::<i32>(scale);
            let size = rect.size.to_physical::<i32>(scale);
            (
                Some(Px {
                    left: pos.x,
                    top: pos.y,
                    right: pos.x + size.width,
                    bottom: pos.y + size.height,
                }),
                Some((at.x as i32, at.y as i32)),
            )
        }
        None => (None, win.cursor_position().ok().map(|c| (c.x as i32, c.y as i32))),
    };
    *lock(&state.icon) = icon;
    *lock(&state.cursor) = cursor;
    crate::trace::mark("flyout", "show() entered");
    let at = card_position(&win, app);
    crate::trace::mark("flyout", "placed");
    appearance::apply_glass(&win);
    present::show(&win, at);
    crate::trace::mark("flyout", "window shown (SetWindowPos returned)");
    let _ = win.emit_to(LABEL, "flyout://shown", ());
    if !pinned() && !present::activate(&win) {
        let _ = win.set_focus();
    }
    crate::trace::mark("flyout", "activated (native)");
}

pub fn hide(app: &AppHandle) {
    if let Some(win) = window(app) {
        present::hide(&win);
    }
}

/// Fits the window and its blur to the card (logical px), keeping it anchored.
pub fn fit(app: &AppHandle, height: f64) {
    let Some(win) = window(app) else { return };
    *lock(&app.state::<State>().height) = height;
    // The tolerance stops float noise adding a pixel row.
    let _ = win.set_size(LogicalSize::new(WIDTH, (height - 0.01).ceil()));
    appearance::set_card(&win, WIDTH, height);
    if win.is_visible().unwrap_or(false) {
        if let Some((x, y)) = card_position(&win, app) {
            let _ = win.set_position(PhysicalPosition::new(x, y));
        }
    }
}

/// Where the card goes (physical px), next to the tray icon.
fn card_position(win: &WebviewWindow, app: &AppHandle) -> Option<(i32, i32)> {
    let state = app.state::<State>();
    let cursor = *lock(&state.cursor);
    let monitor = cursor
        .and_then(|(x, y)| win.monitor_from_point(x as f64, y as f64).ok().flatten())
        .or_else(|| win.primary_monitor().ok().flatten());
    let m = monitor?;
    let scale = m.scale_factor();
    let px = |r: &tauri::PhysicalRect<i32, u32>| Px {
        left: r.position.x,
        top: r.position.y,
        right: r.position.x + r.size.width as i32,
        bottom: r.position.y + r.size.height as i32,
    };
    let monitor_rect = Px {
        left: m.position().x,
        top: m.position().y,
        right: m.position().x + m.size().width as i32,
        bottom: m.position().y + m.size().height as i32,
    };
    let height = {
        let h = *lock(&state.height);
        if h > 0.0 { h } else { 420.0 }
    };
    let size = (
        (WIDTH * scale).round() as i32,
        ((height - 0.01).ceil() * scale).round() as i32,
    );
    let at = position(
        &px(m.work_area()),
        &monitor_rect,
        *lock(&state.icon),
        size,
        (GAP * scale).round() as i32,
    );
    Some(at)
}

/// A rectangle in physical pixels; `right` and `bottom` are exclusive.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Px {
    pub left: i32,
    pub top: i32,
    pub right: i32,
    pub bottom: i32,
}

/// Top-left corner of a card of `size`, next to the taskbar. The taskbar is
/// wherever the work area stops short of the monitor; the card sits `gap`
/// clear of it, lined up with the tray icon when there is one.
pub fn position(
    work: &Px,
    monitor: &Px,
    icon: Option<Px>,
    size: (i32, i32),
    gap: i32,
) -> (i32, i32) {
    let (w, h) = size;
    // `hi` wins over `lo` only when the card does not fit at all.
    let clamp = |v: i32, lo: i32, hi: i32| v.min(hi).max(lo);
    // Along a horizontal taskbar: right edge on the icon's, else the corner.
    let along_x = clamp(
        icon.map_or(work.right, |i| i.right) - w,
        work.left + gap,
        work.right - w - gap,
    );
    // Along a vertical one: bottom edge on the icon's.
    let along_y = clamp(
        icon.map_or(work.bottom, |i| i.bottom) - h,
        work.top + gap,
        work.bottom - h - gap,
    );
    if work.left > monitor.left {
        // Taskbar on the left.
        (work.left + gap, along_y)
    } else if work.right < monitor.right {
        (work.right - w - gap, along_y)
    } else if work.top > monitor.top {
        // Taskbar on top.
        (along_x, work.top + gap)
    } else {
        // Bottom, or hidden (then the work area is the whole monitor).
        (along_x, clamp(work.bottom - h - gap, work.top + gap, work.bottom))
    }
}

#[tauri::command]
pub fn flyout_fit(height: f64, app: AppHandle) {
    fit(&app, height);
}

#[tauri::command]
pub fn flyout_hide(app: AppHandle) {
    hide(&app);
}

#[cfg(test)]
mod tests {
    use super::*;

    const MONITOR: Px = Px { left: 0, top: 0, right: 1920, bottom: 1080 };
    const SIZE: (i32, i32) = (372, 600);

    fn work(left: i32, top: i32, right: i32, bottom: i32) -> Px {
        Px { left, top, right, bottom }
    }

    #[test]
    fn bottom_taskbar_puts_the_card_above_it_at_the_icon() {
        let icon = Px { left: 1700, top: 1040, right: 1724, bottom: 1076 };
        let at = position(&work(0, 0, 1920, 1032), &MONITOR, Some(icon), SIZE, 12);
        assert_eq!(at, (1724 - 372, 1032 - 600 - 12));
    }

    #[test]
    fn the_card_stays_on_screen_when_the_icon_is_far_left() {
        let icon = Px { left: 10, top: 1040, right: 34, bottom: 1076 };
        let at = position(&work(0, 0, 1920, 1032), &MONITOR, Some(icon), SIZE, 12);
        assert_eq!(at.0, 12);
    }

    #[test]
    fn no_icon_means_the_corner() {
        let at = position(&work(0, 0, 1920, 1032), &MONITOR, None, SIZE, 12);
        assert_eq!(at, (1920 - 372 - 12, 1032 - 600 - 12));
    }

    #[test]
    fn top_taskbar_hangs_the_card_below_it() {
        let icon = Px { left: 1800, top: 4, right: 1824, bottom: 40 };
        let at = position(&work(0, 48, 1920, 1080), &MONITOR, Some(icon), SIZE, 12);
        assert_eq!(at, (1824 - 372, 48 + 12));
    }

    #[test]
    fn side_taskbars_put_the_card_beside_them() {
        let icon = Px { left: 4, top: 1000, right: 40, bottom: 1030 };
        let left = position(&work(52, 0, 1920, 1080), &MONITOR, Some(icon), SIZE, 12);
        assert_eq!(left, (52 + 12, 1030 - 600));
        let icon = Px { left: 1880, top: 1000, right: 1916, bottom: 1030 };
        let right = position(&work(0, 0, 1868, 1080), &MONITOR, Some(icon), SIZE, 12);
        assert_eq!(right, (1868 - 372 - 12, 1030 - 600));
    }

    #[test]
    fn a_card_taller_than_the_screen_starts_at_the_top() {
        let at = position(&work(0, 0, 1920, 500), &Px { bottom: 540, ..MONITOR }, None, SIZE, 12);
        assert_eq!(at.1, 12);
    }

    #[test]
    fn a_second_monitor_is_placed_in_its_own_coordinates() {
        let second = Px { left: 1920, top: 0, right: 3840, bottom: 1080 };
        let icon = Px { left: 3700, top: 1040, right: 3724, bottom: 1076 };
        let at = position(&work(1920, 0, 3840, 1032), &second, Some(icon), SIZE, 12);
        assert_eq!(at, (3724 - 372, 1032 - 600 - 12));
    }
}
