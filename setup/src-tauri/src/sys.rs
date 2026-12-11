//! The Windows calls setup needs: elevation, the registry, the hotkey check
//! and the window's rounded glass.

use std::os::windows::ffi::OsStrExt;
use std::path::Path;
use windows::core::{HSTRING, PCWSTR};
use windows::Win32::Foundation::{CloseHandle, ERROR_CANCELLED, HWND, WAIT_TIMEOUT};
use windows::Win32::System::Registry::{
    RegDeleteKeyValueW, RegGetValueW, RegSetKeyValueW, HKEY, HKEY_CURRENT_USER,
    HKEY_LOCAL_MACHINE, REG_SZ, RRF_RT_REG_DWORD, RRF_RT_REG_SZ,
};
use windows::Win32::System::Threading::{GetExitCodeProcess, WaitForSingleObject};
use windows::Win32::UI::Shell::{
    ShellExecuteExW, SEE_MASK_NOASYNC, SEE_MASK_NOCLOSEPROCESS, SHELLEXECUTEINFOW,
};
use windows::Win32::UI::WindowsAndMessaging::SW_HIDE;

/// Tauri's NSIS uninstall entry for Wisp (product name "Wisp", 64-bit view).
const UNINSTALL_KEY: &str = r"Software\Microsoft\Windows\CurrentVersion\Uninstall\Wisp";
const RUN_KEY: &str = r"Software\Microsoft\Windows\CurrentVersion\Run";
const PERSONALIZE: &str = r"Software\Microsoft\Windows\CurrentVersion\Themes\Personalize";

fn wide(s: &std::ffi::OsStr) -> Vec<u16> {
    s.encode_wide().chain(Some(0)).collect()
}

fn reg_string(root: HKEY, key: &str, name: &str) -> Option<String> {
    let (key, name) = (HSTRING::from(key), HSTRING::from(name));
    let mut buf = vec![0u16; 1024];
    let mut len = (buf.len() * 2) as u32;
    // SAFETY: `buf` and `len` describe the same writable buffer.
    let res = unsafe {
        RegGetValueW(root, &key, &name, RRF_RT_REG_SZ, None, Some(buf.as_mut_ptr().cast()), Some(&mut len))
    };
    if res.is_err() {
        return None;
    }
    let units = &buf[..(len as usize / 2)];
    let end = units.iter().position(|&c| c == 0).unwrap_or(units.len());
    Some(String::from_utf16_lossy(&units[..end]))
}

fn reg_dword(root: HKEY, key: &str, name: &str) -> Option<u32> {
    let (key, name) = (HSTRING::from(key), HSTRING::from(name));
    let mut value = 0u32;
    let mut len = 4u32;
    // SAFETY: `value` is a writable DWORD and `len` its size.
    let res = unsafe {
        RegGetValueW(root, &key, &name, RRF_RT_REG_DWORD, None, Some((&mut value as *mut u32).cast()), Some(&mut len))
    };
    res.is_ok().then_some(value)
}

/// Where Wisp is installed and its version, from its uninstall entry.
pub fn installed() -> Option<(String, String)> {
    reg_string(HKEY_LOCAL_MACHINE, UNINSTALL_KEY, "DisplayName")?;
    let dir = reg_string(HKEY_LOCAL_MACHINE, UNINSTALL_KEY, "InstallLocation")?;
    let dir = dir.trim().trim_matches('"').trim_end_matches('\\').to_string();
    let version = reg_string(HKEY_LOCAL_MACHINE, UNINSTALL_KEY, "DisplayVersion").unwrap_or_default();
    (!dir.is_empty()).then_some((dir, version))
}

/// 64-bit Program Files, as Windows names it.
pub fn program_files() -> Option<String> {
    reg_string(HKEY_LOCAL_MACHINE, r"Software\Microsoft\Windows\CurrentVersion", "ProgramFilesDir")
}

/// "Start Wisp when I sign in": the same value Wisp's own setting writes
/// (win/autostart.rs), under the signed-in user. `None` removes it.
pub fn set_autostart(exe: Option<&Path>) -> Result<(), String> {
    let key = HSTRING::from(RUN_KEY);
    let name = HSTRING::from("Wisp");
    let res = match exe {
        Some(exe) => {
            let data: Vec<u16> = format!("\"{}\"", exe.display()).encode_utf16().chain(Some(0)).collect();
            // SAFETY: `data` is a NUL-terminated UTF-16 string of the given byte length.
            unsafe {
                RegSetKeyValueW(HKEY_CURRENT_USER, &key, &name, REG_SZ.0, Some(data.as_ptr().cast()), (data.len() * 2) as u32)
            }
        }
        // SAFETY: plain registry call with valid strings.
        None => match unsafe { RegDeleteKeyValueW(HKEY_CURRENT_USER, &key, &name) } {
            r if r.0 == 2 => return Ok(()), // ERROR_FILE_NOT_FOUND: already off
            r => r,
        },
    };
    res.ok().map_err(|e| format!("Couldn't set Start with Windows: {e}"))
}

