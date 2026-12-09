//! The pure logic of the docked bar: which windows get one, where it sits, and
//! how paths are read and written. No Win32 calls, so it tests anywhere.

/// The windows that get a bar.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub enum TargetKind {
    /// A common Open / Save / Browse-for-folder dialog.
    Dialog,
    /// A File Explorer window.
    Explorer,
}

pub const DIALOG_CLASS: &str = "#32770";
pub const EXPLORER_CLASS: &str = "CabinetWClass";
/// The file list: a dialog is a file dialog when it contains one. (Task
/// dialogs are `#32770` too, and have a `DirectUIHWND` but no shell view.)
pub const SHELL_VIEW_CLASS: &str = "SHELLDLL_DefView";

/// What a top-level window is, from its class and whether it holds a shell view.
pub fn kind_of(class: &str, has_shell_view: bool) -> Option<TargetKind> {
    match class {
        EXPLORER_CLASS => Some(TargetKind::Explorer),
        DIALOG_CLASS if has_shell_view => Some(TargetKind::Dialog),
        _ => None,
    }
}

/// A dialog that might become a file dialog once it has built its controls.
pub fn may_become_file_dialog(class: &str) -> bool {
    class == DIALOG_CLASS
}

/// Whether the activation key may be taken, given the class of the control
/// that has the keyboard. Only controls known not to take text qualify, so
/// typing into the filename box, address bar, search box or a rename box (and
/// anything Wisp does not recognise) is never touched.
pub fn focus_allows_activation(class: &str) -> bool {
    matches!(
        class,
        "DirectUIHWND"
            | "SysListView32"
            | "SysTreeView32"
            | "SHELLDLL_DefView"
            | "NamespaceTreeControl"
            | "CtrlNotifySink"
            | "DUIViewWndClassName"
            | "ShellTabWindowClass"
            | "CabinetWClass"
            | "#32770"
            | "Button"
            | "ToolbarWindow32"
    )
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Rect {
    pub left: i32,
    pub top: i32,
    pub right: i32,
    pub bottom: i32,
}

impl Rect {
    pub fn width(self) -> i32 {
        self.right - self.left
    }
}

/// Logical sizes of the bar.
pub const BAR_WIDTH_CAP: f64 = 500.0;
pub const EXPLORER_WIDTH_CAP: f64 = 440.0;
pub const GAP: f64 = 6.0;
pub const EXPLORER_MARGIN: f64 = 14.0;
pub const MIN_WIDTH: f64 = 260.0;

/// Where the bar window goes: x, y, width, height in physical pixels.
///
/// `total_h` is the whole window (results list on top of the bar) and `bar_h`
/// the bar at its foot. The foot stays put as the list grows, so the list pops
/// up and away.
pub fn place(
    kind: TargetKind,
    target: Rect,
    work: Rect,
    scale: f64,
    total_h: i32,
    bar_h: i32,
) -> (i32, i32, i32, i32) {
    let px = |v: f64| (v * scale).round() as i32;
    let cap = px(match kind {
        TargetKind::Dialog => BAR_WIDTH_CAP,
        TargetKind::Explorer => EXPLORER_WIDTH_CAP,
    });
    let margin = px(EXPLORER_MARGIN);
    let width = cap
        .min(
            target.width()
                - if kind == TargetKind::Explorer {
                    2 * margin
                } else {
                    0
                },
        )
        .max(px(MIN_WIDTH).min(cap));
    let total_h = total_h.max(bar_h);
    let (x, foot) = match kind {
        TargetKind::Dialog => {
            let x = target.left + (target.width() - width) / 2;
            let below = target.bottom + px(GAP) + bar_h;
            // No room under the dialog (it touches the screen edge): sit
            // inside its lower edge instead.
            let foot = if below <= work.bottom {
                below
            } else {
                target.bottom - px(GAP)
            };
            (x, foot)
        }
        TargetKind::Explorer => (target.right - width - margin, target.bottom - margin),
    };
    let x = x.clamp(work.left, (work.right - width).max(work.left));
    // The list must stay on screen too.
    let y = (foot - total_h).max(work.top);
    (x, y, width, foot - y)
}

/// `file:///C:/Users/a%20b` (an Explorer window's `LocationURL`) as a Windows
/// path. Anything that is not a file location (This PC, Control Panel) is None.
pub fn file_url_to_path(url: &str) -> Option<String> {
    let rest = url.strip_prefix("file://")?;
    let (host, path) = match rest.find('/') {
        Some(i) => (&rest[..i], &rest[i + 1..]),
        None => (rest, ""),
    };
    let path = percent_decode(path)?.replace('/', "\\");
    let out = if host.is_empty() || host.eq_ignore_ascii_case("localhost") {
        path
    } else {
        format!("\\\\{host}\\{path}")
    };
    let drive = out.as_bytes().get(1) == Some(&b':') && out.as_bytes()[0].is_ascii_alphabetic();
    (drive || out.starts_with("\\\\")).then_some(out)
}

fn percent_decode(text: &str) -> Option<String> {
    let bytes = text.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%' {
            let hex = text.get(i + 1..i + 3)?;
            out.push(u8::from_str_radix(hex, 16).ok()?);
            i += 3;
        } else {
            out.push(bytes[i]);
            i += 1;
        }
    }
    String::from_utf8(out).ok()
}

