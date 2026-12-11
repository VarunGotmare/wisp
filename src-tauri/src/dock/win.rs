//! The Windows side of the docked bar: one thread with a message loop that
//! hears window events (out of context, no DLL goes into any other program),
//! puts the bar window next to the dialog or Explorer window in front, and
//! hands focus to it.
//!
//! Idle cost is nil: the only always-on hook is the foreground one. While a
//! target is shown, two more hooks are limited to that window's own thread (so
//! they hear its moves and its closing and nothing else), and the keyboard hook
//! for the activation key is installed only then too.
//!
//! A file dialog gets the bar as soon as it comes to the front. An Explorer
//! window only gets it when the activation key is pressed in it: while one is
//! in front it is "armed" (the keyboard hook listens), and the key docks the
//! bar to that very window. The bar leaves it again when the window loses the
//! focus (to anything but the bar), is minimised or closed, or on Esc.

use super::classify::{self, Rect, TargetKind};
use super::nav;
use std::cell::RefCell;
use std::sync::atomic::{AtomicBool, AtomicI32, AtomicIsize, AtomicU32, AtomicU8, Ordering};
use std::sync::{mpsc, OnceLock};
use tauri::{AppHandle, Emitter};
use windows::Win32::Foundation::{CloseHandle, HWND, LPARAM, LRESULT, RECT, WPARAM};
use windows::Win32::Graphics::Dwm::{
    DwmGetWindowAttribute, DWMWA_CLOAKED, DWMWA_EXTENDED_FRAME_BOUNDS,
};
use windows::Win32::Graphics::Gdi::{
    GetMonitorInfoW, MonitorFromWindow, MONITORINFO, MONITOR_DEFAULTTONEAREST,
};
use windows::Win32::Security::{GetTokenInformation, TokenElevation, TOKEN_ELEVATION, TOKEN_QUERY};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::System::Threading::{
    GetCurrentProcess, GetCurrentProcessId, GetCurrentThreadId, OpenProcess, OpenProcessToken,
    PROCESS_QUERY_LIMITED_INFORMATION,
};
use windows::Win32::UI::Accessibility::{SetWinEventHook, UnhookWinEvent, HWINEVENTHOOK};
use windows::Win32::UI::HiDpi::GetDpiForWindow;
use windows::Win32::UI::Input::KeyboardAndMouse::{GetAsyncKeyState, GetKeyboardLayout, VkKeyScanExW, HKL};
use windows::Win32::UI::WindowsAndMessaging::{
    CallNextHookEx, GetAncestor, GetForegroundWindow, GetGUIThreadInfo, GetMessageW, GetWindowRect,
    GetWindowThreadProcessId, IsIconic, IsWindow, IsWindowVisible, KillTimer, PeekMessageW,
    PostThreadMessageW, SetForegroundWindow, SetTimer, SetWindowPos, SetWindowsHookExW,
    UnhookWindowsHookEx, EVENT_OBJECT_CLOAKED, EVENT_OBJECT_CREATE, EVENT_OBJECT_DESTROY, EVENT_OBJECT_HIDE,
    EVENT_OBJECT_LOCATIONCHANGE, EVENT_OBJECT_SHOW, EVENT_OBJECT_UNCLOAKED,
    EVENT_SYSTEM_FOREGROUND, GA_ROOT, GUITHREADINFO, HC_ACTION, HHOOK, HWND_TOPMOST,
    KBDLLHOOKSTRUCT, LLKHF_INJECTED, LLKHF_UP, MSG, OBJID_WINDOW, PM_NOREMOVE, SWP_ASYNCWINDOWPOS, SWP_HIDEWINDOW,
    SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOSIZE, SWP_NOZORDER, SWP_SHOWWINDOW, WH_KEYBOARD_LL,
    WINEVENT_OUTOFCONTEXT, WM_APP, WM_TIMER,
};

/// The bar is this tall (logical px); the results list sits on top of it.
pub const BAR_H: f64 = 48.0;

const WM_REFRESH: u32 = WM_APP + 1;
const WM_FOCUS_BAR: u32 = WM_APP + 2;
const WM_RELAYOUT: u32 = WM_APP + 3;
const WM_RELEASE: u32 = WM_APP + 4;
/// The activation key was pressed in the armed Explorer window (`wParam`).
const WM_SUMMON: u32 = WM_APP + 5;
const RETRY_TIMER: usize = 1;
/// The fallback for a file dialog's list not announcing itself (the probe hook
/// below normally catches it at once).
const RETRY_MS: u32 = 40;
const RETRIES: u32 = 30;

