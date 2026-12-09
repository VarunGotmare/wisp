//! Reading and steering other programs' file dialogs and Explorer windows.
//! Everything here runs out of process: window messages and COM only.

use super::classify;
use windows::core::{Interface, BOOL, BSTR, PCWSTR};
use windows::Win32::Foundation::{HWND, LPARAM, WPARAM};
use windows::Win32::Storage::FileSystem::GetDriveTypeW;
use windows::Win32::System::Com::{CoCreateInstance, CLSCTX_ALL};
use windows::Win32::System::Variant::VARIANT;
use windows::Win32::UI::Input::KeyboardAndMouse::IsWindowEnabled;
use windows::Win32::UI::Shell::{IShellWindows, IWebBrowser2, ShellWindows};
use windows::Win32::UI::WindowsAndMessaging::{
    EnumChildWindows, EnumWindows, FindWindowExW, GetAncestor, GetClassNameW, GetDlgItem, GetParent,
    IsWindowVisible, PostMessageW, SendMessageTimeoutW, WM_GETTEXT, BM_CLICK, GA_ROOT, SMTO_ABORTIFHUNG,
    WM_KEYDOWN, WM_KEYUP, WM_SETTEXT,
};

const IDOK: i32 = 1;
/// The filename (or folder) field of a common dialog, and the older layout's.
const FILENAME_IDS: [i32; 2] = [0x47C, 0x480];
const VK_RETURN: usize = 0x0D;
/// `GetDriveType` for a network drive.
const DRIVE_REMOTE: u32 = 4;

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
    // Newer Windows 11 builds host the whole dialog body in a DirectUI view:
    // the filename box is the visible, enabled Edit of a ComboBox inside it
    // (the address bar and search box sit outside).
    if let Some(edit) = dui_view(dialog).and_then(filename_combo_edit) {
        return Some(edit);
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

/// The first visible, enabled Edit below `parent` whose own parent is a ComboBox.
fn filename_combo_edit(parent: HWND) -> Option<HWND> {
    unsafe extern "system" fn visit(hwnd: HWND, lparam: LPARAM) -> BOOL {
        // SAFETY: lparam is the Option below, alive for the whole call.
        let found = unsafe { &mut *(lparam.0 as *mut Option<HWND>) };
        // SAFETY: plain window queries.
        let fits = class_name(hwnd) == "Edit"
            && unsafe { IsWindowVisible(hwnd).as_bool() && IsWindowEnabled(hwnd).as_bool() }
            && unsafe { GetParent(hwnd) }.is_ok_and(|p| class_name(p) == "ComboBox");
        if fits {
            *found = Some(hwnd);
            return BOOL(0);
        }
        BOOL(1)
    }
    let mut found: Option<HWND> = None;
    // SAFETY: the callback only touches `found`, which outlives the call.
    unsafe {
        let _ = EnumChildWindows(Some(parent), Some(visit), LPARAM(&mut found as *mut Option<HWND> as isize));
    }
    found
}

/// The text in a box, up to `max` UTF-16 units.
fn read_text(edit: HWND, max: usize) -> Option<String> {
    let mut buf = vec![0u16; max + 1];
    let mut n = 0usize;
    // SAFETY: WM_GETTEXT writes at most `buf.len()` units into our buffer;
    // Windows marshals it across processes. A hung dialog times out.
    let sent = unsafe {
        SendMessageTimeoutW(
            edit,
            WM_GETTEXT,
            WPARAM(buf.len()),
            LPARAM(buf.as_mut_ptr() as isize),
            SMTO_ABORTIFHUNG,
            1500,
            Some(&mut n),
        )
    };
    if sent.0 == 0 {
        return None;
    }
    Some(String::from_utf16_lossy(&buf[..n.min(max)]))
}

/// Types `text` into the box and reads it back: an error means the box did not
/// take it (wrong control, hung dialog), and nothing must be pressed.
fn send_text(edit: HWND, text: &str) -> Result<(), String> {
    set_text(edit, text)?;
    // One unit more than we wrote, so a longer text cannot pass for a match.
    let len = text.encode_utf16().count();
    if read_text(edit, len + 1).as_deref() != Some(text) {
        return Err("the dialog's filename box did not take the text".into());
    }
    Ok(())
}

fn set_text(edit: HWND, text: &str) -> Result<(), String> {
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

/// The DirectUI view that holds the body of a Windows 11 file dialog.
fn dui_view(dialog: HWND) -> Option<HWND> {
    // SAFETY: a plain lookup.
    unsafe { FindWindowExW(Some(dialog), None, windows::core::w!("DUIViewWndClassName"), PCWSTR::null()) }.ok()
}

/// The default button's caption without accelerator or ellipsis, lowercase
/// (`open`, `save`, `select folder`).
fn default_button_label(dialog: HWND) -> Option<String> {
    // SAFETY: fills at most the buffer.
    let button = unsafe { GetDlgItem(Some(dialog), IDOK) }.ok()?;
    let mut buf = [0u16; 64];
    let mut n = 0usize;
    // SAFETY: WM_GETTEXT writes at most `buf.len()` units into our buffer;
    // Windows marshals it across processes. A hung dialog times out.
    let sent = unsafe {
        SendMessageTimeoutW(
            button,
            WM_GETTEXT,
            WPARAM(buf.len()),
            LPARAM(buf.as_mut_ptr() as isize),
            SMTO_ABORTIFHUNG,
            1000,
            Some(&mut n),
        )
    };
    if sent.0 == 0 {
        return None;
    }
    let n = n.min(buf.len());
    let label = String::from_utf16_lossy(&buf[..n]);
    Some(label.replace('&', "").trim_end_matches(['…', '.']).trim().to_lowercase())
}

/// What pressing the default button would do in this dialog.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DialogKind {
    /// An Open dialog: Enter on a file chooses it.
    Open,
    /// A Save dialog: Enter on a file would pick it as the name to overwrite.
    Save,
    /// A folder picker, or a dialog we cannot tell (other languages, an
    /// unfamiliar layout): Enter might accept what is in the box, so it is
    /// never pressed.
    Other,
}

/// Only the English captions settle it; anything else fails closed.
pub fn dialog_kind(dialog: HWND) -> DialogKind {
    match default_button_label(dialog).as_deref() {
        Some("open") => DialogKind::Open,
        Some("save") => DialogKind::Save,
        _ => DialogKind::Other,
    }
}

fn press_default(dialog: HWND, edit: HWND) {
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
}

/// Puts `text` in the dialog's filename box and leaves it there for the user.
pub fn dialog_fill(dialog: HWND, text: &str) -> Result<(), String> {
    let edit = filename_edit(dialog).ok_or("could not find the dialog's filename box")?;
    send_text(edit, text)
}

/// Takes the dialog to an existing folder. In an Open or Save dialog a folder
/// path plus Enter navigates there; in a folder picker (or a dialog we cannot
/// identify) it could choose the folder, so there the path is only typed in
/// and the user confirms. Returns
/// whether the dialog moved on its own.
pub fn dialog_navigate(dialog: HWND, folder: &str) -> Result<bool, String> {
    let edit = filename_edit(dialog).ok_or("could not find the dialog's filename box")?;
    send_text(edit, folder)?;
    if dialog_kind(dialog) == DialogKind::Other {
        return Ok(false);
    }
    press_default(dialog, edit);
    Ok(true)
}

/// Chooses `path`, a file the user picked on purpose (Shift+Enter): only in an
/// Open dialog. A Save dialog would take it as the name to overwrite and a
/// folder picker has no use for a file, so there the path is only typed in.
/// Returns whether the file was chosen.
pub fn dialog_choose_file(dialog: HWND, path: &str) -> Result<bool, String> {
    let edit = filename_edit(dialog).ok_or("could not find the dialog's filename box")?;
    send_text(edit, path)?;
    if dialog_kind(dialog) != DialogKind::Open {
        return Ok(false);
    }
    press_default(dialog, edit);
    Ok(true)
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

/// A mapped network drive: asking the disk about it can block on the server.
pub fn is_remote_drive(path: &str) -> bool {
    let b = path.as_bytes();
    if b.len() < 2 || !b[0].is_ascii_alphabetic() || b[1] != b':' {
        return false;
    }
    let root = wide(&format!("{}:\\", b[0] as char));
    // SAFETY: a plain query on a NUL-terminated root path.
    unsafe { GetDriveTypeW(PCWSTR(root.as_ptr())) == DRIVE_REMOTE }
}
