//! The "bit of glass": native Windows acrylic behind the launcher card, with a
//! solid fallback when transparency effects are off or battery saver is on.
//!
//! WebView2 cannot blur the desktop from CSS, so the blur comes from DWM. The
//! window is exactly the card, because DWM paints the whole window rectangle.

use tauri::window::{Effect, EffectsBuilder};
use tauri::WebviewWindow;

/// Square corners and no 1px DWM border around the frameless window.
#[cfg(windows)]
pub fn square_frame(win: &WebviewWindow) {
    use windows::Win32::Graphics::Dwm::{
        DwmSetWindowAttribute, DWMWA_BORDER_COLOR, DWMWA_COLOR_NONE,
        DWMWA_WINDOW_CORNER_PREFERENCE, DWMWCP_DONOTROUND,
    };
    let Ok(hwnd) = win.hwnd() else { return };
    // Tauri may use a different `windows` version, so re-wrap the raw handle.
    let hwnd = windows::Win32::Foundation::HWND(hwnd.0);
    let corner = DWMWCP_DONOTROUND;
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
pub fn square_frame(_win: &WebviewWindow) {}

/// Adds or removes the acrylic backdrop to match the Windows setting.
pub fn apply_glass(win: &WebviewWindow) {
    let effects = glass_enabled().then(|| EffectsBuilder::new().effect(Effect::Acrylic).build());
    if let Err(e) = win.set_effects(effects) {
        log::warn!("acrylic: {e}");
    }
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