static APP: OnceLock<AppHandle> = OnceLock::new();
static THREAD: AtomicU32 = AtomicU32::new(0);
static BAR: AtomicIsize = AtomicIsize::new(0);
/// The window the bar is docked to, or 0.
static TARGET: AtomicIsize = AtomicIsize::new(0);
/// The Explorer window in front, where the activation key brings up the bar,
/// or 0.
static ARMED: AtomicIsize = AtomicIsize::new(0);
static KIND: AtomicU8 = AtomicU8::new(0);
/// Logical height of the whole bar window, list included.
static TOTAL_H: AtomicI32 = AtomicI32::new(BAR_H as i32);
static DIALOGS: AtomicBool = AtomicBool::new(true);
static EXPLORERS: AtomicBool = AtomicBool::new(true);
/// Virtual key of the activation key, or 0 when it is off; and whether it
/// needs Shift.
static ACT_VK: AtomicU32 = AtomicU32::new(0);
static ACT_SHIFT: AtomicBool = AtomicBool::new(false);
/// The activation key as set (a character, 0 when off): its virtual key
/// depends on the keyboard layout, so it is looked up again when that changes.
static ACT_CHAR: AtomicU32 = AtomicU32::new(0);
/// The layout `ACT_VK` was looked up in.
static ACT_HKL: AtomicIsize = AtomicIsize::new(0);
/// The activation key went down and was eaten: eat its repeats and key-up.
static ACT_HELD: AtomicBool = AtomicBool::new(false);
/// When (the hook event's `time`, ms) the held key was last seen. A key-up that
/// never arrives (the target closed, a hook dropped) must not eat the key for
/// good: a press far later than the last repeat is a new press.
static ACT_SEEN: AtomicU32 = AtomicU32::new(0);
/// Longer than a key's repeat delay and the gap between repeats.
const ACT_STALE_MS: u32 = 1500;

#[derive(Default)]
struct Hooks {
    foreground: isize,
    /// Moves, shows, hides and cloaks of the target; and its destruction.
    watching: [isize; 3],
    keyboard: isize,
    retry_for: isize,
    retries_left: u32,
    /// Hears the candidate's windows being created, to see its file list arrive.
    probe: isize,
    /// Last placement, so an unchanged one is not sent again.
    placed: Option<(i32, i32, i32, i32)>,
}

thread_local! {
    static HOOKS: RefCell<Hooks> = RefCell::new(Hooks::default());
}

fn bar() -> HWND {
    HWND(BAR.load(Ordering::Relaxed) as *mut _)
}

fn target() -> Option<HWND> {
    let t = TARGET.load(Ordering::Relaxed);
    (t != 0).then_some(HWND(t as *mut _))
}

fn kind() -> TargetKind {
    if KIND.load(Ordering::Relaxed) == 1 {
        TargetKind::Explorer
    } else {
        TargetKind::Dialog
    }
}

pub fn current_target() -> Option<(isize, TargetKind)> {
    target().map(|t| (t.0 as isize, kind()))
}

fn post(message: u32) {
    post_with(message, 0);
}

fn post_with(message: u32, wparam: usize) {
    let thread = THREAD.load(Ordering::Relaxed);
    if thread != 0 {
        // SAFETY: posts to the dock thread's own queue.
        unsafe {
            let _ = PostThreadMessageW(thread, message, WPARAM(wparam), LPARAM(0));
        }
    }
}

pub fn set_enabled(dialogs: bool, explorers: bool, activation: &str) {
    DIALOGS.store(dialogs, Ordering::Relaxed);
    EXPLORERS.store(explorers, Ordering::Relaxed);
    ACT_CHAR.store(classify::activation_char(activation).map_or(0, u32::from), Ordering::Relaxed);
    ACT_HKL.store(0, Ordering::Relaxed);
    ACT_HELD.store(false, Ordering::Relaxed);
    resolve_activation_key(foreground_layout());
    post(WM_REFRESH);
}

