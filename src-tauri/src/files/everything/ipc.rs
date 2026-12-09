//! The window messages. Everything answers a query by sending `WM_COPYDATA`
//! back to a window we give it, so each query makes a hidden message-only
//! window on the calling thread and waits on it until the deadline.

use std::cell::RefCell;
use std::sync::Once;
use std::time::Instant;
use windows::core::{w, PCWSTR};
use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, WPARAM};
use windows::Win32::System::DataExchange::COPYDATASTRUCT;
use windows::Win32::UI::WindowsAndMessaging::*;

/// The IPC window of the default instance, then of 1.5 alpha, which runs as
/// the instance "1.5a".
const CLASSES: [PCWSTR; 2] = [
    w!("EVERYTHING_TASKBAR_NOTIFICATION"),
    w!("EVERYTHING_TASKBAR_NOTIFICATION_(1.5a)"),
];
const REPLY_CLASS: PCWSTR = w!("WispEverythingReply");
const IS_DB_LOADED: usize = 401;
const QUERY2W: usize = 18;
/// Echoed back by Everything, to tell its answer from other messages.
const REPLY_ID: u32 = 0x4B49_5421;

thread_local! {
    static REPLY: RefCell<Option<Vec<u8>>> = const { RefCell::new(None) };
}

/// The running Everything, if any.
pub fn find() -> Option<HWND> {
    CLASSES
        .iter()
        .find_map(|&class| unsafe { FindWindowW(class, PCWSTR::null()).ok() })
}

unsafe extern "system" fn receive(
    window: HWND,
    message: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    if message == WM_COPYDATA {
        // SAFETY: for WM_COPYDATA, lparam points to a COPYDATASTRUCT whose
        // buffer is valid for the duration of the message.
        let data = unsafe { &*(lparam.0 as *const COPYDATASTRUCT) };
        if data.dwData == REPLY_ID as usize && !data.lpData.is_null() {
            let bytes = unsafe {
                std::slice::from_raw_parts(data.lpData as *const u8, data.cbData as usize)
            };
            REPLY.set(Some(bytes.to_vec()));
            return LRESULT(1);
        }
    }
    unsafe { DefWindowProcW(window, message, wparam, lparam) }
}

struct ReplyWindow(HWND);

impl ReplyWindow {
    fn new() -> Result<Self, String> {
        static REGISTER: Once = Once::new();
        REGISTER.call_once(|| {
            let class = WNDCLASSW {
                lpfnWndProc: Some(receive),
                lpszClassName: REPLY_CLASS,
                ..Default::default()
            };
            unsafe { RegisterClassW(&class) };
        });
        unsafe {
            CreateWindowExW(
                WINDOW_EX_STYLE::default(),
                REPLY_CLASS,
                PCWSTR::null(),
                WINDOW_STYLE::default(),
                0,
                0,
                0,
                0,
                Some(HWND_MESSAGE),
                None,
                None,
                None,
            )
        }
        .map(Self)
        .map_err(|e| e.to_string())
    }
}

impl Drop for ReplyWindow {
    fn drop(&mut self) {
        let _ = unsafe { DestroyWindow(self.0) };
    }
}

fn millis_left(deadline: Instant) -> Result<u32, String> {
    match deadline
        .saturating_duration_since(Instant::now())
        .as_millis()
    {
        0 => Err("Everything did not answer in time".into()),
        ms => Ok(ms.min(u32::MAX as u128) as u32),
    }
}

/// `SendMessage` that cannot hang us. `None` if it timed out or failed.
fn send(
    to: HWND,
    message: u32,
    wparam: usize,
    lparam: isize,
    deadline: Instant,
) -> Result<Option<usize>, String> {
    let mut result = 0usize;
    // Not SMTO_BLOCK: the reply may arrive while we are still sending.
    let sent = unsafe {
        SendMessageTimeoutW(
            to,
            message,
            WPARAM(wparam),
            LPARAM(lparam),
            SMTO_ABORTIFHUNG,
            millis_left(deadline)?,
            Some(&mut result),
        )
    };
    Ok((sent.0 != 0).then_some(result))
}

/// Sends the query `build` makes for `(reply window, reply id)` and returns
/// Everything's raw answer.
pub fn query(
    build: impl FnOnce(u32, u32) -> Vec<u8>,
    deadline: Instant,
) -> Result<Vec<u8>, String> {
    let everything = find().ok_or("Everything is not running")?;
    if send(everything, WM_USER, IS_DB_LOADED, 0, deadline)? != Some(1) {
        return Err("Everything is not ready".into());
    }
    let window = ReplyWindow::new()?;
    REPLY.set(None);
    // Window handles fit in 32 bits, which is all the protocol carries.
    let mut request = build(window.0 .0 as usize as u32, REPLY_ID);
    let data = COPYDATASTRUCT {
        dwData: QUERY2W,
        cbData: request.len() as u32,
        lpData: request.as_mut_ptr().cast(),
    };
    let accepted = send(
        everything,
        WM_COPYDATA,
        window.0 .0 as usize,
        std::ptr::from_ref(&data) as isize,
        deadline,
    )?;
    if accepted.is_none_or(|r| r == 0) {
        return Err("Everything refused the query".into());
    }
    loop {
        if let Some(reply) = REPLY.take() {
            return Ok(reply);
        }
        let wait = millis_left(deadline)?;
        // Peeking is what lets the sent reply be delivered.
        unsafe {
            MsgWaitForMultipleObjectsEx(None, wait, QS_ALLINPUT, MWMO_INPUTAVAILABLE);
            let mut message = MSG::default();
            while PeekMessageW(&mut message, Some(window.0), 0, 0, PM_REMOVE).as_bool() {
                DispatchMessageW(&message);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The reply window really receives `WM_COPYDATA`.
    #[test]
    fn reply_window_receives_copydata() {
        let window = ReplyWindow::new().unwrap();
        let mut payload = *b"hello";
        let data = COPYDATASTRUCT {
            dwData: REPLY_ID as usize,
            cbData: payload.len() as u32,
            lpData: payload.as_mut_ptr().cast(),
        };
        let deadline = Instant::now() + std::time::Duration::from_secs(1);
        let handled = send(
            window.0,
            WM_COPYDATA,
            0,
            std::ptr::from_ref(&data) as isize,
            deadline,
        );
        assert_eq!(handled, Ok(Some(1)));
        assert_eq!(REPLY.take().as_deref(), Some(&b"hello"[..]));
    }
}