/// True if this is a drive inside the PC (`C:\`), not a network, removable or
/// optical one.
pub fn is_fixed_drive(root: &str) -> bool {
    use windows::Win32::Storage::FileSystem::GetDriveTypeW;
    const DRIVE_FIXED: u32 = 3;
    // SAFETY: a NUL-terminated path.
    unsafe { GetDriveTypeW(&HSTRING::from(root)) == DRIVE_FIXED }
}

/// Alt+Space can be registered (and is released straight away).
pub fn alt_space_free() -> bool {
    use windows::Win32::UI::Input::KeyboardAndMouse::{
        RegisterHotKey, UnregisterHotKey, MOD_ALT, MOD_NOREPEAT, VK_SPACE,
    };
    const ID: i32 = 0x5717;
    // SAFETY: a thread hotkey, unregistered before returning.
    unsafe {
        if RegisterHotKey(None, ID, MOD_ALT | MOD_NOREPEAT, VK_SPACE.0 as u32).is_err() {
            return false;
        }
        let _ = UnregisterHotKey(None, ID);
    }
    true
}

pub fn transparency_on() -> bool {
    reg_dword(HKEY_CURRENT_USER, PERSONALIZE, "EnableTransparency").unwrap_or(1) != 0
}

pub enum RunError {
    Cancelled,
    Other(String),
}

/// ShellExecuteEx "runas": UAC once, then the process runs hidden.
pub fn run_elevated(exe: &Path, args: &str, mut tick: impl FnMut()) -> Result<u32, RunError> {
    let file = wide(exe.as_os_str());
    let params = wide(args.as_ref());
    let verb = wide("runas".as_ref());
    let mut info = SHELLEXECUTEINFOW {
        cbSize: std::mem::size_of::<SHELLEXECUTEINFOW>() as u32,
        fMask: SEE_MASK_NOCLOSEPROCESS | SEE_MASK_NOASYNC,
        lpVerb: PCWSTR(verb.as_ptr()),
        lpFile: PCWSTR(file.as_ptr()),
        lpParameters: PCWSTR(params.as_ptr()),
        nShow: SW_HIDE.0,
        ..Default::default()
    };
    // SAFETY: every pointer in `info` outlives the call.
    if let Err(e) = unsafe { ShellExecuteExW(&mut info) } {
        return Err(if e.code() == ERROR_CANCELLED.to_hresult() {
            RunError::Cancelled
        } else {
            RunError::Other(e.message())
        });
    }
    let process = info.hProcess;
    if process.is_invalid() {
        return Err(RunError::Other("no process".into()));
    }
    loop {
        tick();
        // SAFETY: `process` is open until CloseHandle below.
        if unsafe { WaitForSingleObject(process, 200) } != WAIT_TIMEOUT {
            break;
        }
    }
    let mut code = 1u32;
    // SAFETY: as above.
    unsafe {
        let _ = GetExitCodeProcess(process, &mut code);
        let _ = CloseHandle(process);
    }
    Ok(code)
}

/// Rounded glass behind the card (Wisp's own backdrop), no DWM border.
/// Returns whether the backdrop is there (else the page draws a solid card).
pub fn setup_frame(win: &tauri::WebviewWindow, glass: bool) -> bool {
    use windows::Win32::Graphics::Dwm::{
        DwmSetWindowAttribute, DWMWA_BORDER_COLOR, DWMWA_COLOR_NONE, DWMWA_WINDOW_CORNER_PREFERENCE,
        DWMWCP_DONOTROUND, DWMWCP_ROUND,
    };
    let Ok(raw) = win.hwnd() else { return false };
    let hwnd = HWND(raw.0);
    let ok = crate::backdrop::install(hwnd).is_ok();
    if ok {
        crate::backdrop::set_visible(hwnd, glass);
    }
    // Without the backdrop, Windows' own (smaller) rounded corners.
    let corner = if ok { DWMWCP_DONOTROUND } else { DWMWCP_ROUND };
    let border = DWMWA_COLOR_NONE;
    // SAFETY: attribute values of the documented sizes.
    unsafe {
        let _ = DwmSetWindowAttribute(hwnd, DWMWA_WINDOW_CORNER_PREFERENCE, &corner as *const _ as *const _, 4);
        let _ = DwmSetWindowAttribute(hwnd, DWMWA_BORDER_COLOR, &border as *const _ as *const _, 4);
    }
    ok
}