/// The keyboard layout the foreground window's thread types with.
fn foreground_layout() -> HKL {
    // SAFETY: pure lookups.
    unsafe {
        let thread = GetWindowThreadProcessId(GetForegroundWindow(), None);
        GetKeyboardLayout(thread)
    }
}

/// Looks the activation character up in `layout`: its virtual key and whether
/// it needs Shift (0 when the layout has no such key).
fn resolve_activation_key(layout: HKL) {
    let (vk, shift) = char::from_u32(ACT_CHAR.load(Ordering::Relaxed))
        .and_then(|c| {
            let mut buf = [0u16; 2];
            let units = c.encode_utf16(&mut buf);
            // SAFETY: a pure lookup in the layout's tables.
            let scan = unsafe { VkKeyScanExW(units[0], layout) };
            (units.len() == 1 && scan != -1).then_some(((scan & 0xFF) as u32, scan & 0x100 != 0))
        })
        .unwrap_or((0, false));
    ACT_VK.store(vk, Ordering::Relaxed);
    ACT_SHIFT.store(shift, Ordering::Relaxed);
    ACT_HKL.store(layout.0 as isize, Ordering::Relaxed);
}

pub fn set_height(logical: f64) {
    let h = logical.ceil().clamp(BAR_H, 800.0) as i32;
    if TOTAL_H.swap(h, Ordering::Relaxed) != h {
        post(WM_RELAYOUT);
    }
}

pub fn refresh_layout() {
    post(WM_RELAYOUT);
}

pub fn focus_bar() {
    post(WM_FOCUS_BAR);
}

pub fn release() {
    post(WM_RELEASE);
}

pub fn target_has_focus() -> bool {
    // SAFETY: a pure query.
    target().is_some_and(|t| unsafe { GetForegroundWindow() } == t)
}

/// Starts the thread. `bar` is the bar window's handle.
pub fn start(app: AppHandle, bar: isize) -> Result<(), String> {
    let _ = APP.set(app);
    BAR.store(bar, Ordering::Relaxed);
    let (ready, started) = mpsc::channel();
    std::thread::Builder::new()
        .name("wisp-dock".into())
        .spawn(move || run(ready))
        .map_err(|e| e.to_string())?;
    started
        .recv()
        .map_err(|_| "the dock thread stopped".to_string())?
}

fn run(ready: mpsc::Sender<Result<(), String>>) {
    let mut message = MSG::default();
    // SAFETY: plain message-loop calls on this thread.
    unsafe {
        // Creates the message queue before anyone posts to it.
        let _ = PeekMessageW(&mut message, None, 0, 0, PM_NOREMOVE);
        THREAD.store(GetCurrentThreadId(), Ordering::Relaxed);
        let hook = SetWinEventHook(
            EVENT_SYSTEM_FOREGROUND,
            EVENT_SYSTEM_FOREGROUND,
            None,
            Some(on_event),
            0,
            0,
            WINEVENT_OUTOFCONTEXT,
        );
        if hook.0.is_null() {
            let _ = ready.send(Err("could not hook window events".into()));
            return;
        }
        HOOKS.with_borrow_mut(|h| h.foreground = hook.0 as isize);
        let _ = ready.send(Ok(()));
        evaluate(GetForegroundWindow());
        while GetMessageW(&mut message, None, 0, 0).0 > 0 {
            match message.message {
                WM_REFRESH => {
                    ARMED.store(0, Ordering::Relaxed);
                    detach();
                    evaluate(GetForegroundWindow());
                }
                WM_RELAYOUT => relayout(),
                WM_FOCUS_BAR => take_focus(),
                WM_RELEASE => give_focus_back(),
                WM_SUMMON => summon(HWND(message.wParam.0 as *mut _)),
                WM_TIMER if message.wParam.0 == RETRY_TIMER => retry(),
                _ => {}
            }
        }
    }
}

