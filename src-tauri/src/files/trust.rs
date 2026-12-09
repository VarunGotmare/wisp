//! What the unelevated app accepts from the indexer pipe (and the snapshot made
//! from it): who may serve it, and what a record or path may look like.

use super::index::{Record, NO_PARENT};
use super::usn::ROOT_ID;

/// Entries accepted per volume.
pub const MAX_ENTRIES: usize = 1 << 25;
/// Longest path Windows can express, in UTF-16 units.
const MAX_PATH_UNITS: usize = 32_767;

/// One path component, as NTFS can hold it.
fn is_file_name(name: &str) -> bool {
    !matches!(name, "" | "." | "..")
        && !name.contains(['\\', '/', ':', '\0'])
        && name.encode_utf16().count() <= 255
}

/// A record from volume `letter`: its root is exactly `X:`, everything else is
/// a bare name, so no built path can leave the drive (UNC, device, `..`).
pub fn valid_record(r: &Record, letter: u8) -> bool {
    if r.parent == NO_PARENT {
        r.id == ROOT_ID && r.name.as_bytes() == [letter, b':']
    } else {
        r.id != ROOT_ID && is_file_name(&r.name)
    }
}

/// An absolute path on a drive letter: `C:\…`.
pub fn is_local_path(path: &str) -> bool {
    let b = path.as_bytes();
    if b.len() < 3 || !b[0].is_ascii_alphabetic() || &b[1..3] != b":\\" {
        return false;
    }
    let rest = &path[3..];
    path.encode_utf16().count() <= MAX_PATH_UNITS
        && (rest.is_empty() || rest.split('\\').all(is_file_name))
}

/// Whether a pipe server may be believed. Only an elevated process (or SYSTEM)
/// can make Administrators or SYSTEM own the pipe, so a squatter cannot. The
/// server's program must also be this one, when Windows lets us ask (it does
/// not when UAC elevated it as a different account).
#[cfg(any(windows, test))]
pub fn server_is_trusted(owner_sid: &str, image: Option<&str>, own_image: &str) -> bool {
    matches!(owner_sid, "S-1-5-18" | "S-1-5-32-544")
        && image.is_none_or(|i| i.to_lowercase() == own_image.to_lowercase())
}

/// Checks the server at the other end of `pipe`. Call before sending anything.
#[cfg(windows)]
pub fn verify_server(pipe: &std::fs::File) -> std::io::Result<()> {
    let owner = pipe_owner(pipe)?;
    let image = server_image(pipe);
    let own = std::env::current_exe()?;
    if server_is_trusted(&owner, image.as_deref(), &own.to_string_lossy()) {
        Ok(())
    } else {
        Err(std::io::Error::new(
            std::io::ErrorKind::PermissionDenied,
            "another program is posing as Wisp's indexer",
        ))
    }
}

#[cfg(windows)]
fn pipe_owner(pipe: &std::fs::File) -> std::io::Result<String> {
    use std::io;
    use std::os::windows::io::AsRawHandle;
    use windows::core::PWSTR;
    use windows::Win32::Foundation::{LocalFree, HANDLE, HLOCAL};
    use windows::Win32::Security::Authorization::{
        ConvertSidToStringSidW, GetSecurityInfo, SE_KERNEL_OBJECT,
    };
    use windows::Win32::Security::{OWNER_SECURITY_INFORMATION, PSECURITY_DESCRIPTOR, PSID};

    let mut owner = PSID::default();
    let mut descriptor = PSECURITY_DESCRIPTOR::default();
    // SAFETY: an open handle and valid out pointers; `owner` points into
    // `descriptor`, which is freed only after it has been read.
    unsafe {
        GetSecurityInfo(
            HANDLE(pipe.as_raw_handle()),
            SE_KERNEL_OBJECT,
            OWNER_SECURITY_INFORMATION,
            Some(&mut owner),
            None,
            None,
            None,
            Some(&mut descriptor),
        )
        .ok()
        .map_err(io::Error::other)?;
        let mut text = PWSTR::null();
        let converted = ConvertSidToStringSidW(owner, &mut text);
        LocalFree(Some(HLOCAL(descriptor.0)));
        converted.map_err(io::Error::other)?;
        let sid = text.to_string();
        LocalFree(Some(HLOCAL(text.0 as *mut _)));
        sid.map_err(io::Error::other)
    }
}

