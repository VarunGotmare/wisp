//! "Start Kit when I sign in": a value under the user's Run key.
//!
//! The registry is the one source of truth, so Kit never disagrees with Task
//! Manager's Startup tab (which only flips a flag next to the value).

#[cfg(windows)]
mod imp {
    use windows::core::w;
    use windows::Win32::Foundation::ERROR_FILE_NOT_FOUND;
    use windows::Win32::System::Registry::{
        RegCloseKey, RegDeleteValueW, RegOpenKeyExW, RegQueryValueExW, RegSetValueExW, HKEY,
        HKEY_CURRENT_USER, KEY_QUERY_VALUE, KEY_SET_VALUE, REG_SZ,
    };

    const RUN: windows::core::PCWSTR = w!(r"Software\Microsoft\Windows\CurrentVersion\Run");
    const NAME: windows::core::PCWSTR = w!("Kit");

    fn open(access: windows::Win32::System::Registry::REG_SAM_FLAGS) -> Result<HKEY, String> {
        let mut key = HKEY::default();
        // SAFETY: `key` is only used until it is closed below.
        unsafe { RegOpenKeyExW(HKEY_CURRENT_USER, RUN, None, access, &mut key) }
            .ok()
            .map_err(|e| e.to_string())?;
        Ok(key)
    }

    pub fn is_enabled() -> bool {
        let Ok(key) = open(KEY_QUERY_VALUE) else {
            return false;
        };
        // SAFETY: a size-only query; no buffer is written.
        let found = unsafe { RegQueryValueExW(key, NAME, None, None, None, None) }.is_ok();
        let _ = unsafe { RegCloseKey(key) };
        found
    }

    pub fn set(enabled: bool) -> Result<(), String> {
        let key = open(KEY_SET_VALUE)?;
        let result = if enabled {
            let exe = std::env::current_exe().map_err(|e| e.to_string())?;
            // Quoted, because Program Files has a space.
            let command = format!("\"{}\"", exe.display());
            let bytes: Vec<u8> = command
                .encode_utf16()
                .chain([0u16])
                .flat_map(|c| c.to_le_bytes())
                .collect();
            // SAFETY: `bytes` is a NUL-terminated UTF-16 string.
            unsafe { RegSetValueExW(key, NAME, None, REG_SZ, Some(&bytes)) }
                .ok()
                .map_err(|e| e.to_string())
        } else {
            // SAFETY: plain call on an open key.
            let status = unsafe { RegDeleteValueW(key, NAME) };
            if status == ERROR_FILE_NOT_FOUND {
                Ok(())
            } else {
                status.ok().map_err(|e| e.to_string())
            }
        };
        let _ = unsafe { RegCloseKey(key) };
        result
    }
}

#[cfg(windows)]
pub use imp::{is_enabled, set};

#[cfg(not(windows))]
pub fn is_enabled() -> bool {
    false
}

#[cfg(not(windows))]
pub fn set(_enabled: bool) -> Result<(), String> {
    Err("not supported on this platform".into())
}