unsafe extern "system" fn on_event(
    _hook: HWINEVENTHOOK,
    event: u32,
    hwnd: HWND,
    object: i32,
    _child: i32,
    _thread: u32,
    time: u32,
) {
    match event {
        EVENT_SYSTEM_FOREGROUND => {
            trace_event("foreground", time);
            evaluate(hwnd)
        }
        // A file dialog's list appearing is what makes it a target.
        EVENT_OBJECT_CREATE | EVENT_OBJECT_SHOW
            if object == OBJID_WINDOW.0 && probing() && nav::class_name(hwnd) == classify::SHELL_VIEW_CLASS =>
        {
            recheck(false)
        }
        EVENT_OBJECT_DESTROY if object == OBJID_WINDOW.0 && is_target(hwnd) => detach(),
        // A window can appear, or come back from another desktop, without moving.
        EVENT_OBJECT_LOCATIONCHANGE
        | EVENT_OBJECT_SHOW
        | EVENT_OBJECT_HIDE
        | EVENT_OBJECT_CLOAKED
        | EVENT_OBJECT_UNCLOAKED
            if object == OBJID_WINDOW.0 && is_target(hwnd) =>
        {
            if matches!(event, EVENT_OBJECT_SHOW | EVENT_OBJECT_UNCLOAKED) {
                trace_event("target shown", time);
            }
            relayout()
        }
        _ => {}
    }
}

/// Starts the trace clock at the moment Windows raised the event (`raised` is
/// its tick count), so the time Wisp's own hook queue added is counted too.
fn trace_event(what: &str, raised: u32) {
    if crate::trace::enabled() {
        // SAFETY: a pure query.
        let ago = unsafe { windows::Win32::System::SystemInformation::GetTickCount() }
            .wrapping_sub(raised);
        crate::trace::begin_ago("dock", what, u64::from(ago.min(5000)));
    }
}

fn probing() -> bool {
    HOOKS.with_borrow(|h| h.retries_left > 0)
}

fn is_target(hwnd: HWND) -> bool {
    hwnd.0 as isize == TARGET.load(Ordering::Relaxed)
}

fn own_process_elevated() -> bool {
    static ELEVATED: OnceLock<bool> = OnceLock::new();
    *ELEVATED.get_or_init(|| {
        // SAFETY: our own process handle.
        unsafe { process_elevated(GetCurrentProcess()) }.unwrap_or(false)
    })
}

/// `None` when the token cannot be read.
///
/// # Safety
/// `process` must be a valid process handle with query rights.
unsafe fn process_elevated(process: windows::Win32::Foundation::HANDLE) -> Option<bool> {
    let mut token = windows::Win32::Foundation::HANDLE::default();
    OpenProcessToken(process, TOKEN_QUERY, &mut token).ok()?;
    let mut elevation = TOKEN_ELEVATION::default();
    let mut size = 0u32;
    let read = GetTokenInformation(
        token,
        TokenElevation,
        Some(&mut elevation as *mut _ as *mut _),
        size_of::<TOKEN_ELEVATION>() as u32,
        &mut size,
    );
    let _ = CloseHandle(token);
    read.ok()?;
    Some(elevation.TokenIsElevated != 0)
}

/// False for Wisp's own windows and for programs Wisp may not steer: an elevated
/// one (when Wisp is not elevated too) or one whose token it cannot read.
fn accessible(hwnd: HWND) -> bool {
    let mut pid = 0u32;
    // SAFETY: queries only.
    unsafe {
        GetWindowThreadProcessId(hwnd, Some(&mut pid));
        if pid == 0 || pid == GetCurrentProcessId() {
            return false;
        }
        let Ok(process) = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid) else {
            return false;
        };
        let elevated = process_elevated(process);
        let _ = CloseHandle(process);
        match elevated {
            Some(false) => true,
            Some(true) => own_process_elevated(),
            None => false,
        }
    }
}

fn classify_window(top: HWND) -> Option<TargetKind> {
    let class = nav::class_name(top);
    let has_view =
        class == classify::DIALOG_CLASS && nav::has_descendant(top, classify::SHELL_VIEW_CLASS);
    classify::kind_of(&class, has_view)
}

fn enabled(kind: TargetKind) -> bool {
    match kind {
        TargetKind::Dialog => DIALOGS.load(Ordering::Relaxed),
        TargetKind::Explorer => EXPLORERS.load(Ordering::Relaxed),
    }
}

