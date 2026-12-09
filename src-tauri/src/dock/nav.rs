//! Reading and steering other programs' file dialogs and Explorer windows.
//! Everything here runs out of process: window messages and COM only.

use super::classify;
use windows::core::{Interface, BOOL, BSTR, PCWSTR};
use windows::Win32::Foundation::{HWND, LPARAM, WPARAM};
use windows::Win32::System::Com::{CoCreateInstance, CLSCTX_ALL};
use windows::Win32::System::Variant::VARIANT;
use windows::Win32::UI::Shell::{IShellWindows, IWebBrowser2, ShellWindows};
use windows::Win32::UI::WindowsAndMessaging::{
    EnumChildWindows, EnumWindows, FindWindowExW, GetAncestor, GetClassNameW, GetDlgItem,
    IsWindowVisible, PostMessageW, SendMessageTimeoutW, BM_CLICK, GA_ROOT, SMTO_ABORTIFHUNG,
    WM_KEYDOWN, WM_KEYUP, WM_SETTEXT,
};

const IDOK: i32 = 1;
/// The filename (or folder) field of a common dialog, and the older layout's.
const FILENAME_IDS: [i32; 2] = [0x47C, 0x480];
const VK_RETURN: usize = 0x0D;

pub fn class_name(hwnd: HWND) -> String {
    let mut buf = [0u16; 128];
    // SAFETY: fills at most the buffer.
    let n = unsafe { GetClassNameW(hwnd, &mut buf) }.max(0) as usize;
    String::from_utf16_lossy(&buf[..n])
}

/// Whether a window has a descendant of this class.
pub fn has_descendant(parent: HWND, class: &str) -> bool {
    struct Search<'a> {
        class: &'a str,
        found: bool,
    }
    unsafe extern "system" fn visit(hwnd: HWND, lparam: LPARAM) -> BOOL {
        // SAFETY: lparam is the `Search` below, alive for the whole call.
        let search = unsafe { &mut *(lparam.0 as *mut Search) };
        if class_name(hwnd) == search.class {
            search.found = true;
            return BOOL(0);
        }
        BOOL(1)
    }
    let mut search = Search {
        class,
        found: false,
    };
    // SAFETY: the callback only touches `search`, which outlives the call.
    unsafe {
        let _ = EnumChildWindows(
            Some(parent),
            Some(visit),
            LPARAM(&mut search as *mut Search as isize),
        );
    }
    search.found
}

/// The first descendant of `parent` with this class, anywhere below it.
fn find_descendant(parent: HWND, class: &str) -> Option<HWND> {
    struct Search<'a> {
        class: &'a str,
        found: Option<HWND>,
    }
    unsafe extern "system" fn visit(hwnd: HWND, lparam: LPARAM) -> BOOL {
        // SAFETY: see `has_descendant`.
        let search = unsafe { &mut *(lparam.0 as *mut Search) };
        if class_name(hwnd) == search.class {
            search.found = Some(hwnd);
            return BOOL(0);
        }
        BOOL(1)
    }
    let mut search = Search { class, found: None };
    // SAFETY: as above.
    unsafe {
        let _ = EnumChildWindows(
            Some(parent),
            Some(visit),
            LPARAM(&mut search as *mut Search as isize),
        );
    }
    search.found
}

fn wide(text: &str) -> Vec<u16> {
    text.encode_utf16().chain(std::iter::once(0)).collect()
}

/// The text box where a dialog takes a file name or folder.
fn filename_edit(dialog: HWND) -> Option<HWND> {
    for id in FILENAME_IDS {
        // SAFETY: plain lookups by control id.
        let Ok(control) = (unsafe { GetDlgItem(Some(dialog), id) }) else {
            continue;
        };
        if class_name(control) == "Edit" {
            return Some(control);
        }
        // The Vista layout wraps it: ComboBoxEx32 > ComboBox > Edit.
        if let Some(edit) = find_descendant(control, "Edit") {
            return Some(edit);
        }
    }
    // Last resort: the first Edit that is not the search box of a view.
    let combo = unsafe {
        FindWindowExW(
            Some(dialog),
            None,
            windows::core::w!("ComboBoxEx32"),
            PCWSTR::null(),
        )
    }
    .ok();
    combo.and_then(|c| find_descendant(c, "Edit"))
}

fn send_text(edit: HWND, text: &str) -> Result<(), String> {
    let text = wide(text);
    let mut result = 0usize;
    // SAFETY: WM_SETTEXT reads a NUL-terminated string that lives through the
    // call; Windows marshals it across processes.
    let sent = unsafe {
        SendMessageTimeoutW(
            edit,
            WM_SETTEXT,
            WPARAM(0),
            LPARAM(text.as_ptr() as isize),
            SMTO_ABORTIFHUNG,
            1500,
            Some(&mut result),
        )
    };
    if sent.0 == 0 {
        return Err("the dialog did not answer".into());
    }
    Ok(())
}

