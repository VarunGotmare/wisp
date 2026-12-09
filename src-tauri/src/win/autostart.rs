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
        HKEY_CURRENT_USER, KEY_QUERY_VALUE, KEY_SET_VALUE, REG_SZ, REG_VALUE_TYPE,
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

    /// The Run value Kit writes for this exe (quoted, because Program Files has
    /// a space).
    fn command() -> Result<String, String> {
        let exe = std::env::current_exe().map_err(|e| e.to_string())?;
        Ok(format!("\"{}\"", exe.display()))
    }

    /// On only if the value runs *this* exe: a leftover entry from another
    /// install (or someone else's value under the name) is not "enabled".
    pub fn is_enabled() -> bool {
        let Ok(key) = open(KEY_QUERY_VALUE) else {
            return false;
        };
        let mut buf = [0u8; 2 * 1024];
        let mut len = buf.len() as u32;
        let mut kind = REG_VALUE_TYPE::default();
        // SAFETY: `buf` and `len` describe the same writable buffer.
        let read = unsafe {
            RegQueryValueExW(key, NAME, None, Some(&mut kind), Some(buf.as_mut_ptr()), Some(&mut len))
        };
        let _ = unsafe { RegCloseKey(key) };
        if read.is_err() || kind != REG_SZ {
            return false;
        }
        let units: Vec<u16> = buf[..len as usize]
            .chunks_exact(2)
            .map(|c| u16::from_le_bytes([c[0], c[1]]))
            .take_while(|&c| c != 0)
            .collect();
        match command() {
            Ok(want) => String::from_utf16_lossy(&units).eq_ignore_ascii_case(&want),
            Err(_) => false,
        }
    }

    pub fn set(enabled: bool) -> Result<(), String> {
        let key = open(KEY_SET_VALUE)?;
        let result = if enabled {
            let command = command()?;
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
