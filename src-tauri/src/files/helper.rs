//! The elevated half: `wisp.exe --indexer <user SID>`.
//!
//! It only reads: MFT listings and journal changes go to the unelevated app
//! over a named pipe that this one user may open. It writes no files, holds no
//! index and accepts no paths, so there is little to abuse. Other users' files
//! are left out ([`super::privacy`]). It exits when no app has been connected
//! for ten minutes.

use super::index::{Record, DIR};
use super::privacy::{self, Shield};
use super::protocol::{self, Hello, Message, Position};
use super::usn::Change;
use super::volume::{ntfs_volumes, Volume};
use crate::win::known_folder;
use std::fs::File;
use std::io::{self, Write};
use std::mem::ManuallyDrop;
use std::os::windows::io::{AsRawHandle, FromRawHandle};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{Duration, Instant};
use windows::core::{w, HSTRING, PCWSTR, PWSTR};
use windows::Win32::Foundation::{
    CloseHandle, LocalFree, ERROR_INVALID_OWNER, ERROR_PIPE_CONNECTED, ERROR_SUCCESS, HANDLE,
    HLOCAL, INVALID_HANDLE_VALUE,
};
use windows::Win32::Security::Authorization::{
    ConvertSidToStringSidW, ConvertStringSecurityDescriptorToSecurityDescriptorW, SDDL_REVISION_1,
};
use windows::Win32::Security::{
    GetTokenInformation, TokenUser, PSECURITY_DESCRIPTOR, SECURITY_ATTRIBUTES, TOKEN_QUERY,
    TOKEN_USER,
};
use windows::Win32::Storage::FileSystem::{FILE_FLAG_FIRST_PIPE_INSTANCE, PIPE_ACCESS_DUPLEX};
use windows::Win32::System::Pipes::{
    ConnectNamedPipe, CreateNamedPipeW, DisconnectNamedPipe, PIPE_REJECT_REMOTE_CLIENTS,
    PIPE_TYPE_BYTE, PIPE_WAIT,
};
use windows::Win32::System::Registry::{
    RegCloseKey, RegEnumKeyExW, RegGetValueW, RegOpenKeyExW, HKEY, HKEY_LOCAL_MACHINE, KEY_READ,
    RRF_RT_REG_SZ,
};
use windows::Win32::System::Threading::{GetCurrentProcess, OpenProcessToken};
use windows::Win32::UI::Shell::{
    FOLDERID_ProgramFiles, FOLDERID_ProgramFilesX86, FOLDERID_UserProfiles, ShellExecuteExW,
    SEE_MASK_NOASYNC, SHELLEXECUTEINFOW,
};
use windows::Win32::UI::WindowsAndMessaging::SW_HIDE;

pub const FLAG: &str = "--indexer";
const IDLE_EXIT: Duration = Duration::from_secs(10 * 60);
const POLL: Duration = Duration::from_millis(750);
/// Debug builds only: set to `1` to elevate a build outside Program Files.
const DEV_FLAG: &str = "WISP_DEV_ELEVATE";
const PROFILE_LIST: &str = "SOFTWARE\\Microsoft\\Windows NT\\CurrentVersion\\ProfileList";

pub fn pipe_name(sid: &str) -> String {
    format!("\\\\.\\pipe\\wisp-indexer-{sid}")
}

/// A user account SID (local, domain or Entra ID) in string form, and nothing
/// else (it goes into a pipe name and a security descriptor).
pub fn is_sid(s: &str) -> bool {
    (s.starts_with("S-1-5-21-") || s.starts_with("S-1-12-1-"))
        && s.len() < 200
        && s[2..].chars().all(|c| c.is_ascii_digit() || c == '-')
}

pub fn current_user_sid() -> io::Result<String> {
    let err = |e: windows::core::Error| io::Error::other(e);
    unsafe {
        let mut token = HANDLE::default();
        OpenProcessToken(GetCurrentProcess(), TOKEN_QUERY, &mut token).map_err(err)?;
        // u64 storage keeps TOKEN_USER aligned.
        let mut buf = [0u64; 32];
        let mut len = 0;
        let got = GetTokenInformation(
            token,
            TokenUser,
            Some(buf.as_mut_ptr() as *mut _),
            std::mem::size_of_val(&buf) as u32,
            &mut len,
        );
        let _ = CloseHandle(token);
        got.map_err(err)?;
        let user = &*(buf.as_ptr() as *const TOKEN_USER);
        let mut text = PWSTR::null();
        ConvertSidToStringSidW(user.User.Sid, &mut text).map_err(err)?;
        let sid = text.to_string();
        LocalFree(Some(HLOCAL(text.0 as *mut _)));
        sid.map_err(io::Error::other)
    }
}

