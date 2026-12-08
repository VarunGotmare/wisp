//! Liquid glass behind the launcher card, with a solid fallback when
//! transparency effects are off or battery saver is on.
//!
//! WebView2 cannot blur the desktop from CSS, so the blur is native: our own
//! backdrop clipped to the card's corners (`backdrop`), or, if that cannot be
//! created, system acrylic with Windows' own 8px corners.

use std::sync::atomic::{AtomicBool, Ordering};
use tauri::window::{Effect, EffectsBuilder};
use tauri::WebviewWindow;

static ROUNDED_BACKDROP: AtomicBool = AtomicBool::new(false);

/// True when the window has the large-radius backdrop of its own.
pub fn rounded_backdrop() -> bool {
    ROUNDED_BACKDROP.load(Ordering::Relaxed)
}

/// Removes the DWM border, then creates the backdrop. Call once, on the UI
/// thread.
#[cfg(windows)]
pub fn setup_frame(win: &WebviewWindow) {
    use windows::Win32::Graphics::Dwm::{
        DwmSetWindowAttribute, DWMWA_BORDER_COLOR, DWMWA_COLOR_NONE,
        DWMWA_WINDOW_CORNER_PREFERENCE, DWMWCP_DONOTROUND, DWMWCP_ROUND,
    };
    let Ok(hwnd) = win.hwnd() else { return };
    // Tauri may use a different `windows` version, so re-wrap the raw handle.
    let hwnd = windows::Win32::Foundation::HWND(hwnd.0);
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
    if rounded_backdrop() {
        super::backdrop::set_visible(enabled);
        return;
    }
    let effects = enabled.then(|| EffectsBuilder::new().effect(Effect::Acrylic).build());
    if let Err(e) = win.set_effects(effects) {
        log::warn!("acrylic: {e}");
    }
}

/// Clips the backdrop to the card the page has drawn (logical px).
pub fn set_card(width: f64, height: f64) {
    #[cfg(windows)]
    super::backdrop::set_card(width as f32, height as f32);
    #[cfg(not(windows))]
    let _ = (width, height);
}

/// Re-fits the backdrop after the window changes size or DPI.
pub fn resized() {
    #[cfg(windows)]
    super::backdrop::update();
}

/// False when "Transparency effects" is off or battery saver is on.
#[cfg(windows)]
pub fn glass_enabled() -> bool {
    use windows::core::w;
    use windows::Win32::System::Power::{GetSystemPowerStatus, SYSTEM_POWER_STATUS};
    use windows::Win32::System::Registry::{RegGetValueW, HKEY_CURRENT_USER, RRF_RT_REG_DWORD};

    let mut value = 1u32;
    let mut size = std::mem::size_of::<u32>() as u32;
    // A missing value leaves the default (on).
    let _ = unsafe {
        RegGetValueW(
            HKEY_CURRENT_USER,
            w!("Software\\Microsoft\\Windows\\CurrentVersion\\Themes\\Personalize"),
            w!("EnableTransparency"),
            RRF_RT_REG_DWORD,
            None,
            Some(&mut value as *mut u32 as *mut _),
            Some(&mut size),
        )
    };
    let mut power = SYSTEM_POWER_STATUS::default();
    let saver = unsafe { GetSystemPowerStatus(&mut power) }.is_ok() && power.SystemStatusFlag == 1;
    value != 0 && !saver
}

#[cfg(not(windows))]
pub fn glass_enabled() -> bool {
    false
}
