//! Liquid glass behind the launcher card, with a solid fallback when
//! transparency effects are off or battery saver is on. Also the taskbar theme.
//!
//! WebView2 cannot blur the desktop from CSS, so the blur is native: our own
//! backdrop clipped to the card's corners (`backdrop`), or, if that cannot be
//! created, system acrylic with Windows' own 8px corners.

use std::sync::atomic::{AtomicBool, Ordering};
use tauri::window::{Effect, EffectsBuilder};
use tauri::WebviewWindow;

/// The user's theme settings, under HKCU.
#[cfg(windows)]
const PERSONALIZE: &str = "Software\\Microsoft\\Windows\\CurrentVersion\\Themes\\Personalize";

static ROUNDED_BACKDROP: AtomicBool = AtomicBool::new(false);

/// True when the window has the large-radius backdrop of its own.
pub fn rounded_backdrop() -> bool {
    ROUNDED_BACKDROP.load(Ordering::Relaxed)
}

/// The window's handle in the `windows` crate's types (Tauri may use another
/// version, so the raw handle is re-wrapped).
#[cfg(windows)]
fn hwnd_of(win: &WebviewWindow) -> Option<windows::Win32::Foundation::HWND> {
    win.hwnd()
        .ok()
        .map(|h| windows::Win32::Foundation::HWND(h.0))
}

/// Removes the DWM border, then creates the backdrop. Call once per window, on
/// the UI thread.
#[cfg(windows)]
pub fn setup_frame(win: &WebviewWindow) {
    use windows::Win32::Graphics::Dwm::{
        DwmSetWindowAttribute, DWMWA_BORDER_COLOR, DWMWA_COLOR_NONE,
        DWMWA_WINDOW_CORNER_PREFERENCE, DWMWCP_DONOTROUND, DWMWCP_ROUND,
    };
    let Some(hwnd) = hwnd_of(win) else { return };
    let corner = match super::backdrop::install(hwnd) {
        Ok(()) => {
            ROUNDED_BACKDROP.store(true, Ordering::Relaxed);
            // The backdrop and the card draw the corners themselves.
            DWMWCP_DONOTROUND
        }
        Err(e) => {
            log::warn!("rounded backdrop: {e}; using acrylic");
            DWMWCP_ROUND
        }
    };
    let border = DWMWA_COLOR_NONE;
    // Both are Windows 11 attributes; older builds reject them harmlessly.
    unsafe {
        let _ = DwmSetWindowAttribute(
            hwnd,
            DWMWA_WINDOW_CORNER_PREFERENCE,
            &corner as *const _ as *const _,
            std::mem::size_of_val(&corner) as u32,
        );
        let _ = DwmSetWindowAttribute(
            hwnd,
            DWMWA_BORDER_COLOR,
            &border as *const _ as *const _,
            std::mem::size_of_val(&border) as u32,
        );
    }
}

#[cfg(not(windows))]
pub fn setup_frame(_win: &WebviewWindow) {}

/// Shows or removes the blur to match the Windows setting.
pub fn apply_glass(win: &WebviewWindow) {
    let enabled = glass_enabled();
    #[cfg(windows)]
    if let Some(hwnd) = hwnd_of(win).filter(|&h| super::backdrop::is_installed(h)) {
        super::backdrop::set_visible(hwnd, enabled);
        return;
    }
    let effects = enabled.then(|| EffectsBuilder::new().effect(Effect::Acrylic).build());
    if let Err(e) = win.set_effects(effects) {
        log::warn!("acrylic: {e}");
    }
}

/// Clips the backdrop to the card the page has drawn (logical px).
pub fn set_card(win: &WebviewWindow, width: f64, height: f64) {
    #[cfg(windows)]
    if let Some(hwnd) = hwnd_of(win) {
        super::backdrop::set_card(hwnd, width as f32, height as f32);
    }
    #[cfg(not(windows))]
    let _ = (win, width, height);
}

/// Re-fits the backdrop after the window changes size or DPI.
pub fn resized(win: &WebviewWindow) {
    #[cfg(windows)]
    if let Some(hwnd) = hwnd_of(win) {
        super::backdrop::update(hwnd);
    }
    #[cfg(not(windows))]
    let _ = win;
}

/// Drops the window's backdrop; call before destroying a window that had one.
pub fn forget(win: &WebviewWindow) {
    #[cfg(windows)]
    if let Some(hwnd) = hwnd_of(win) {
        super::backdrop::remove(hwnd);
    }
    #[cfg(not(windows))]
    let _ = win;
}