/// Program path of the process serving `pipe`, if Windows lets us ask.
#[cfg(windows)]
fn server_image(pipe: &std::fs::File) -> Option<String> {
    use std::os::windows::io::AsRawHandle;
    use windows::core::PWSTR;
    use windows::Win32::Foundation::{CloseHandle, HANDLE};
    use windows::Win32::System::Pipes::GetNamedPipeServerProcessId;
    use windows::Win32::System::Threading::{
        OpenProcess, QueryFullProcessImageNameW, PROCESS_NAME_WIN32,
        PROCESS_QUERY_LIMITED_INFORMATION,
    };

    let mut pid = 0;
    // SAFETY: an open handle, a buffer with its length, and the process handle
    // is closed once.
    unsafe {
        GetNamedPipeServerProcessId(HANDLE(pipe.as_raw_handle()), &mut pid).ok()?;
        let process = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid).ok()?;
        let mut path = vec![0u16; MAX_PATH_UNITS];
        let mut len = path.len() as u32;
        let got = QueryFullProcessImageNameW(
            process,
            PROCESS_NAME_WIN32,
            PWSTR(path.as_mut_ptr()),
            &mut len,
        );
        let _ = CloseHandle(process);
        got.ok()?;
        Some(String::from_utf16_lossy(&path[..len as usize]))
    }
}

#[cfg(test)]
mod tests {
    use super::super::index::tests::rec;
    use super::*;

    #[test]
    fn records_cannot_leave_their_drive() {
        let root = |name: &str| rec(ROOT_ID, NO_PARENT, name, 1);
        assert!(valid_record(&root("C:"), b'C'));
        for bad in ["D:", "\\\\attacker\\share", "C:\\", "\\\\?\\C:", ""] {
            assert!(!valid_record(&root(bad), b'C'), "{bad}");
        }
        // A second root under another id.
        assert!(!valid_record(&rec(99, NO_PARENT, "C:", 1), b'C'));

        let child = |name: &str| rec(40, ROOT_ID, name, 0);
        for good in ["a.txt", "$Recycle.Bin", ".git", "é ü"] {
            assert!(valid_record(&child(good), b'C'), "{good}");
        }
        for bad in ["", ".", "..", "a\\b", "a/b", "D:", "x:stream", "a\0b"] {
            assert!(!valid_record(&child(bad), b'C'), "{bad:?}");
        }
        assert!(!valid_record(&child(&"a".repeat(256)), b'C'));
    }

    #[test]
    fn only_drive_paths_are_local() {
        for good in ["C:\\", "C:\\Users\\me\\a.txt", "d:\\x"] {
            assert!(is_local_path(good), "{good}");
        }
        for bad in [
            "",
            "C:",
            "C:relative",
            "\\\\host\\share\\a.exe",
            "\\\\?\\C:\\a",
            "\\\\.\\pipe\\x",
            "\\Windows",
            "relative\\a",
            "C:\\a\\..\\b",
            "C:\\a\\\\b",
            "C:\\a/b",
            "1:\\a",
        ] {
            assert!(!is_local_path(bad), "{bad}");
        }
        assert!(!is_local_path(&format!("C:\\{}", "a\\".repeat(20_000))));
    }

    #[test]
    fn only_an_elevated_kit_is_a_trusted_server() {
        let me = "C:\\Program Files\\Wisp\\wisp.exe";
        let admins = "S-1-5-32-544";
        assert!(server_is_trusted(admins, Some(me), me));
        assert!(server_is_trusted(admins, Some(&me.to_uppercase()), me));
        assert!(server_is_trusted("S-1-5-18", Some(me), me));
        // Elevated as another account: the owner alone decides.
        assert!(server_is_trusted(admins, None, me));
        // A squatter owns its pipe as itself, even from a copy of Wisp.
        assert!(!server_is_trusted("S-1-5-21-1-2-3-1001", Some(me), me));
        assert!(!server_is_trusted("S-1-5-19", None, me));
        assert!(!server_is_trusted(admins, Some("C:\\Temp\\wisp.exe"), me));
    }

    /// The real owner lookup: a pipe made without admin rights is refused.
    #[test]
    #[cfg(windows)]
    fn refuses_a_squatted_pipe() {
        use super::super::helper;
        let sid = helper::current_user_sid().unwrap();
        let name = format!("\\\\.\\pipe\\wisp-test-squat-{}", std::process::id());
        let _server = helper::create_pipe(&name, &sid).unwrap();
        let client = super::super::open_pipe(&name).unwrap();
        let owner = pipe_owner(&client).unwrap();
        let own = std::env::current_exe().unwrap();
        assert_eq!(server_image(&client).as_deref(), own.to_str());
        // From an elevated terminal the pipe is legitimately Administrators'.
        if owner != "S-1-5-32-544" {
            assert!(verify_server(&client).is_err(), "owner {owner}");
        }
    }
}