/// Whether `exe` may be run as admin: only from a folder that takes admin
/// rights to change, or anyone could swap it and wait for the UAC prompt.
fn may_elevate(exe: &Path, protected: &[PathBuf], dev_override: bool) -> bool {
    let lower = |p: &Path| p.to_string_lossy().to_lowercase();
    let exe = lower(exe);
    dev_override
        || !exe.contains("\\..\\")
            && protected
                .iter()
                .any(|root| exe.starts_with(&(lower(root) + "\\")))
}

/// Starts the helper through UAC. Fails if the user declines, and with
/// `PermissionDenied` if this copy of Wisp must not be elevated.
pub fn launch_elevated() -> io::Result<()> {
    let own = std::env::current_exe()?;
    // Asked of Windows: environment variables are the user's to set.
    let protected: Vec<PathBuf> = [&FOLDERID_ProgramFiles, &FOLDERID_ProgramFilesX86]
        .into_iter()
        .filter_map(known_folder)
        .collect();
    let dev = cfg!(debug_assertions) && crate::env::var_os(DEV_FLAG).is_some_and(|v| v == "1");
    if !may_elevate(&own, &protected, dev) {
        return Err(io::Error::new(
            io::ErrorKind::PermissionDenied,
            "Whole drives need Wisp installed in Program Files",
        ));
    }
    let exe = HSTRING::from(own.as_os_str());
    let params = HSTRING::from(format!("{FLAG} {}", current_user_sid()?));
    let mut info = SHELLEXECUTEINFOW {
        cbSize: std::mem::size_of::<SHELLEXECUTEINFOW>() as u32,
        fMask: SEE_MASK_NOASYNC,
        lpVerb: w!("runas"),
        lpFile: PCWSTR(exe.as_ptr()),
        lpParameters: PCWSTR(params.as_ptr()),
        nShow: SW_HIDE.0,
        ..Default::default()
    };
    let _com = crate::win::ComGuard::new();
    unsafe { ShellExecuteExW(&mut info) }.map_err(io::Error::other)
}

pub(super) fn create_pipe(name: &str, sid: &str) -> io::Result<File> {
    // Owned by Administrators, which is how Wisp knows an elevated process made
    // it. Without admin rights (tests) that is not allowed, and Wisp refuses
    // the resulting pipe.
    match create_owned_pipe(name, sid, "O:BA") {
        Err(e) if e.raw_os_error() == Some(ERROR_INVALID_OWNER.0 as i32) => {
            create_owned_pipe(name, sid, "")
        }
        result => result,
    }
}

fn create_owned_pipe(name: &str, sid: &str, owner: &str) -> io::Result<File> {
    // Full access for SYSTEM, read/write for the one user, nobody else. The
    // medium label lets their unelevated Wisp write the handshake.
    let sddl = HSTRING::from(format!(
        "{owner}D:P(A;;FA;;;SY)(A;;FRFW;;;{sid})S:(ML;;NW;;;ME)"
    ));
    let mut descriptor = PSECURITY_DESCRIPTOR::default();
    unsafe {
        ConvertStringSecurityDescriptorToSecurityDescriptorW(
            &sddl,
            SDDL_REVISION_1,
            &mut descriptor,
            None,
        )
    }
    .map_err(io::Error::other)?;
    let attributes = SECURITY_ATTRIBUTES {
        nLength: std::mem::size_of::<SECURITY_ATTRIBUTES>() as u32,
        lpSecurityDescriptor: descriptor.0,
        bInheritHandle: false.into(),
    };
    let handle = unsafe {
        CreateNamedPipeW(
            &HSTRING::from(name),
            // FIRST_PIPE_INSTANCE: refuse to share a name someone else made.
            PIPE_ACCESS_DUPLEX | FILE_FLAG_FIRST_PIPE_INSTANCE,
            PIPE_TYPE_BYTE | PIPE_WAIT | PIPE_REJECT_REMOTE_CLIENTS,
            1,
            1 << 20,
            4096,
            0,
            Some(&attributes),
        )
    };
    let error = io::Error::last_os_error();
    unsafe { LocalFree(Some(HLOCAL(descriptor.0))) };
    if handle == INVALID_HANDLE_VALUE {
        return Err(error);
    }
    // SAFETY: a fresh handle that nothing else owns.
    Ok(unsafe { File::from_raw_handle(handle.0) })
}

