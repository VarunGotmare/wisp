//! Lock, sleep, sign out, restart and shut down, from the flyout's power menu.
//! Sign out, restart and shut down ask apps to close; nothing is forced.

use serde::Deserialize;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum PowerAction {
    Lock,
    Sleep,
    SignOut,
    Restart,
    ShutDown,
}

/// Runs off the main thread: the system calls can block for a moment.
#[tauri::command]
pub async fn power_action(action: PowerAction) -> Result<(), String> {
    tauri::async_runtime::spawn_blocking(move || run(action))
        .await
        .map_err(|e| e.to_string())?
}

#[cfg(windows)]
fn run(action: PowerAction) -> Result<(), String> {
    use windows::Win32::System::Power::SetSuspendState;
    use windows::Win32::System::Shutdown::{
        ExitWindowsEx, LockWorkStation, EWX_LOGOFF, EWX_POWEROFF, EWX_REBOOT, EWX_SHUTDOWN,
        SHTDN_REASON_FLAG_PLANNED, SHTDN_REASON_MAJOR_OTHER, SHTDN_REASON_MINOR_OTHER,
    };
    let reason = SHTDN_REASON_FLAG_PLANNED | SHTDN_REASON_MAJOR_OTHER | SHTDN_REASON_MINOR_OTHER;
    unsafe {
        match action {
            PowerAction::Lock => LockWorkStation().map_err(|e| e.to_string()),
            PowerAction::Sleep => {
                enable_shutdown_privilege()?;
                // Not hibernate, wake events allowed.
                if SetSuspendState(false, false, false) {
                    Ok(())
                } else {
                    Err(windows::core::Error::from_win32().to_string())
                }
            }
            PowerAction::SignOut => ExitWindowsEx(EWX_LOGOFF, reason).map_err(|e| e.to_string()),
            PowerAction::Restart => {
                enable_shutdown_privilege()?;
                ExitWindowsEx(EWX_REBOOT, reason).map_err(|e| e.to_string())
            }
            PowerAction::ShutDown => {
                enable_shutdown_privilege()?;
                ExitWindowsEx(EWX_SHUTDOWN | EWX_POWEROFF, reason).map_err(|e| e.to_string())
            }
        }
    }
}

#[cfg(not(windows))]
fn run(_: PowerAction) -> Result<(), String> {
    Err("Only on Windows".into())
}

/// Restart, shut down and sleep need SeShutdownPrivilege turned on in our token.
#[cfg(windows)]
fn enable_shutdown_privilege() -> Result<(), String> {
    use windows::core::w;
    use windows::Win32::Foundation::{CloseHandle, GetLastError, ERROR_NOT_ALL_ASSIGNED, HANDLE};
    use windows::Win32::Security::{
        AdjustTokenPrivileges, LookupPrivilegeValueW, LUID_AND_ATTRIBUTES, SE_PRIVILEGE_ENABLED,
        TOKEN_ADJUST_PRIVILEGES, TOKEN_PRIVILEGES, TOKEN_QUERY,
    };
    use windows::Win32::System::Threading::{GetCurrentProcess, OpenProcessToken};
    unsafe {
        let mut token = HANDLE::default();
        OpenProcessToken(GetCurrentProcess(), TOKEN_ADJUST_PRIVILEGES | TOKEN_QUERY, &mut token)
            .map_err(|e| e.to_string())?;
        let mut privileges = TOKEN_PRIVILEGES {
            PrivilegeCount: 1,
            Privileges: [LUID_AND_ATTRIBUTES {
                Attributes: SE_PRIVILEGE_ENABLED,
                ..Default::default()
            }],
        };
        let result = LookupPrivilegeValueW(None, w!("SeShutdownPrivilege"), &mut privileges.Privileges[0].Luid)
            .and_then(|_| AdjustTokenPrivileges(token, false, Some(&privileges), 0, None, None));
        // AdjustTokenPrivileges succeeds even when the privilege was not granted.
        let missing = result.is_ok() && GetLastError() == ERROR_NOT_ALL_ASSIGNED;
        let _ = CloseHandle(token);
        result.map_err(|e| e.to_string())?;
        if missing {
            return Err("Windows did not allow Wisp to shut down".into());
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::PowerAction;

    #[test]
    fn actions_parse_from_their_names_and_nothing_else() {
        let parse = |s: &str| serde_json::from_str::<PowerAction>(&format!("\"{s}\""));
        assert_eq!(parse("lock").unwrap(), PowerAction::Lock);
        assert_eq!(parse("sleep").unwrap(), PowerAction::Sleep);
        assert_eq!(parse("sign-out").unwrap(), PowerAction::SignOut);
        assert_eq!(parse("restart").unwrap(), PowerAction::Restart);
        assert_eq!(parse("shut-down").unwrap(), PowerAction::ShutDown);
        assert!(parse("hibernate").is_err());
        assert!(parse("Restart").is_err());
    }
}