/// A drive-absolute (`C:\x`) or network (`\\server\share\x`) path and nothing
/// else: no `shell:` or URL, no `\\?\` or `\\.\` device namespace, no `..`
/// segment, and no `:` past the drive letter (alternate data streams). `/`
/// counts as a separator everywhere.
pub fn is_plain_path(path: &str) -> bool {
    let norm = path.replace('/', r"\");
    let b = norm.as_bytes();
    let drive = b.len() >= 3 && b[0].is_ascii_alphabetic() && b[1] == b':' && b[2] == b'\\';
    let unc = norm.len() > 2
        && norm.starts_with(r"\\")
        && !norm.starts_with(r"\\?\")
        && !norm.starts_with(r"\\.\");
    let after_drive = if drive { &norm[2..] } else { &norm[..] };
    (drive || unc)
        && !after_drive.contains(':')
        && !norm.contains(['\0', '\n', '\r', '<', '>', '|', '"', '*', '?'])
        && !norm.split('\\').any(|part| part == "..")
}

/// A network path: looking at it (even `is_dir`) can block and sign in to a
/// server.
pub fn is_unc(path: &str) -> bool {
    path.starts_with(r"\\")
}

/// The folder a path lives in; a drive root for `C:\x.txt`.
pub fn parent_folder(path: &str) -> Option<String> {
    let trimmed = path.trim_end_matches('\\');
    let (parent, name) = trimmed.rsplit_once('\\')?;
    if name.is_empty() {
        return None;
    }
    // `C:` alone is the current directory of the drive, not its root.
    Some(if parent.ends_with(':') {
        format!("{parent}\\")
    } else {
        parent.to_string()
    })
}

/// The last component, for putting a file name into a dialog.
pub fn file_name(path: &str) -> &str {
    path.trim_end_matches('\\')
        .rsplit('\\')
        .next()
        .unwrap_or(path)
}

/// A folder name to show: the last component, or the drive for a root.
pub fn folder_title(path: &str) -> String {
    let trimmed = path.trim_end_matches('\\');
    match trimmed.rsplit_once('\\') {
        Some((_, name)) if !name.is_empty() => name.to_string(),
        _ => trimmed.to_string(),
    }
}

/// The key that opens the bar, as a single printable character: `/` by
/// default. Empty or anything longer turns it off.
pub fn activation_char(setting: &str) -> Option<char> {
    let mut chars = setting.trim().chars();
    let c = chars.next()?;
    (chars.next().is_none() && !c.is_control() && !c.is_alphanumeric() && !c.is_whitespace())
        .then_some(c)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_plain_local_or_network_paths_pass() {
        assert!(is_plain_path(r"C:\Users\a"));
        assert!(is_plain_path(r"d:\"));
        assert!(is_plain_path(r"\\srv\share\x"));
        assert!(!is_plain_path("shell:Downloads"));
        assert!(!is_plain_path("https://example.com"));
        assert!(!is_plain_path(r"\\?\C:\x"));
        assert!(!is_plain_path(r"\\.\pipe\x"));
        assert!(!is_plain_path(r"C:\a\..\b"));
        assert!(!is_plain_path("C:rel"));
        assert!(is_plain_path("C:/Users/a"));
        assert!(!is_plain_path("C:/a/../b"));
        assert!(!is_plain_path(r"C:\a/..\b"));
        assert!(!is_plain_path("//?/C:/x"));
        assert!(!is_plain_path("//./pipe/x"));
        assert!(!is_plain_path(r"C:\a\b.txt:stream"));
        assert!(!is_plain_path(r"\\srv\share\x:s"));
        assert!(!is_plain_path(r"C:\a|b"));
        assert!(is_unc(r"\\srv\share") && !is_unc(r"C:\x"));
    }

    #[test]
    fn recognises_file_dialogs_and_explorer() {
        assert_eq!(kind_of("CabinetWClass", false), Some(TargetKind::Explorer));
        assert_eq!(kind_of("#32770", true), Some(TargetKind::Dialog));
        // Message boxes and task dialogs are #32770 without a shell view.
        assert_eq!(kind_of("#32770", false), None);
        assert_eq!(kind_of("Notepad", true), None);
        assert_eq!(kind_of("Progman", true), None);
        assert!(may_become_file_dialog("#32770"));
        assert!(!may_become_file_dialog("Notepad"));
    }

    #[test]
    fn the_activation_key_only_goes_to_non_text_controls() {
        for ok in ["DirectUIHWND", "SysListView32", "SHELLDLL_DefView"] {
            assert!(focus_allows_activation(ok), "{ok}");
        }
        for text in [
            "Edit",
            "ComboBox",
            "ComboBoxEx32",
            "RichEdit20W",
            "SearchEditBoxWrapperClass",
            "Windows.UI.Input.InputSite.WindowClass",
            "",
        ] {
            assert!(!focus_allows_activation(text), "{text}");
        }
    }

    const SCREEN: Rect = Rect {
        left: 0,
        top: 0,
        right: 1920,
        bottom: 1040,
    };

    fn rect(left: i32, top: i32, right: i32, bottom: i32) -> Rect {
        Rect {
            left,
            top,
            right,
            bottom,
        }
    }

    #[test]
    fn a_dialog_bar_is_centred_below_and_capped() {
        let dialog = rect(400, 200, 1400, 800);
        let (x, y, w, h) = place(TargetKind::Dialog, dialog, SCREEN, 1.0, 44, 44);
        assert_eq!((w, h), (500, 44));
        assert_eq!(x, 400 + (1000 - 500) / 2);
        assert_eq!(y, 800 + 6);
    }

    #[test]
    fn a_narrow_dialog_gets_a_narrower_bar() {
        let dialog = rect(100, 100, 400, 400);
        let (x, _, w, _) = place(TargetKind::Dialog, dialog, SCREEN, 1.0, 44, 44);
        assert_eq!(w, 300);
        assert_eq!(x, 100);
    }

    #[test]
    fn the_results_list_grows_upwards_from_the_bar() {
        let dialog = rect(400, 200, 1400, 800);
        let bar = place(TargetKind::Dialog, dialog, SCREEN, 1.0, 44, 44);
        let tall = place(TargetKind::Dialog, dialog, SCREEN, 1.0, 344, 44);
        // Same foot, taller window.
        assert_eq!(bar.1 + bar.3, tall.1 + tall.3);
        assert_eq!(tall.3, 344);
        assert!(tall.1 < bar.1);
    }

    #[test]
    fn a_dialog_at_the_screen_edge_gets_the_bar_inside() {
        let dialog = rect(400, 500, 1400, 1040);
        let (_, y, _, h) = place(TargetKind::Dialog, dialog, SCREEN, 1.0, 44, 44);
        assert_eq!(y + h, 1040 - 6);
    }

    #[test]
    fn scaling_applies_to_the_width_cap() {
        let dialog = rect(0, 0, 2000, 1000);
        let (_, _, w, _) = place(TargetKind::Dialog, dialog, SCREEN, 1.5, 66, 66);
        assert_eq!(w, 750);
    }

    #[test]
    fn an_explorer_bar_sits_bottom_right_inside() {
        let window = rect(100, 100, 1300, 900);
        let (x, y, w, h) = place(TargetKind::Explorer, window, SCREEN, 1.0, 44, 44);
        assert_eq!(w, 440);
        assert_eq!(x + w, 1300 - 14);
        assert_eq!(y + h, 900 - 14);
    }

    #[test]
    fn the_bar_never_leaves_the_screen() {
        let dialog = rect(-300, 200, 700, 800);
        let (x, ..) = place(TargetKind::Dialog, dialog, SCREEN, 1.0, 44, 44);
        assert!(x >= 0);
        let (_, y, ..) = place(
            TargetKind::Explorer,
            rect(0, 0, 800, 200),
            SCREEN,
            1.0,
            600,
            44,
        );
        assert!(y >= 0);
    }

    #[test]
    fn reads_explorer_location_urls() {
        assert_eq!(
            file_url_to_path("file:///C:/Users/a%20b/Docs").as_deref(),
            Some("C:\\Users\\a b\\Docs")
        );
        assert_eq!(
            file_url_to_path("file://server/share/x").as_deref(),
            Some("\\\\server\\share\\x")
        );
        assert_eq!(
            file_url_to_path("file:///D:/caf%C3%A9").as_deref(),
            Some("D:\\café")
        );
        // Not folders on disk.
        assert_eq!(
            file_url_to_path("::{20D04FE0-3AEA-1069-A2D8-08002B30309D}"),
            None
        );
        assert_eq!(file_url_to_path("file:///"), None);
        assert_eq!(file_url_to_path("file:///C:/bad%zz"), None);
    }

    #[test]
    fn splits_paths() {
        assert_eq!(parent_folder("C:\\a\\b.txt").as_deref(), Some("C:\\a"));
        assert_eq!(parent_folder("C:\\b.txt").as_deref(), Some("C:\\"));
        assert_eq!(parent_folder("C:\\a\\b\\").as_deref(), Some("C:\\a"));
        assert_eq!(parent_folder("C:\\"), None);
        assert_eq!(file_name("C:\\a\\b.txt"), "b.txt");
        assert_eq!(folder_title("C:\\a\\Docs\\"), "Docs");
        assert_eq!(folder_title("D:\\"), "D:");
    }

    #[test]
    fn the_activation_key_must_be_one_symbol() {
        assert_eq!(activation_char("/"), Some('/'));
        assert_eq!(activation_char(" ; "), Some(';'));
        assert_eq!(activation_char(""), None);
        assert_eq!(activation_char("//"), None);
        // Letters and digits are for typing.
        assert_eq!(activation_char("a"), None);
        assert_eq!(activation_char("5"), None);
    }
}
