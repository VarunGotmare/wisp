//! Launching things and running system commands.

use crate::providers::system::SystemCommand;

/// Packaged (UWP / Store) apps from `shell:AppsFolder`, as `(name, AUMID)`.
#[cfg(windows)]
pub fn store_apps() -> Vec<(String, String)> {
    use windows::core::w;
    use windows::Win32::UI::Shell::{
        BHID_EnumItems, IEnumShellItems, IShellItem, SHCreateItemFromParsingName,
        SIGDN_NORMALDISPLAY, SIGDN_PARENTRELATIVEPARSING,
    };

    let _com = super::ComGuard::new();
    let mut out = Vec::new();
    unsafe {
        let Ok(folder) =
            SHCreateItemFromParsingName::<_, _, IShellItem>(w!("shell:AppsFolder"), None)
        else {
            return out;
        };
        let Ok(items) = folder.BindToHandler::<_, IEnumShellItems>(None, &BHID_EnumItems) else {
            return out;
        };
        loop {
            let mut batch = [None];
            let mut fetched = 0u32;
            if items.Next(&mut batch, Some(&mut fetched)).is_err() || fetched == 0 {
                break;
            }
            let Some(item) = batch[0].take() else { break };
            let (Some(name), Some(id)) = (
                display_name(&item, SIGDN_NORMALDISPLAY),
                display_name(&item, SIGDN_PARENTRELATIVEPARSING),
            ) else {
                continue;
            };
            if is_package_aumid(&id) {
                out.push((name, id));
            }
        }
    }
    out
}

#[cfg(not(windows))]
pub fn store_apps() -> Vec<(String, String)> {
    Vec::new()
}

/// Packaged apps have AUMIDs like `Microsoft.WindowsCalculator_8wekyb3d8bbwe!App`.
/// Desktop entries in AppsFolder are paths or plain ids, which the Start Menu
/// shortcut scan already covers.
pub fn is_package_aumid(id: &str) -> bool {
    id.contains('!') && !id.contains('\\') && !id.contains('/')
}

#[cfg(windows)]
unsafe fn display_name(
    item: &windows::Win32::UI::Shell::IShellItem,
    sigdn: windows::Win32::UI::Shell::SIGDN,
) -> Option<String> {
    use windows::Win32::System::Com::CoTaskMemFree;
    let p = item.GetDisplayName(sigdn).ok()?;
    let s = p.to_string().ok();
    CoTaskMemFree(Some(p.0 as *const _));
    s.filter(|s| !s.is_empty())
}

/// Opens a file, shortcut, URL or shell target with its default handler.
#[cfg(windows)]
pub fn shell_open(target: &str) -> Result<(), String> {
    use windows::core::{w, HSTRING};
    use windows::Win32::UI::Shell::ShellExecuteW;
    use windows::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL;

    let _com = super::ComGuard::new();
    let target_w = HSTRING::from(target);
    let result = unsafe { ShellExecuteW(None, w!("open"), &target_w, None, None, SW_SHOWNORMAL) };
    // ShellExecute returns a value > 32 on success.
    if result.0 as isize > 32 {
        Ok(())
    } else {
        Err(format!(
            "could not open {target} (code {})",
            result.0 as isize
        ))
    }
}

#[cfg(not(windows))]
pub fn shell_open(target: &str) -> Result<(), String> {
    Err(format!("opening {target} is only supported on Windows"))
}

/// Starts a program elevated; Windows shows the UAC prompt first.
#[cfg(windows)]
pub fn run_as_admin(path: &str) -> Result<(), String> {
    use windows::core::{w, HSTRING};
    use windows::Win32::UI::Shell::ShellExecuteW;
    use windows::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL;

    let _com = super::ComGuard::new();
    let path_w = HSTRING::from(path);
    let result = unsafe { ShellExecuteW(None, w!("runas"), &path_w, None, None, SW_SHOWNORMAL) };
    if result.0 as isize > 32 {
        Ok(())
    } else {
        Err(format!("did not run {path} as administrator"))
    }
}