/// Entry point of the elevated process. Returns the exit code.
pub fn run(sid: &str) -> i32 {
    if !is_sid(sid) {
        return 2;
    }
    let Ok(pipe) = create_pipe(&pipe_name(sid), sid) else {
        return 1; // most likely another helper already owns the pipe
    };
    let people = People::read(sid);
    let pipe = ManuallyDrop::new(pipe);
    let handle = HANDLE(pipe.as_raw_handle());

    // Seconds since start at which the app went away; MAX while connected.
    static GONE_SINCE: AtomicU64 = AtomicU64::new(0);
    let started = Instant::now();
    std::thread::spawn(move || loop {
        std::thread::sleep(Duration::from_secs(30));
        let gone = GONE_SINCE.load(Ordering::SeqCst);
        if gone != u64::MAX
            && started.elapsed().as_secs().saturating_sub(gone) > IDLE_EXIT.as_secs()
        {
            std::process::exit(0);
        }
    });

    loop {
        if let Err(e) = unsafe { ConnectNamedPipe(handle, None) } {
            if e.code() != ERROR_PIPE_CONNECTED.to_hresult() {
                return 1;
            }
        }
        GONE_SINCE.store(u64::MAX, Ordering::SeqCst);
        let mut stream: &File = &pipe;
        match protocol::read_hello(&mut stream) {
            Ok(Hello::Quit) => return 0,
            // Ends with an error when the app disconnects or a journal wraps;
            // the app reconnects and says how far it got.
            Ok(Hello::Serve(known)) => {
                let _ = serve(&mut stream, &known, &people);
            }
            Err(_) => {}
        }
        let _ = unsafe { DisconnectNamedPipe(handle) };
        GONE_SINCE.store(started.elapsed().as_secs(), Ordering::SeqCst);
    }
}

/// A registry string under `HKLM`.
fn registry_text(key: &str, value: &str) -> Option<String> {
    let mut buf = [0u16; 1024];
    let mut size = std::mem::size_of_val(&buf) as u32;
    // SAFETY: `size` is the buffer's size in bytes. REG_EXPAND_SZ values are
    // expanded and returned as text too.
    let result = unsafe {
        RegGetValueW(
            HKEY_LOCAL_MACHINE,
            &HSTRING::from(key),
            &HSTRING::from(value),
            RRF_RT_REG_SZ,
            None,
            Some(buf.as_mut_ptr().cast()),
            Some(&mut size),
        )
    };
    (result == ERROR_SUCCESS).then(|| {
        String::from_utf16_lossy(&buf[..(size as usize / 2).min(buf.len())])
            .trim_end_matches('\0')
            .to_string()
    })
}

/// SIDs of every account with a profile on this PC.
fn profile_sids() -> Vec<String> {
    let mut sids = Vec::new();
    let mut key = HKEY::default();
    // SAFETY: valid out pointer; the key is closed below.
    let opened = unsafe {
        RegOpenKeyExW(
            HKEY_LOCAL_MACHINE,
            &HSTRING::from(PROFILE_LIST),
            None,
            KEY_READ,
            &mut key,
        )
    };
    if opened != ERROR_SUCCESS {
        return sids;
    }
    loop {
        let mut name = [0u16; 256];
        let mut len = name.len() as u32;
        // SAFETY: `len` is the buffer's length in characters.
        let result = unsafe {
            RegEnumKeyExW(
                key,
                sids.len() as u32,
                Some(PWSTR(name.as_mut_ptr())),
                &mut len,
                None,
                None,
                None,
                None,
            )
        };
        if result != ERROR_SUCCESS {
            break;
        }
        sids.push(String::from_utf16_lossy(&name[..len as usize]));
    }
    let _ = unsafe { RegCloseKey(key) };
    sids
}

/// Where everyone's profile is, to leave other people's out.
pub struct People {
    sid: String,
    profiles: String,
    mine: Option<String>,
    others: Vec<String>,
}

impl People {
    pub fn read(sid: &str) -> Self {
        let path_of =
            |sid: &str| registry_text(&format!("{PROFILE_LIST}\\{sid}"), "ProfileImagePath");
        Self {
            sid: sid.to_string(),
            profiles: known_folder(&FOLDERID_UserProfiles)
                .map(|p| p.to_string_lossy().into_owned())
                .unwrap_or_else(|| "C:\\Users".into()),
            mine: path_of(sid),
            others: profile_sids()
                .iter()
                .filter(|other| !other.eq_ignore_ascii_case(sid))
                .filter_map(|other| path_of(other))
                .collect(),
        }
    }

    fn shield(&self, volume: &Volume, letter: u8) -> io::Result<Shield> {
        let mut shield = Shield::new(privacy::rules(
            letter,
            &self.sid,
            &self.profiles,
            self.mine.as_deref(),
            &self.others,
        ));
        // A first pass over the folders: files can be listed before the
        // folder that hides them.
        let mut folders: Vec<Record> = Vec::new();
        volume.enumerate(|records| {
            folders.extend(records.into_iter().filter(|r| r.flags & DIR != 0));
            Ok(())
        })?;
        shield.learn(&folders);
        Ok(shield)
    }
}