/// Decides what to do about a window that has just come to the front.
fn evaluate(foreground: HWND) {
    if foreground == bar() {
        return;
    }
    // SAFETY: a pure lookup.
    let top = unsafe { GetAncestor(foreground, GA_ROOT) };
    let top = if top.0.is_null() { foreground } else { top };
    if top == bar() {
        return;
    }
    if top.0.is_null() {
        ARMED.store(0, Ordering::Relaxed);
        detach();
        return;
    }
    match classify_window(top) {
        // Explorer: no bar until the activation key is pressed in it (one
        // already docked to this very window stays).
        Some(TargetKind::Explorer) if enabled(TargetKind::Explorer) && accessible(top) => {
            ARMED.store(top.0 as isize, Ordering::Relaxed);
            if is_target(top) {
                sync_keyboard_hook();
            } else {
                detach();
            }
        }
        Some(kind) if enabled(kind) && accessible(top) => {
            ARMED.store(0, Ordering::Relaxed);
            attach(top, kind)
        }
        Some(_) => {
            ARMED.store(0, Ordering::Relaxed);
            detach()
        }
        None => {
            ARMED.store(0, Ordering::Relaxed);
            detach();
            // A file dialog builds its list after it appears: look again soon.
            if DIALOGS.load(Ordering::Relaxed)
                && classify::may_become_file_dialog(&nav::class_name(top))
            {
                schedule_retry(top);
            }
        }
    }
}

fn schedule_retry(top: HWND) {
    stop_retry();
    let mut pid = 0u32;
    // SAFETY: queries, then a hook limited to the candidate's own thread.
    let probe = unsafe {
        let thread = GetWindowThreadProcessId(top, Some(&mut pid));
        SetWinEventHook(
            EVENT_OBJECT_CREATE,
            EVENT_OBJECT_SHOW,
            None,
            Some(on_event),
            pid,
            thread,
            WINEVENT_OUTOFCONTEXT,
        )
        .0 as isize
    };
    HOOKS.with_borrow_mut(|h| {
        h.retry_for = top.0 as isize;
        h.retries_left = RETRIES;
        h.probe = probe;
    });
    // SAFETY: a thread timer, delivered to this thread's loop.
    unsafe {
        SetTimer(None, RETRY_TIMER, RETRY_MS, None);
    }
}

fn stop_retry() {
    HOOKS.with_borrow_mut(|h| {
        h.retries_left = 0;
        // SAFETY: a handle this thread installed.
        unsafe { unhook(&mut h.probe) };
    });
    // SAFETY: matches the timer set above.
    unsafe {
        let _ = KillTimer(None, RETRY_TIMER);
    }
}

fn retry() {
    recheck(true);
}

/// Looks at the candidate again. `tick`: this is a timer tick, which counts
/// down the tries left.
fn recheck(tick: bool) {
    let (window, left) = HOOKS.with_borrow_mut(|h| {
        if tick {
            h.retries_left = h.retries_left.saturating_sub(1);
        }
        (h.retry_for, h.retries_left)
    });
    if window == 0 {
        return;
    }
    let top = HWND(window as *mut _);
    // SAFETY: pure queries.
    let current =
        unsafe { GetForegroundWindow() } == top && unsafe { IsWindow(Some(top)) }.as_bool();
    if !current {
        stop_retry();
        return;
    }
    if let Some(kind) = classify_window(top) {
        stop_retry();
        if enabled(kind) && accessible(top) {
            crate::trace::mark_once("dock", "file list found, attaching");
            attach(top, kind);
        }
    } else if left == 0 {
        stop_retry();
    }
}

fn emit<S: serde::Serialize + Clone>(event: &str, payload: S) {
    if let Some(app) = APP.get() {
        let _ = app.emit(event, payload);
    }
}

fn attach(top: HWND, kind: TargetKind) {
    stop_retry();
    let changed = TARGET.swap(top.0 as isize, Ordering::Relaxed) != top.0 as isize;
    KIND.store((kind == TargetKind::Explorer) as u8, Ordering::Relaxed);
    if changed {
        // A key-up that was meant for the old target is not coming.
        ACT_HELD.store(false, Ordering::Relaxed);
        let mut pid = 0u32;
        // SAFETY: queries and hook installation for one window's thread.
        let thread = unsafe { GetWindowThreadProcessId(top, Some(&mut pid)) };
        HOOKS.with_borrow_mut(|h| {
            // SAFETY: handles are ones this thread installed.
            unsafe {
                h.watching.iter_mut().for_each(|w| unhook(w));
                let watch = |from, to| {
                    SetWinEventHook(
                        from,
                        to,
                        None,
                        Some(on_event),
                        pid,
                        thread,
                        WINEVENT_OUTOFCONTEXT,
                    )
                    .0 as isize
                };
                h.watching = [
                    watch(EVENT_OBJECT_LOCATIONCHANGE, EVENT_OBJECT_LOCATIONCHANGE),
                    watch(EVENT_OBJECT_DESTROY, EVENT_OBJECT_HIDE),
                    watch(EVENT_OBJECT_CLOAKED, EVENT_OBJECT_UNCLOAKED),
                ];
            }
            h.placed = None;
        });
        emit("dock://target", kind);
    }
    sync_keyboard_hook();
    relayout();
}

