//! Showing and hiding Wisp's windows in one step.
//!
//! `WebviewWindow::show()` goes through tao, which rewrites the window's style
//! bits, forces a frame recalculation (and with it a synchronous resize of the
//! webview) and only then calls `ShowWindow`: about 20 ms in which nothing is on
//! screen. Wisp's windows never change style after they are built, so they are
//! shown with a single `SetWindowPos(SWP_SHOWWINDOW)` instead, which also moves
//! the window in the same call (a separate move is queued and would land after
//! the window appeared). Windows' own show/hide fade is switched off too: the
//! card must be there in the frame of the key press, not fade in.
//!
//! tao keeps its own idea of whether a window is visible and acts on it when
//! something else about the window changes (minimising it would hide it
//! instead). [`adopt`] makes tao believe the window is visible, which is what
//! it is whenever such a change can happen.

use tauri::WebviewWindow;

#[cfg(windows)]
mod imp {
    use super::WebviewWindow;
    use windows::Win32::Foundation::HWND;
    use windows::Win32::Graphics::Dwm::{
        DwmSetWindowAttribute, DWMWA_CLOAK, DWMWA_TRANSITIONS_FORCEDISABLED,
    };
    use windows::Win32::UI::WindowsAndMessaging::{
        GetForegroundWindow, SetForegroundWindow, SetWindowPos, ShowWindow, SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOSIZE,
        SWP_NOZORDER, SWP_SHOWWINDOW, SW_HIDE,
    };

    fn hwnd(win: &WebviewWindow) -> Option<HWND> {
        win.hwnd().ok().map(|h| HWND(h.0))
    }

    fn set_flag(hwnd: HWND, attribute: windows::Win32::Graphics::Dwm::DWMWINDOWATTRIBUTE, on: bool) {
        let value = windows::core::BOOL::from(on);
        // SAFETY: a BOOL attribute on our own window; older Windows ignores it.
        unsafe {
            let _ = DwmSetWindowAttribute(
                hwnd,
                attribute,
                &value as *const _ as *const _,
                size_of_val(&value) as u32,
            );
        }
    }

    /// No Windows fade or zoom when this window is shown or hidden.
    pub fn no_transitions(win: &WebviewWindow) {
        if let Some(hwnd) = hwnd(win) {
            set_flag(hwnd, DWMWA_TRANSITIONS_FORCEDISABLED, true);
        }
    }

    /// Shows and hides the window once, unseen (cloaked), so tao counts it as
    /// visible from here on. Call once, right after building a hidden window.
    pub fn adopt(win: &WebviewWindow) {
        let Some(hwnd) = hwnd(win) else { return };
        no_transitions(win);
        set_flag(hwnd, DWMWA_CLOAK, true);
        let _ = win.show();
        // SAFETY: hides our own window.
        unsafe {
            let _ = ShowWindow(hwnd, SW_HIDE);
        }
        set_flag(hwnd, DWMWA_CLOAK, false);
    }

    /// Shows the window (at `at`, physical px, if given) without activating it,
    /// so it is on screen as soon as this returns.
    pub fn show(win: &WebviewWindow, at: Option<(i32, i32)>) {
        let Some(hwnd) = hwnd(win) else {
            let _ = win.show();
            return;
        };
        let (x, y) = at.unwrap_or((0, 0));
        let mut flags = SWP_SHOWWINDOW | SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE;
        if at.is_none() {
            flags |= SWP_NOMOVE;
        }
        // SAFETY: moves and shows our own window.
        unsafe {
            let _ = SetWindowPos(hwnd, None, x, y, 0, 0, flags);
        }
    }

    /// Gives the window the keyboard. Returns whether Windows agreed; if not,
    /// `WebviewWindow::set_focus` has a way around its focus rules.
    pub fn activate(win: &WebviewWindow) -> bool {
        let Some(hwnd) = hwnd(win) else { return false };
        // SAFETY: asks Windows to bring our own window forward.
        unsafe {
            let _ = SetForegroundWindow(hwnd);
            GetForegroundWindow() == hwnd
        }
    }

    pub fn hide(win: &WebviewWindow) {
        if let Some(hwnd) = hwnd(win) {
            // SAFETY: hides our own window.
            unsafe {
                let _ = ShowWindow(hwnd, SW_HIDE);
            }
        }
    }
}

#[cfg(not(windows))]
mod imp {
    use super::WebviewWindow;

    pub fn no_transitions(_win: &WebviewWindow) {}
    pub fn adopt(_win: &WebviewWindow) {}
    pub fn show(win: &WebviewWindow, _at: Option<(i32, i32)>) {
        let _ = win.show();
    }
    pub fn activate(_win: &WebviewWindow) -> bool {
        false
    }
    pub fn hide(win: &WebviewWindow) {
        let _ = win.hide();
    }
}

pub use imp::{activate, adopt, hide, no_transitions, show};
