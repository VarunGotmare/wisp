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
pub mod shell;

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