/// The activation key went down in the armed Explorer window `top`: docks the
/// bar to it (wherever the bar was before) and hands it the keyboard.
fn summon(top: HWND) {
    if top.0.is_null() || ARMED.load(Ordering::Relaxed) != top.0 as isize {
        return;
    }
    // SAFETY: pure queries.
    let current = unsafe { GetForegroundWindow() } == top && unsafe { IsWindow(Some(top)) }.as_bool();
    if !current || !enabled(TargetKind::Explorer) {
        return;
    }
    attach(top, TargetKind::Explorer);
    take_focus();
}

unsafe fn unhook(handle: &mut isize) {
    if *handle != 0 {
        let _ = UnhookWinEvent(HWINEVENTHOOK(*handle as *mut _));
        *handle = 0;
    }
}

fn detach() {
    stop_retry();
    if TARGET.swap(0, Ordering::Relaxed) == 0 {
        sync_keyboard_hook();
        return;
    }
    HOOKS.with_borrow_mut(|h| {
        // SAFETY: handles are ones this thread installed.
        unsafe {
            h.watching.iter_mut().for_each(|w| unhook(w));
        }
        h.placed = None;
    });
    sync_keyboard_hook();
    ACT_HELD.store(false, Ordering::Relaxed);
    // SAFETY: hides our own window, without waiting for its thread.
    unsafe {
        let _ = SetWindowPos(
            bar(),
            None,
            0,
            0,
            0,
            0,
            SWP_HIDEWINDOW
                | SWP_NOMOVE
                | SWP_NOSIZE
                | SWP_NOZORDER
                | SWP_NOACTIVATE
                | SWP_ASYNCWINDOWPOS,
        );
    }
    emit("dock://detached", ());
}

/// The keyboard hook is in only while a bar is docked or an Explorer window is
/// armed, and the activation key is set.
fn sync_keyboard_hook() {
    let wanted = TARGET.load(Ordering::Relaxed) != 0 || ARMED.load(Ordering::Relaxed) != 0;
    if !wanted || ACT_CHAR.load(Ordering::Relaxed) == 0 {
        // Not needed (or turned off since): let go of a hook installed earlier.
        HOOKS.with_borrow_mut(|h| {
            if h.keyboard != 0 {
                // SAFETY: a hook this thread installed.
                unsafe {
                    let _ = UnhookWindowsHookEx(HHOOK(h.keyboard as *mut _));
                }
                h.keyboard = 0;
            }
        });
        return;
    }
    HOOKS.with_borrow_mut(|h| {
        if h.keyboard != 0 {
            return;
        }
        // SAFETY: `keyboard_hook` matches HOOKPROC and lives for the program.
        let hook = unsafe {
            GetModuleHandleW(None).and_then(|module| {
                SetWindowsHookExW(WH_KEYBOARD_LL, Some(keyboard_hook), Some(module.into()), 0)
            })
        };
        match hook {
            Ok(hook) => h.keyboard = hook.0 as isize,
            Err(e) => log::warn!("activation key hook: {e}"),
        }
    });
}

/// On another virtual desktop (or not yet shown by the shell).
fn is_cloaked(hwnd: HWND) -> bool {
    let mut cloaked = 0u32;
    // SAFETY: fills one u32.
    unsafe {
        DwmGetWindowAttribute(
            hwnd,
            DWMWA_CLOAKED,
            &mut cloaked as *mut _ as *mut _,
            size_of::<u32>() as u32,
        )
        .is_ok()
            && cloaked != 0
    }
}

