//! Raw NTFS access: list the Master File Table with `FSCTL_ENUM_USN_DATA` and
//! follow the change journal with `FSCTL_READ_USN_JOURNAL`. Needs admin.

use super::index::{Record, DIR, NO_PARENT};
use super::usn::{self, Change, REASON_MASK, ROOT_ID};
use std::io;
use windows::core::HSTRING;
use windows::Win32::Foundation::{CloseHandle, ERROR_HANDLE_EOF, GENERIC_READ, HANDLE};
use windows::Win32::Storage::FileSystem::{
    CreateFileW, GetDriveTypeW, GetLogicalDrives, GetVolumeInformationW, FILE_FLAGS_AND_ATTRIBUTES,
    FILE_SHARE_DELETE, FILE_SHARE_READ, FILE_SHARE_WRITE, OPEN_EXISTING,
};
use windows::Win32::System::Ioctl::{
    FSCTL_ENUM_USN_DATA, FSCTL_QUERY_USN_JOURNAL, FSCTL_READ_USN_JOURNAL, MFT_ENUM_DATA_V1,
    READ_USN_JOURNAL_DATA_V0, USN_JOURNAL_DATA_V0,
};
use windows::Win32::System::IO::DeviceIoControl;

const DRIVE_FIXED: u32 = 3;

/// Drive letters of the fixed NTFS volumes.
pub fn ntfs_volumes() -> Vec<u8> {
    let mask = unsafe { GetLogicalDrives() };
    (0..26u8)
        .filter(|i| mask & (1 << i) != 0)
        .map(|i| b'A' + i)
        .filter(|&letter| {
            let root = HSTRING::from(format!("{}:\\", letter as char));
            let mut fs = [0u16; 32];
            unsafe {
                GetDriveTypeW(&root) == DRIVE_FIXED
                    && GetVolumeInformationW(&root, None, None, None, None, Some(&mut fs)).is_ok()
            }
            .then(|| String::from_utf16_lossy(&fs))
            .is_some_and(|name| name.trim_end_matches('\0') == "NTFS")
        })
        .collect()
}

#[derive(Debug, Clone, Copy)]
pub struct Journal {
    pub id: u64,
    pub first_usn: i64,
    pub next_usn: i64,
}

pub struct Volume {
    handle: HANDLE,
    letter: u8,
}

impl Drop for Volume {
    fn drop(&mut self) {
        let _ = unsafe { CloseHandle(self.handle) };
    }
}

fn io_error(e: windows::core::Error) -> io::Error {
    io::Error::other(e)
}

impl Volume {
    pub fn open(letter: u8) -> io::Result<Self> {
        let path = HSTRING::from(format!("\\\\.\\{}:", letter as char));
        let handle = unsafe {
            CreateFileW(
                &path,
                GENERIC_READ.0,
                FILE_SHARE_READ | FILE_SHARE_WRITE | FILE_SHARE_DELETE,
                None,
                OPEN_EXISTING,
                FILE_FLAGS_AND_ATTRIBUTES(0),
                None,
            )
        }
        .map_err(io_error)?;
        Ok(Self { handle, letter })
    }

    /// Runs one control code; returns the number of bytes written to `out`.
    fn control<I>(
        &self,
        code: u32,
        input: Option<&I>,
        out: &mut [u64],
    ) -> windows::core::Result<usize> {
        let mut returned = 0u32;
        unsafe {
            DeviceIoControl(
                self.handle,
                code,
                input.map(|i| i as *const I as *const _),
                input.map_or(0, |_| std::mem::size_of::<I>() as u32),
                Some(out.as_mut_ptr() as *mut _),
                std::mem::size_of_val(out) as u32,
                Some(&mut returned),
                None,
            )?;
        }
        Ok(returned as usize)
    }

    pub fn journal(&self) -> io::Result<Journal> {
        let mut out = [0u64; std::mem::size_of::<USN_JOURNAL_DATA_V0>() / 8];
        self.control::<()>(FSCTL_QUERY_USN_JOURNAL, None, &mut out)
            .map_err(io_error)?;
        // UsnJournalID, FirstUsn, NextUsn, …
        Ok(Journal {
            id: out[0],
            first_usn: out[1] as i64,
            next_usn: out[2] as i64,
        })
    }

    /// Lists every file and folder, a batch at a time, root first.
    pub fn enumerate(
        &self,
        mut batch: impl FnMut(Vec<Record>) -> io::Result<()>,
    ) -> io::Result<()> {
        batch(vec![Record {
            id: ROOT_ID,
            parent: NO_PARENT,
            flags: DIR,
            name: format!("{}:", self.letter as char),
        }])?;
        let mut input = MFT_ENUM_DATA_V1 {
            StartFileReferenceNumber: 0,
            LowUsn: 0,
            HighUsn: i64::MAX,
            MinMajorVersion: 2,
            MaxMajorVersion: 2,
        };
        let mut out = vec![0u64; 32 * 1024];
        loop {
            let len = match self.control(FSCTL_ENUM_USN_DATA, Some(&input), &mut out) {
                Ok(len) => len,
                Err(e) if e.code() == ERROR_HANDLE_EOF.to_hresult() => return Ok(()),
                Err(e) => return Err(io_error(e)),
            };
            if len <= 8 {
                return Ok(());
            }
            input.StartFileReferenceNumber = out[0];
            batch(
                usn::parse_records(&bytes(&out, len)[8..])
                    .into_iter()
                    .map(|r| r.record)
                    .filter(|r| r.id != ROOT_ID)
                    .collect(),
            )?;
        }
    }

    /// Journal records from `from`: the changes and where to read next.
    pub fn read_changes(&self, journal_id: u64, from: i64) -> io::Result<(i64, Vec<Change>)> {
        let input = READ_USN_JOURNAL_DATA_V0 {
            StartUsn: from,
            ReasonMask: REASON_MASK,
            ReturnOnlyOnClose: 0,
            Timeout: 0,
            BytesToWaitFor: 0,
            UsnJournalID: journal_id,
        };
        let mut out = vec![0u64; 8 * 1024];
        let len = self
            .control(FSCTL_READ_USN_JOURNAL, Some(&input), &mut out)
            .map_err(io_error)?;
        if len < 8 {
            return Ok((from, Vec::new()));
        }
        let changes = usn::parse_records(&bytes(&out, len)[8..])
            .into_iter()
            .filter_map(usn::change_for)
            .collect();
        Ok((out[0] as i64, changes))
    }
}

/// The first `len` bytes of an 8-byte aligned buffer.
fn bytes(buf: &[u64], len: usize) -> &[u8] {
    let len = len.min(std::mem::size_of_val(buf));
    // SAFETY: u8 has no alignment or validity requirements, and `len` is
    // within the buffer.
    unsafe { std::slice::from_raw_parts(buf.as_ptr() as *const u8, len) }
}