/// Puts `text` in the dialog's filename box, and with `accept` presses its
/// default button. A folder path navigates there; a file path chooses the file.
pub fn dialog_enter(dialog: HWND, text: &str, accept: bool) -> Result<(), String> {
    let edit = filename_edit(dialog).ok_or("could not find the dialog's filename box")?;
    send_text(edit, text)?;
    if !accept {
        return Ok(());
    }
    // SAFETY: posting input to a window of another process.
    unsafe {
        match GetDlgItem(Some(dialog), IDOK) {
            Ok(button) => {
                let mut result = 0usize;
                SendMessageTimeoutW(
                    button,
                    BM_CLICK,
                    WPARAM(0),
                    LPARAM(0),
                    SMTO_ABORTIFHUNG,
                    1500,
                    Some(&mut result),
                );
            }
            Err(_) => {
                let _ = PostMessageW(Some(edit), WM_KEYDOWN, WPARAM(VK_RETURN), LPARAM(0));
                let _ = PostMessageW(Some(edit), WM_KEYUP, WPARAM(VK_RETURN), LPARAM(0xC000_0001));
            }
        }
    }
    Ok(())
}

/// An open Explorer folder.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ExplorerFolder {
    /// The top-level window.
    pub hwnd: isize,
    pub path: String,
}

/// Top-level window handles from the front of the Z-order backwards.
fn z_order() -> Vec<isize> {
    unsafe extern "system" fn visit(hwnd: HWND, lparam: LPARAM) -> BOOL {
        // SAFETY: lparam is the Vec below.
        let list = unsafe { &mut *(lparam.0 as *mut Vec<isize>) };
        list.push(hwnd.0 as isize);
        BOOL(1)
    }
    let mut list = Vec::new();
    // SAFETY: the callback only pushes to `list`.
    unsafe {
        let _ = EnumWindows(Some(visit), LPARAM(&mut list as *mut Vec<isize> as isize));
    }
    list
}

fn root(hwnd: HWND) -> HWND {
    // SAFETY: a pure lookup.
    let root = unsafe { GetAncestor(hwnd, GA_ROOT) };
    if root.0.is_null() {
        hwnd
    } else {
        root
    }
}

/// Folders of the open Explorer windows, the one in front first. Needs COM on
/// the calling thread.
pub fn explorer_folders() -> Vec<ExplorerFolder> {
    let mut found = Vec::new();
    // SAFETY: COM calls on interfaces we own; every failure just skips a window.
    unsafe {
        let Ok(windows) = CoCreateInstance::<_, IShellWindows>(&ShellWindows, None, CLSCTX_ALL)
        else {
            return found;
        };
        let count = windows.Count().unwrap_or(0);
        for i in 0..count {
            let Ok(item) = windows.Item(&VARIANT::from(i)) else {
                continue;
            };
            let Ok(browser) = item.cast::<IWebBrowser2>() else {
                continue;
            };
            let Ok(handle) = browser.HWND() else { continue };
            let tab = HWND(handle.0 as *mut _);
            let top = root(tab);
            if class_name(top) != classify::EXPLORER_CLASS {
                continue;
            }
            // Explorer tabs share one window; only the shown tab counts.
            if tab != top && !IsWindowVisible(tab).as_bool() {
                continue;
            }
            let Ok(url) = browser.LocationURL() else {
                continue;
            };
            if let Some(path) = classify::file_url_to_path(&url.to_string()) {
                found.push(ExplorerFolder {
                    hwnd: top.0 as isize,
                    path,
                });
            }
        }
    }
    let order = z_order();
    let rank = |h: isize| order.iter().position(|o| *o == h).unwrap_or(usize::MAX);
    found.sort_by_key(|f| rank(f.hwnd));
    found
}

/// Sends an Explorer window to a folder.
pub fn explorer_navigate(window: HWND, path: &str) -> Result<(), String> {
    // SAFETY: COM calls on interfaces we own.
    unsafe {
        let windows = CoCreateInstance::<_, IShellWindows>(&ShellWindows, None, CLSCTX_ALL)
            .map_err(|e| e.to_string())?;
        let count = windows.Count().map_err(|e| e.to_string())?;
        let mut best: Option<IWebBrowser2> = None;
        for i in 0..count {
            let Ok(item) = windows.Item(&VARIANT::from(i)) else {
                continue;
            };
            let Ok(browser) = item.cast::<IWebBrowser2>() else {
                continue;
            };
            let Ok(handle) = browser.HWND() else { continue };
            let tab = HWND(handle.0 as *mut _);
            if root(tab) != window {
                continue;
            }
            let shown = tab == window || IsWindowVisible(tab).as_bool();
            if shown || best.is_none() {
                best = Some(browser);
                if shown {
                    break;
                }
            }
        }
        let browser = best.ok_or("that Explorer window is gone")?;
        let target = VARIANT::from(BSTR::from(path));
        let none = VARIANT::default();
        browser
            .Navigate2(&target, Some(&none), Some(&none), Some(&none), Some(&none))
            .map_err(|e| e.to_string())
    }
}