fn frame_of(hwnd: HWND) -> Option<Rect> {
    let mut rect = RECT::default();
    // SAFETY: fills one RECT.
    let ok = unsafe {
        DwmGetWindowAttribute(
            hwnd,
            DWMWA_EXTENDED_FRAME_BOUNDS,
            &mut rect as *mut _ as *mut _,
            size_of::<RECT>() as u32,
        )
        .is_ok()
            || GetWindowRect(hwnd, &mut rect).is_ok()
    };
    ok.then_some(Rect {
        left: rect.left,
        top: rect.top,
        right: rect.right,
        bottom: rect.bottom,
    })
}

fn work_area_of(hwnd: HWND) -> Rect {
    // SAFETY: fills one MONITORINFO.
    unsafe {
        let monitor = MonitorFromWindow(hwnd, MONITOR_DEFAULTTONEAREST);
        let mut info = MONITORINFO {
            cbSize: size_of::<MONITORINFO>() as u32,
            ..Default::default()
        };
        if GetMonitorInfoW(monitor, &mut info).as_bool() {
            let r = info.rcWork;
            return Rect {
                left: r.left,
                top: r.top,
                right: r.right,
                bottom: r.bottom,
            };
        }
    }
    Rect {
        left: 0,
        top: 0,
        right: 1920,
        bottom: 1080,
    }
}

/// Puts the bar next to the target (and shows it).
fn relayout() {
    let Some(top) = target() else { return };
    // SAFETY: queries and a placement of our own window.
    unsafe {
        if !IsWindow(Some(top)).as_bool() {
            detach();
            return;
        }
        if IsIconic(top).as_bool() || !IsWindowVisible(top).as_bool() || is_cloaked(top) {
            // An Explorer bar was asked for in that window: it does not come
            // back by itself when the window does.
            if kind() == TargetKind::Explorer {
                detach();
                return;
            }
            let _ = SetWindowPos(
                bar(),
                None,
                0,
                0,
                0,
                0,
                SWP_HIDEWINDOW
                    | SWP_NOMOVE
                    | SWP_NOSIZE
                    | SWP_NOZORDER
                    | SWP_NOACTIVATE
                    | SWP_ASYNCWINDOWPOS,
            );
            HOOKS.with_borrow_mut(|h| h.placed = None);
            return;
        }
        let Some(frame) = frame_of(top) else { return };
        let scale = GetDpiForWindow(top).max(96) as f64 / 96.0;
        let px = |v: f64| (v * scale).round() as i32;
        let (x, y, w, h) = classify::place(
            kind(),
            frame,
            work_area_of(top),
            scale,
            px(TOTAL_H.load(Ordering::Relaxed) as f64),
            px(BAR_H),
        );
        let unchanged =
            HOOKS.with_borrow_mut(|hooks| hooks.placed.replace((x, y, w, h)) == Some((x, y, w, h)));
        if unchanged {
            return;
        }
        let _ = SetWindowPos(
            bar(),
            Some(HWND_TOPMOST),
            x,
            y,
            w,
            h,
            SWP_SHOWWINDOW | SWP_NOACTIVATE | SWP_ASYNCWINDOWPOS,
        );
        crate::trace::mark_once("dock", "placed+shown (native)");
    }
}

fn take_focus() {
    let Some(_) = target() else { return };
    crate::trace::begin("dock-focus", "focus-bar");
    // Makes Wisp the last to have sent input, so Windows lets it take the
    // keyboard; it also stops a released Alt opening the target's menu bar.
    crate::win::keyhook::tap_mask_key();
    // SAFETY: asks Windows to bring our own window forward.
    let granted = unsafe {
        let _ = SetForegroundWindow(bar());
        GetForegroundWindow() == bar()
    };
    crate::trace::mark("dock-focus", "SetForegroundWindow returned");
    let Some(app) = APP.get() else { return };
    // The page's field keeps the DOM focus while hidden, so there is nothing
    // left to do on the UI thread unless Windows refused (then tao's own way
    // of taking the focus gets a go).
    if !granted {
        let handle = app.clone();
        let _ = app.run_on_main_thread(move || {
            use tauri::Manager;
            if let Some(win) = handle.get_webview_window(super::LABEL) {
                let _ = win.set_focus();
            }
        });
    }
    let _ = app.emit("dock://focus", ());
}

