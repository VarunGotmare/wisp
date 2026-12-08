//! Windows-specific glue. Each module has a no-op fallback on other targets
//! so the pure logic (providers, ranking) still builds and tests anywhere.

pub mod appearance;
#[cfg(windows)]
mod backdrop;
pub mod icons;
pub mod shell;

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
