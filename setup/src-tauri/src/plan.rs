//! The parts of setup that are plain logic: which folders it accepts, the
//! installer's command line, and how far along the install looks.

use std::path::Path;

/// Wisp's folder name, added to a picked parent folder.
pub const APP_DIR: &str = "Wisp";

/// A folder Wisp may be installed to, or why not: an absolute path on a local
/// drive letter (`C:\...`), never a share, a device path or `..`, and nothing
/// that would break the installer's `/D=` (quotes and the like).
pub fn check_dir(raw: &str) -> Result<String, String> {
    let dir = raw.trim().trim_end_matches(['\\', '/']).replace('/', "\\");
    let b = dir.as_bytes();
    if b.len() < 4 || !b[0].is_ascii_alphabetic() || b[1] != b':' || b[2] != b'\\' {
        return Err("Pick a folder on this PC, like C:\\Program Files\\Wisp.".into());
    }
    if dir.len() > 200 {
        return Err("That path is too long.".into());
    }
    let rest = &dir[3..];
    if rest.chars().any(|c| matches!(c, '"' | '<' | '>' | '|' | '?' | '*' | ':' | ',' | ';' | '%') || c.is_control())
    {
        return Err("That path has characters Wisp Setup can't use (like \" , ; %).".into());
    }
    if rest.split('\\').any(|part| part.is_empty() || part == "." || part == ".." || part.ends_with(['.', ' '])) {
        return Err("That path isn't a plain folder path.".into());
    }
    let mut dir = dir;
    dir[..1].make_ascii_uppercase();
    Ok(dir)
}

/// The folder a picked parent becomes: `D:\Apps` → `D:\Apps\Wisp`.
pub fn with_app_dir(picked: &Path) -> String {
    let s = picked.to_string_lossy();
    let s = s.trim_end_matches('\\');
    let last = s.rsplit('\\').next().unwrap_or("");
    if last.eq_ignore_ascii_case(APP_DIR) {
        s.to_string()
    } else {
        format!("{s}\\{APP_DIR}")
    }
}

/// Arguments for the silent NSIS installer. `/D=` must be last and unquoted
/// (NSIS takes the rest of the line), so `dir` must have passed `check_dir`.
pub fn installer_args(status: &Path, desktop: bool, dir: &str) -> String {
    let mut args = format!("/S /WISPSTATUS=\"{}\"", status.display());
    if !desktop {
        args.push_str(" /WISPNODESKTOP");
    }
    args.push_str(" /D=");
    args.push_str(dir);
    args
}

/// What the installer hooks have written to the status file so far.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Stage {
    /// Nothing yet: UAC, unpacking, removing an old Kit.
    Starting,
    /// `copy`: NSIS_HOOK_PREINSTALL is done, files are going in.
    Copying,
    /// `done`: NSIS_HOOK_POSTINSTALL ran, shortcuts are made.
    Finishing,
}

/// The last stage named in the status file's text.
pub fn stage_of(status: &str) -> Stage {
    status.lines().fold(Stage::Starting, |stage, line| {
        stage.max(match line.trim() {
            "copy" => Stage::Copying,
            "done" => Stage::Finishing,
            _ => Stage::Starting,
        })
    })
}

/// Bytes of the new `wisp.exe` written so far. A reinstall starts with the
/// old exe in place: its size doesn't count until the installer truncates it
/// (the size drops), then the new file grows from there.
#[derive(Debug, Default)]
pub struct CopyMeter {
    started_empty: Option<bool>,
    last: u64,
    rewriting: bool,
}

impl CopyMeter {
    /// `size` of the exe now (0 if missing); returns the bytes copied.
    pub fn observe(&mut self, size: u64) -> u64 {
        let empty = *self.started_empty.get_or_insert(size == 0);
        if size < self.last {
            self.rewriting = true;
        }
        self.last = size;
        if empty || self.rewriting {
            size
        } else {
            0
        }
    }
}

/// Percent and step label while the installer runs. Never 100 until it exits.
pub fn estimate(stage: Stage, copied: u64, payload: u64, ticks: u32) -> (f64, &'static str) {
    match stage {
        // Creep so the bar is alive while Windows asks and NSIS unpacks.
        Stage::Starting => ((2.0 + ticks as f64 * 0.4).min(10.0), "Checking for an older Wisp"),
        Stage::Copying => {
            let frac = (copied as f64 / payload.max(1) as f64).min(1.0);
            if frac >= 1.0 {
                (90.0, "Adding Start menu entry")
            } else {
                (12.0 + 76.0 * frac, "Copying files")
            }
        }
        Stage::Finishing => (95.0, "Finishing up"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn accepts_local_absolute_folders() {
        assert_eq!(check_dir(r"C:\Program Files\Wisp").unwrap(), r"C:\Program Files\Wisp");
        assert_eq!(check_dir(r"d:/apps/wisp/").unwrap(), r"D:\apps\wisp");
    }

    #[test]
    fn rejects_shares_relative_and_odd_paths() {
        for bad in [
            r"\\server\share\Wisp",
            r"\\?\C:\Wisp",
            r"Wisp",
            r"C:Wisp",
            r"C:\",
            r"C:\a\..\Windows",
            r#"C:\Wisp" /S"#,
            r"C:\Wisp\x:y",
            r"C:\Wisp\\twice",
            r"C:\Wisp\trailing.",
        ] {
            assert!(check_dir(bad).is_err(), "{bad}");
        }
    }

    #[test]
    fn picked_parent_gets_the_app_folder() {
        assert_eq!(with_app_dir(Path::new(r"D:\Apps")), r"D:\Apps\Wisp");
        assert_eq!(with_app_dir(Path::new(r"D:\Apps\wisp")), r"D:\Apps\wisp");
    }

    #[test]
    fn install_dir_goes_last_unquoted() {
        let args = installer_args(Path::new(r"C:\Temp\x y\wisp-setup.status"), false, r"C:\Program Files\Wisp");
        assert_eq!(
            args,
            r#"/S /WISPSTATUS="C:\Temp\x y\wisp-setup.status" /WISPNODESKTOP /D=C:\Program Files\Wisp"#
        );
        assert!(!installer_args(Path::new("s"), true, r"C:\W").contains("NODESKTOP"));
    }

    #[test]
    fn stages_only_move_forward() {
        assert_eq!(stage_of(""), Stage::Starting);
        assert_eq!(stage_of("copy\r\n"), Stage::Copying);
        assert_eq!(stage_of("copy\r\ndone\r\n"), Stage::Finishing);
        assert_eq!(stage_of("done\ncopy\n"), Stage::Finishing);
    }

    #[test]
    fn fresh_install_counts_bytes_straight_away() {
        let mut m = CopyMeter::default();
        assert_eq!(m.observe(0), 0);
        assert_eq!(m.observe(500), 500);
    }

    #[test]
    fn reinstall_waits_for_the_old_exe_to_be_replaced() {
        let mut m = CopyMeter::default();
        assert_eq!(m.observe(1000), 0);
        assert_eq!(m.observe(1000), 0);
        assert_eq!(m.observe(10), 10);
        assert_eq!(m.observe(900), 900);
    }

    #[test]
    fn bar_stays_below_full_until_exit() {
        assert!(estimate(Stage::Starting, 0, 10, 1000).0 <= 10.0);
        assert_eq!(estimate(Stage::Copying, 5, 10, 0).0, 50.0);
        assert_eq!(estimate(Stage::Copying, 20, 10, 0).1, "Adding Start menu entry");
        assert!(estimate(Stage::Finishing, 0, 10, 0).0 < 100.0);
    }
}