struct Followed {
    volume: Volume,
    position: Position,
    shield: Shield,
}

impl Followed {
    /// Sends new journal changes; returns whether there were any.
    fn catch_up(&mut self, out: &mut impl Write) -> io::Result<bool> {
        let target = self.volume.journal()?.next_usn;
        let mut sent = false;
        while self.position.next_usn < target {
            let (next, changes) = self
                .volume
                .read_changes(self.position.journal_id, self.position.next_usn)?;
            if next <= self.position.next_usn {
                break;
            }
            self.position.next_usn = next;
            // A hidden entry becomes a removal: it may have been moved there.
            let changes: Vec<Change> = changes
                .into_iter()
                .map(|c| match c {
                    Change::Upsert(r) if self.shield.hides(&r) => Change::Delete(r.id),
                    c => c,
                })
                .collect();
            if !changes.is_empty() {
                protocol::write_message(
                    out,
                    &Message::Changes {
                        position: self.position,
                        changes,
                    },
                )?;
                sent = true;
            }
        }
        Ok(sent)
    }
}

/// Lists (or resumes) every volume, then follows the journals.
pub fn serve(out: &mut impl Write, known: &[Position], people: &People) -> io::Result<()> {
    let mut followed = Vec::new();
    for letter in ntfs_volumes() {
        let Ok(volume) = Volume::open(letter) else {
            continue;
        };
        // No active journal means no way to stay current: leave it to the
        // folder walk rather than changing the volume to create one.
        let Ok(journal) = volume.journal() else {
            continue;
        };
        let resume = known.iter().copied().find(|p| {
            p.letter == letter
                && p.journal_id == journal.id
                && (journal.first_usn..=journal.next_usn).contains(&p.next_usn)
        });
        // Without it nothing from this volume is safe to send.
        let Ok(mut shield) = people.shield(&volume, letter) else {
            continue;
        };
        // Captured before listing, so nothing changed meanwhile is missed.
        let position = resume.unwrap_or(Position {
            letter,
            journal_id: journal.id,
            next_usn: journal.next_usn,
        });
        protocol::write_message(
            out,
            &Message::Begin {
                position,
                resume: resume.is_some(),
            },
        )?;
        if resume.is_none() {
            volume.enumerate(|mut records| {
                records.retain(|r| !shield.hides(r));
                protocol::write_message(out, &Message::Entries { letter, records })
            })?;
        }
        let mut f = Followed {
            volume,
            position,
            shield,
        };
        f.catch_up(out)?;
        protocol::write_message(
            out,
            &Message::Ready {
                position: f.position,
            },
        )?;
        followed.push(f);
    }
    protocol::write_message(out, &Message::Idle)?;

    let mut quiet = 0u32;
    loop {
        std::thread::sleep(POLL);
        let mut sent = false;
        for f in &mut followed {
            sent |= f.catch_up(out)?;
        }
        quiet = if sent { 0 } else { quiet + 1 };
        // Writing is also how a vanished app is noticed.
        if quiet >= 4 {
            protocol::write_message(out, &Message::Heartbeat)?;
            quiet = 0;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_accepts_sids() {
        let me = current_user_sid().unwrap();
        assert!(is_sid(&me), "{me}");
        assert!(!is_sid("S-1-1-0"), "Everyone");
        assert!(!is_sid("S-1-5-32-545"), "Users");
        assert!(!is_sid("S-1-5)(A;;FA;;;WD"));
        assert!(!is_sid("..\\evil"));
    }

    #[test]
    fn only_elevates_from_protected_folders() {
        let protected = [PathBuf::from("C:\\Program Files")];
        let may = |exe: &str| may_elevate(Path::new(exe), &protected, false);
        assert!(may("C:\\Program Files\\Wisp\\wisp.exe"));
        assert!(may("c:\\program files\\Wisp\\wisp.exe"));
        assert!(!may("C:\\Users\\me\\AppData\\Local\\Wisp\\wisp.exe"));
        assert!(!may("C:\\Program Files Evil\\wisp.exe"));
        assert!(!may("C:\\Program Files\\..\\Temp\\wisp.exe"));
        assert!(!may("D:\\dev\\kit\\target\\debug\\wisp.exe"));
        let dev = Path::new("D:\\dev\\wisp.exe");
        assert!(may_elevate(dev, &protected, true));
    }

    #[test]
    fn reads_the_profiles_on_this_pc() {
        let me = current_user_sid().unwrap();
        let people = People::read(&me);
        assert!(people.mine.is_some(), "own profile");
        assert!(profile_sids().iter().any(|s| s == &me));
        assert!(!people.others.contains(people.mine.as_ref().unwrap()));
    }
}
