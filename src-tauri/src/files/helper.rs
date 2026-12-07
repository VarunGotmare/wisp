//! The elevated half: `kit.exe --indexer <user SID>`.
//!
//! It only reads: MFT listings and journal changes go to the unelevated app
//! over a named pipe that this one user may open. It writes no files, holds no
//! index and accepts no paths, so there is little to abuse. It exits when no
//! app has been connected for ten minutes.

use super::protocol::{self, Hello, Message, Position};
use super::volume::{ntfs_volumes, Volume};
use std::fs::File;
use std::io::{self, Write};
use std::mem::ManuallyDrop;
use std::os::windows::io::{AsRawHandle, FromRawHandle};
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{Duration, Instant};
use windows::core::{w, HSTRING, PCWSTR, PWSTR};
use windows::Win32::Foundation::{
    CloseHandle, LocalFree, ERROR_PIPE_CONNECTED, HANDLE, HLOCAL, INVALID_HANDLE_VALUE,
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
use windows::Win32::System::Threading::{GetCurrentProcess, OpenProcessToken};
use windows::Win32::UI::Shell::{ShellExecuteExW, SEE_MASK_NOASYNC, SHELLEXECUTEINFOW};
use windows::Win32::UI::WindowsAndMessaging::SW_HIDE;

pub const FLAG: &str = "--indexer";
const IDLE_EXIT: Duration = Duration::from_secs(10 * 60);
const POLL: Duration = Duration::from_millis(750);

pub fn pipe_name(sid: &str) -> String {
    format!("\\\\.\\pipe\\kit-indexer-{sid}")
}

/// A user SID in string form, and nothing else (it goes into a pipe name and
/// a security descriptor).
pub fn is_sid(s: &str) -> bool {
    s.starts_with("S-1-") && s.len() < 200 && s[2..].chars().all(|c| c.is_ascii_digit() || c == '-')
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

/// Starts the helper through UAC. Fails if the user declines.
pub fn launch_elevated() -> io::Result<()> {
    let exe = HSTRING::from(std::env::current_exe()?.as_os_str());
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

fn create_pipe(sid: &str) -> io::Result<File> {
    // Full access for SYSTEM, read/write for the one user, nobody else. The
    // medium label lets their unelevated Kit write the handshake.
    let sddl = HSTRING::from(format!("D:P(A;;FA;;;SY)(A;;FRFW;;;{sid})S:(ML;;NW;;;ME)"));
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
            &HSTRING::from(pipe_name(sid)),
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
    let Ok(pipe) = create_pipe(sid) else {
        return 1; // most likely another helper already owns the pipe
    };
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
                let _ = serve(&mut stream, &known);
            }
            Err(_) => {}
        }
        let _ = unsafe { DisconnectNamedPipe(handle) };
        GONE_SINCE.store(started.elapsed().as_secs(), Ordering::SeqCst);
    }
}

struct Followed {
    volume: Volume,
    position: Position,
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
pub fn serve(out: &mut impl Write, known: &[Position]) -> io::Result<()> {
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
            volume.enumerate(|records| {
                protocol::write_message(out, &Message::Entries { letter, records })
            })?;
        }
        let mut f = Followed { volume, position };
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
        assert!(!is_sid("S-1-5)(A;;FA;;;WD"));
        assert!(!is_sid("..\\evil"));
    }
}