/// A DWORD under HKCU, if it is there.
#[cfg(windows)]
fn user_dword(key: &str, name: &str) -> Option<u32> {
    use windows::core::HSTRING;
    use windows::Win32::System::Registry::{RegGetValueW, HKEY_CURRENT_USER, RRF_RT_REG_DWORD};

    let mut value = 0u32;
    let mut size = std::mem::size_of::<u32>() as u32;
    // SAFETY: the buffer is a u32 and `size` says so.
    unsafe {
        RegGetValueW(
            HKEY_CURRENT_USER,
            &HSTRING::from(key),
            &HSTRING::from(name),
            RRF_RT_REG_DWORD,
            None,
            Some(&mut value as *mut u32 as *mut _),
            Some(&mut size),
        )
    }
    .is_ok()
    .then_some(value)
}

/// False when "Transparency effects" is off or battery saver is on.
#[cfg(windows)]
pub fn glass_enabled() -> bool {
    use windows::Win32::System::Power::{GetSystemPowerStatus, SYSTEM_POWER_STATUS};

    // A missing value means the default (on).
    let transparency = user_dword(PERSONALIZE, "EnableTransparency").unwrap_or(1);
    let mut power = SYSTEM_POWER_STATUS::default();
    let saver = unsafe { GetSystemPowerStatus(&mut power) }.is_ok() && power.SystemStatusFlag == 1;
    transparency != 0 && !saver
}

#[cfg(not(windows))]
pub fn glass_enabled() -> bool {
    false
}

/// True when the taskbar is light. Apps have a separate setting, which does not
/// matter here. Dark is the Windows default.
#[cfg(windows)]
pub fn taskbar_is_light() -> bool {
    user_dword(PERSONALIZE, "SystemUsesLightTheme") == Some(1)
}

#[cfg(not(windows))]
pub fn taskbar_is_light() -> bool {
    false
}

/// Calls `on_change` now and after every theme settings change, for as long as
/// the app runs.
pub fn watch_taskbar_theme(on_change: impl Fn(bool) + Send + 'static) {
    #[cfg(windows)]
    std::thread::spawn(move || {
        if let Err(e) = watch_key(PERSONALIZE, || {
            on_change(taskbar_is_light());
            true
        }) {
            log::warn!("watching the taskbar theme: {e}");
        }
    });
    #[cfg(not(windows))]
    let _ = on_change;
}

/// Runs `changed` now and after each change to the values of an HKCU key, until
/// it returns false.
#[cfg(windows)]
fn watch_key(key: &str, mut changed: impl FnMut() -> bool) -> windows::core::Result<()> {
    use windows::core::HSTRING;
    use windows::Win32::Foundation::CloseHandle;
    use windows::Win32::System::Registry::{
        RegCloseKey, RegNotifyChangeKeyValue, RegOpenKeyExW, HKEY, HKEY_CURRENT_USER, KEY_NOTIFY,
        REG_NOTIFY_CHANGE_LAST_SET,
    };
    use windows::Win32::System::Threading::{CreateEventW, WaitForSingleObject, INFINITE};

    // SAFETY: both handles are used only here and closed before returning.
    unsafe {
        let mut handle = HKEY::default();
        RegOpenKeyExW(
            HKEY_CURRENT_USER,
            &HSTRING::from(key),
            None,
            KEY_NOTIFY,
            &mut handle,
        )
        .ok()?;
        let result = CreateEventW(None, false, false, None).and_then(|event| {
            let result = loop {
                // Armed before reading, so a change in between is not missed.
                let armed = RegNotifyChangeKeyValue(
                    handle,
                    false,
                    REG_NOTIFY_CHANGE_LAST_SET,
                    Some(event),
                    true,
                )
                .ok();
                if armed.is_err() || !changed() {
                    break armed;
                }
                WaitForSingleObject(event, INFINITE);
            };
            let _ = CloseHandle(event);
            result
        });
        let _ = RegCloseKey(handle);
        result
    }
}

#[cfg(all(test, windows))]
mod tests {
    use super::*;
    use std::process::Command;
    use std::sync::mpsc;
    use std::time::Duration;

    /// A scratch key: the real theme settings are never written.
    #[test]
    fn a_registry_change_is_seen_live() {
        let key = format!("Software\\KitTest-{}", std::process::id());
        let set = |value: &str| {
            let status = Command::new("reg")
                .args([
                    "add",
                    &format!("HKCU\\{key}"),
                    "/v",
                    "Light",
                    "/t",
                    "REG_DWORD",
                ])
                .args(["/d", value, "/f"])
                .output()
                .unwrap()
                .status;
            assert!(status.success());
        };
        set("0");
        let (send, seen) = mpsc::channel();
        let watched = key.clone();
        std::thread::spawn(move || {
            watch_key(&watched, || {
                let value = user_dword(&watched, "Light");
                send.send(value).is_ok() && value != Some(1)
            })
        });
        let next = || seen.recv_timeout(Duration::from_secs(10));
        assert_eq!(next(), Ok(Some(0)));
        set("1");
        let after = next();
        let _ = Command::new("reg")
            .args(["delete", &format!("HKCU\\{key}"), "/f"])
            .output();
        assert_eq!(after, Ok(Some(1)));
    }
}
