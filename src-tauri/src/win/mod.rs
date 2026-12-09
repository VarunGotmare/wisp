//! Windows-specific glue. Each module has a no-op fallback on other targets
//! so the pure logic (providers, ranking) still builds and tests anywhere.

pub mod appearance;
pub mod autostart;
#[cfg(windows)]
mod backdrop;
pub mod dragout;
pub mod icons;
pub mod keyhook;
pub mod picker;
pub mod present;
pub mod shell;

/// WebView2 switches shared by every Wisp window (they must all match, as the
/// windows share one browser process). Wisp's windows spend most of their life
/// hidden, and opening one must not wait for Chromium to notice it is visible:
/// without these, a hidden window is treated as occluded and throttled, and
/// its first frame after `ShowWindow` comes late.
/// - the first three are wry's defaults (no mini menu, PDF UI, SmartScreen);
/// - `CalculateNativeWinOcclusion` and the `--disable-*` switches keep hidden
///   pages running at full speed (an idle page costs nothing).
pub const BROWSER_ARGS: &str = "--disable-features=msWebOOUI,msPdfOOUI,msSmartScreenProtection,CalculateNativeWinOcclusion --disable-background-timer-throttling --disable-renderer-backgrounding --disable-backgrounding-occluded-windows --renderer-process-limit=1";

/// Where Windows keeps a special folder. Unlike environment variables, the
/// user's other programs cannot redirect the machine-wide ones.
#[cfg(windows)]
pub fn known_folder(id: &windows::core::GUID) -> Option<std::path::PathBuf> {
    use windows::Win32::System::Com::CoTaskMemFree;
    use windows::Win32::UI::Shell::{SHGetKnownFolderPath, KF_FLAG_DEFAULT};
    // SAFETY: the returned string is read once, then freed.
    unsafe {
        let path = SHGetKnownFolderPath(id, KF_FLAG_DEFAULT, None).ok()?;
        let text = path.to_string().ok();
        CoTaskMemFree(Some(path.0 as *const _));
        text.map(Into::into)
    }
}

/// Initialises COM (single-threaded apartment) for the current thread for as
/// long as the guard lives.
#[cfg(windows)]
pub struct ComGuard(bool);

#[cfg(windows)]
impl ComGuard {
    pub fn new() -> Self {
        use windows::Win32::System::Com::{CoInitializeEx, COINIT_APARTMENTTHREADED};
        // S_OK / S_FALSE both need a matching CoUninitialize; a different
        // apartment mode (RPC_E_CHANGED_MODE) means COM is already usable.
        let hr = unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED) };
        Self(hr.is_ok())
    }
}

#[cfg(windows)]
impl Drop for ComGuard {
    fn drop(&mut self) {
        if self.0 {
            unsafe { windows::Win32::System::Com::CoUninitialize() };
        }
    }
}