/// Esc, or a folder picked: the keyboard goes back to the target. An Explorer
/// bar also goes away (until the activation key is pressed again).
fn give_focus_back() {
    if let Some(top) = target() {
        // SAFETY: the bar has the keyboard now, so it may hand it back.
        unsafe {
            let _ = SetForegroundWindow(top);
        }
        if kind() == TargetKind::Explorer {
            detach();
        }
    }
}

/// The keyboard focus is in something that does not take text.
fn focus_is_free(top: HWND) -> bool {
    // SAFETY: fills one GUITHREADINFO for the target's thread.
    unsafe {
        let thread = GetWindowThreadProcessId(top, None);
        let mut info = GUITHREADINFO {
            cbSize: size_of::<GUITHREADINFO>() as u32,
            ..Default::default()
        };
        if GetGUIThreadInfo(thread, &mut info).is_err() || info.hwndFocus.0.is_null() {
            return false;
        }
        classify::focus_allows_activation(&nav::class_name(info.hwndFocus))
    }
}

fn key_down(vk: u16) -> bool {
    // SAFETY: reads global key state only.
    unsafe { GetAsyncKeyState(vk as i32) < 0 }
}

/// Should the activation key be taken now? Posts what it should do if so: focus
/// the docked bar, or bring the bar up in the armed Explorer window.
fn should_activate() -> bool {
    const SHIFT: u16 = 0x10;
    const CTRL: u16 = 0x11;
    const ALT: u16 = 0x12;
    const LWIN: u16 = 0x5B;
    const RWIN: u16 = 0x5C;
    if key_down(CTRL) || key_down(ALT) || key_down(LWIN) || key_down(RWIN) {
        return false;
    }
    if key_down(SHIFT) != ACT_SHIFT.load(Ordering::Relaxed) {
        return false;
    }
    // SAFETY: a pure query.
    let foreground = unsafe { GetForegroundWindow() };
    if foreground.0.is_null() || !focus_is_free(foreground) {
        return false;
    }
    if target() == Some(foreground) {
        post(WM_FOCUS_BAR);
        return true;
    }
    if ARMED.load(Ordering::Relaxed) == foreground.0 as isize {
        post_with(WM_SUMMON, foreground.0 as usize);
        return true;
    }
    false
}

/// Eats the activation key when it would otherwise land on a list in the
/// target window. Kept tiny: Windows drops a hook that is slow.
unsafe extern "system" fn keyboard_hook(code: i32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    if code == HC_ACTION as i32 {
        // SAFETY: for HC_ACTION, lparam points at a KBDLLHOOKSTRUCT.
        let key = unsafe { &*(lparam.0 as *const KBDLLHOOKSTRUCT) };
        // Keys sent by other programs (remote tools, macros) are never ours to
        // take, down or up: only a real key press opens the bar.
        if !key.flags.contains(LLKHF_INJECTED) {
            let up = key.flags.contains(LLKHF_UP);
            if !up {
                // The layout can change while the target has the focus.
                let layout = foreground_layout();
                if layout.0 as isize != ACT_HKL.load(Ordering::Relaxed) {
                    resolve_activation_key(layout);
                }
            }
            let act = ACT_VK.load(Ordering::Relaxed);
            if act != 0 && key.vkCode == act {
                if up {
                    if ACT_HELD.swap(false, Ordering::Relaxed) {
                        return LRESULT(1);
                    }
                } else {
                    let stale = key.time.wrapping_sub(ACT_SEEN.load(Ordering::Relaxed)) > ACT_STALE_MS;
                    if ACT_HELD.load(Ordering::Relaxed) && stale {
                        ACT_HELD.store(false, Ordering::Relaxed);
                    }
                    if ACT_HELD.load(Ordering::Relaxed) {
                        ACT_SEEN.store(key.time, Ordering::Relaxed);
                        return LRESULT(1);
                    } else if should_activate() {
                        ACT_HELD.store(true, Ordering::Relaxed);
                        ACT_SEEN.store(key.time, Ordering::Relaxed);
                        return LRESULT(1);
                    }
                }
            }
        }
    }
    // SAFETY: passes the event on unchanged.
    unsafe { CallNextHookEx(None, code, wparam, lparam) }
}