#[cfg(not(windows))]
pub fn run_as_admin(path: &str) -> Result<(), String> {
    Err(format!(
        "running {path} elevated is only supported on Windows"
    ))
}

/// Full path of a Windows program: a bare name would be looked for in Wisp's
/// own folder first.
#[cfg(windows)]
fn system_program(folder: &windows::core::GUID, name: &str) -> Result<std::path::PathBuf, String> {
    super::known_folder(folder)
        .map(|f| f.join(name))
        .ok_or_else(|| format!("could not find {name}"))
}

/// Opens Explorer with the file selected.
#[cfg(windows)]
pub fn reveal(path: &str) -> Result<(), String> {
    use std::os::windows::process::CommandExt;
    use windows::Win32::UI::Shell::FOLDERID_Windows;
    // Windows paths cannot contain quotes, so this cannot be broken out of.
    if path.contains('"') {
        return Err("not a valid path".into());
    }
    std::process::Command::new(system_program(&FOLDERID_Windows, "explorer.exe")?)
        .raw_arg(format!("/select,\"{path}\""))
        .spawn()
        .map(|_| ())
        .map_err(|e| e.to_string())
}

#[cfg(not(windows))]
pub fn reveal(path: &str) -> Result<(), String> {
    Err(format!("revealing {path} is only supported on Windows"))
}

#[cfg(windows)]
pub fn run_system(command: SystemCommand) -> Result<(), String> {
    use std::os::windows::process::CommandExt;
    use windows::Win32::UI::Shell::FOLDERID_System;
    const CREATE_NO_WINDOW: u32 = 0x0800_0000;

    let shutdown = |args: &[&str]| {
        std::process::Command::new(system_program(&FOLDERID_System, "shutdown.exe")?)
            .args(args)
            .creation_flags(CREATE_NO_WINDOW)
            .spawn()
            .map(|_| ())
            .map_err(|e| e.to_string())
    };

    match command {
        SystemCommand::Lock => unsafe {
            windows::Win32::System::Shutdown::LockWorkStation().map_err(|e| e.to_string())
        },
        SystemCommand::Sleep => {
            // Give the launcher a moment to hide before the machine sleeps.
            std::thread::spawn(|| {
                std::thread::sleep(std::time::Duration::from_millis(400));
                unsafe {
                    let _ = windows::Win32::System::Power::SetSuspendState(false, false, false);
                }
            });
            Ok(())
        }
        SystemCommand::Restart => shutdown(&["/r", "/t", "0"]),
        SystemCommand::Shutdown => shutdown(&["/s", "/t", "0"]),
        SystemCommand::EmptyRecycleBin => {
            use windows::core::PCWSTR;
            use windows::Win32::UI::Shell::{
                SHEmptyRecycleBinW, SHERB_NOCONFIRMATION, SHERB_NOPROGRESSUI, SHERB_NOSOUND,
            };
            // Fails with E_UNEXPECTED when the bin is already empty; that is
            // not worth reporting.
            let _ = unsafe {
                SHEmptyRecycleBinW(
                    None,
                    PCWSTR::null(),
                    SHERB_NOCONFIRMATION | SHERB_NOPROGRESSUI | SHERB_NOSOUND,
                )
            };
            Ok(())
        }
    }
}

#[cfg(not(windows))]
pub fn run_system(command: SystemCommand) -> Result<(), String> {
    Err(format!("{command:?} is only supported on Windows"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn recognises_package_aumids() {
        assert!(is_package_aumid(
            "Microsoft.WindowsCalculator_8wekyb3d8bbwe!App"
        ));
        assert!(!is_package_aumid(
            "{6D809377-6AF0-444B-8957-A3773F02200E}\\app.exe"
        ));
        assert!(!is_package_aumid("Chrome"));
    }
}
