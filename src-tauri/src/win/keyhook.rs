//! Low-level keyboard hook for Wisp shortcuts that `RegisterHotKey` refuses
//! because Windows or another app already holds them (Win+Shift+C, say), the
//! way PowerToys does it. It runs only while such a shortcut is configured.
//!
//! PRIVACY: a `WH_KEYBOARD_LL` hook sees every key press. This one never
//! stores, logs or forwards them: each event is compared with the configured
//! shortcuts and dropped. The only state kept is whether a shortcut's own key
//! is still held, and the only thing sent on is which shortcut fired.
//!
//! The callback must stay tiny (no allocation, locks or IPC): Windows silently
//! removes a hook that is slower than `LowLevelHooksTimeout`.

/// How many shortcuts can be hooked (one per Wisp shortcut).
pub const SLOTS: usize = 4;

/// A key-down this long after the last one is a new press, not auto-repeat:
/// the key-up was lost (lock screen, elevated window). The slowest Windows
/// repeat delay is about a second.
const STALE_MS: u32 = 1500;

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Mods {
    pub win: bool,
    pub shift: bool,
    pub ctrl: bool,
    pub alt: bool,
}

const VK_SHIFT: u16 = 0x10;
const VK_CONTROL: u16 = 0x11;
const VK_MENU: u16 = 0x12;
const VK_LWIN: u16 = 0x5B;
const VK_RWIN: u16 = 0x5C;
const VK_RMENU: u16 = 0xA5;
const VK_TAB: u16 = 0x09;
const VK_ESCAPE: u16 = 0x1B;
const VK_SPACE: u16 = 0x20;
const VK_DELETE: u16 = 0x2E;
const VK_F1: u16 = 0x70;
const VK_F4: u16 = 0x73;
const VK_F24: u16 = 0x87;

impl Mods {
    /// Either Win, Shift, Ctrl or Alt key counts.
    fn read(down: impl Fn(u16) -> bool) -> Self {
        Self {
            win: down(VK_LWIN) || down(VK_RWIN),
            shift: down(VK_SHIFT),
            ctrl: down(VK_CONTROL),
            alt: down(VK_MENU),
        }
    }
}

/// A shortcut: exactly these modifiers plus one key.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Chord {
    pub mods: Mods,
    pub vk: u16,
}

impl Chord {
    /// Whether the hook may take this over. It needs Ctrl, Alt or Win (or an
    /// F-key), so ordinary typing is never captured, and the chords that
    /// switch, close or secure windows stay with Windows.
    pub fn hookable(self) -> bool {
        let Mods {
            win,
            shift,
            ctrl,
            alt,
        } = self.mods;
        if !(win || ctrl || alt || (VK_F1..=VK_F24).contains(&self.vk)) {
            return false;
        }
        let system = match self.vk {
            VK_TAB => alt || win,
            VK_F4 => alt,
            VK_ESCAPE => alt || ctrl || win,
            // The window menu with Shift; input language switching with Win.
            VK_SPACE => win || (alt && shift),
            VK_DELETE => ctrl && alt,
            // Lock the computer.
            vk => vk == b'L' as u16 && win,
        };
        !system
    }

    /// On an AltGr layout, Ctrl+Alt+key is how characters are typed.
    pub fn clashes_with_altgr(self, altgr_layout: bool) -> bool {
        altgr_layout && self.mods.ctrl && self.mods.alt
    }

    /// Packed for an atomic the callback can read; 0 means no shortcut.
    fn pack(chord: Option<Self>) -> u32 {
        chord.map_or(0, |c| {
            let m = c.mods;
            let bits = m.win as u32 | (m.shift as u32) << 1 | (m.ctrl as u32) << 2;
            c.vk as u32 | (bits | (m.alt as u32) << 3) << 16
        })
    }

    fn unpack(packed: u32) -> Option<Self> {
        (packed != 0).then_some(Self {
            vk: packed as u16,
            mods: Mods {
                win: packed & 1 << 16 != 0,
                shift: packed & 1 << 17 != 0,
                ctrl: packed & 1 << 18 != 0,
                alt: packed & 1 << 19 != 0,
            },
        })
    }
}

/// The virtual-key code for a key name as the global-shortcut plugin spells it
/// ("KeyC", "Digit1", "F12", "Space").
pub fn vk_from_code(code: &str) -> Option<u16> {
    let single = |rest: &str| match rest.as_bytes() {
        [c] => Some(*c as u16),
        _ => None,
    };
    if let Some(rest) = code.strip_prefix("Key") {
        return single(rest).filter(|c| (b'A' as u16..=b'Z' as u16).contains(c));
    }
    if let Some(rest) = code.strip_prefix("Digit") {
        return single(rest).filter(|c| (b'0' as u16..=b'9' as u16).contains(c));
    }
    if let Some(rest) = code.strip_prefix("Numpad") {
        if let Ok(n @ 0..=9) = rest.parse::<u16>() {
            return Some(0x60 + n);
        }
    }
    if let Some(Ok(n @ 1..=24)) = code.strip_prefix('F').map(str::parse::<u16>) {
        return Some(0x70 + n - 1);
    }
    Some(match code {
        "Backspace" => 0x08,
        "Tab" => 0x09,
        "Enter" => 0x0D,
        "Pause" => 0x13,
        "Escape" => 0x1B,
        "Space" => 0x20,
        "PageUp" => 0x21,
        "PageDown" => 0x22,
        "End" => 0x23,
        "Home" => 0x24,
        "ArrowLeft" => 0x25,
        "ArrowUp" => 0x26,
        "ArrowRight" => 0x27,
        "ArrowDown" => 0x28,
        "PrintScreen" => 0x2C,
        "Insert" => 0x2D,
        "Delete" => 0x2E,
        "Semicolon" => 0xBA,
        "Equal" => 0xBB,
        "Comma" => 0xBC,
        "Minus" => 0xBD,
        "Period" => 0xBE,
        "Slash" => 0xBF,
        "Backquote" => 0xC0,
        "BracketLeft" => 0xDB,
        "Backslash" => 0xDC,
        "BracketRight" => 0xDD,
        "Quote" => 0xDE,
        _ => return None,
    })
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Verdict {
    /// Not ours: let it through untouched.
    Pass,
    /// Auto-repeat or key-up of a shortcut's key: eat it.
    Swallow,
    /// A shortcut was pressed: eat the key and run slot's action.
    Fire(usize),
}

/// The only state the hook keeps: which shortcut keys it is holding back.
#[derive(Debug, Clone, Copy, Default)]
pub struct Matcher {
    /// Per slot, the swallowed key and when it last repeated.
    held: [Option<(u16, u32)>; SLOTS],
}

impl Matcher {
    pub const fn new() -> Self {
        Self {
            held: [None; SLOTS],
        }
    }

    /// `is_down` reports the keyboard as it was before this event; it is only
    /// asked when the key belongs to a shortcut. `altgr` says the keyboard
    /// layout has an AltGr key.
    pub fn on_key(
        &mut self,
        chords: [Option<Chord>; SLOTS],
        vk: u16,
        down: bool,
        time: u32,
        altgr: bool,
        is_down: impl Fn(u16) -> bool,
    ) -> Verdict {
        for held in &mut self.held {
            let Some((key, last)) = *held else { continue };
            if key != vk {
                continue;
            }
            if !down {
                *held = None;
                return Verdict::Swallow;
            }
            if time.wrapping_sub(last) <= STALE_MS {
                *held = Some((key, time));
                return Verdict::Swallow;
            }
            *held = None;
        }
        if !down || !chords.iter().flatten().any(|c| c.vk == vk) {
            return Verdict::Pass;
        }
        // Already down and not held by us: auto-repeat of an ordinary press,
        // e.g. C held first and Win+Shift added afterwards.
        if is_down(vk) {
            return Verdict::Pass;
        }
        // AltGr looks like Ctrl+Alt but types a character.
        if altgr && is_down(VK_RMENU) {
            return Verdict::Pass;
        }
        let pressed = Chord {
            mods: Mods::read(is_down),
            vk,
        };
        match chords.iter().position(|c| *c == Some(pressed)) {
            Some(slot) => {
                self.held[slot] = Some((vk, time));
                Verdict::Fire(slot)
            }
            None => Verdict::Pass,
        }
    }
}

#[cfg(windows)]
pub use win32::{altgr_layout, init, set, shutdown, tap_mask_key};

#[cfg(not(windows))]
pub fn init(_on_fire: impl Fn(usize) + Send + Sync + 'static) {}

#[cfg(not(windows))]
pub fn set(_slot: usize, chord: Option<Chord>) -> Result<(), String> {
    match chord {
        Some(_) => Err("keyboard hooks need Windows".into()),
        None => Ok(()),
    }
}

#[cfg(not(windows))]
pub fn shutdown() {}

#[cfg(not(windows))]
pub fn tap_mask_key() {}

#[cfg(not(windows))]
pub fn altgr_layout() -> bool {
    false
}

#[cfg(windows)]
mod win32 {
    use super::{Chord, Matcher, Verdict, SLOTS};
    use std::cell::Cell;
    use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
    use std::sync::{mpsc, Mutex, MutexGuard, OnceLock};
    use std::thread::JoinHandle;
    use windows::Win32::Foundation::{LPARAM, LRESULT, WPARAM};
    use windows::Win32::System::LibraryLoader::GetModuleHandleW;
    use windows::Win32::System::Threading::{
        GetCurrentThread, GetCurrentThreadId, SetThreadPriority, THREAD_PRIORITY_HIGHEST,
    };
    use windows::Win32::UI::Input::KeyboardAndMouse::{
        GetAsyncKeyState, GetKeyboardLayoutList, SendInput, VkKeyScanExW, HKL, INPUT, INPUT_0,
        INPUT_KEYBOARD, KEYBDINPUT, KEYBD_EVENT_FLAGS, KEYEVENTF_KEYUP, VIRTUAL_KEY,
    };
    use windows::Win32::UI::WindowsAndMessaging::{
        CallNextHookEx, GetMessageW, KillTimer, PeekMessageW, PostThreadMessageW, SetTimer,
        SetWindowsHookExW, UnhookWindowsHookEx, HC_ACTION, HHOOK, KBDLLHOOKSTRUCT, LLKHF_UP, MSG,
        PM_NOREMOVE, WH_KEYBOARD_LL, WM_APP, WM_QUIT, WM_TIMER,
    };

    const WM_FIRE: u32 = WM_APP + 1;
    /// Windows removes a slow hook without saying so and there is no way to
    /// ask, so a fresh one replaces it this often.
    const REFRESH_MS: u32 = 10_000;
    /// An unassigned virtual key (PowerToys uses one too).
    const MASK_KEY: u16 = 0xE8;

    static CHORDS: [AtomicU32; SLOTS] = [const { AtomicU32::new(0) }; SLOTS];
    static ON_FIRE: OnceLock<Box<dyn Fn(usize) + Send + Sync>> = OnceLock::new();
    static WORKER: Mutex<Option<(u32, JoinHandle<()>)>> = Mutex::new(None);
    /// Cached for the callback, which must not walk the layouts.
    static ALTGR: AtomicBool = AtomicBool::new(false);

    /// Whether a layout types any of these characters with Ctrl+Alt.
    fn has_altgr(layout: HKL) -> bool {
        // Latin, Latin extended and the euro sign.
        (0x21u16..0x250).chain([0x20AC]).any(|c| {
            // SAFETY: a pure lookup in the layout's tables.
            let found = unsafe { VkKeyScanExW(c, layout) };
            found != -1 && (found >> 8) & 0b110 == 0b110
        })
    }

    /// Whether any installed keyboard layout has AltGr. Also refreshes what
    /// the hook uses.
    pub fn altgr_layout() -> bool {
        let mut layouts = [HKL::default(); 32];
        // SAFETY: fills at most the length of the array.
        let count = unsafe { GetKeyboardLayoutList(Some(&mut layouts)) }.max(0) as usize;
        let found = layouts.iter().take(count).any(|l| has_altgr(*l));
        ALTGR.store(found, Ordering::Relaxed);
        found
    }

    thread_local! {
        static MATCHER: Cell<Matcher> = const { Cell::new(Matcher::new()) };
    }

    /// Sets what a hooked shortcut runs. Called on the hook thread, so it must
    /// only hand the work on.
    pub fn init(on_fire: impl Fn(usize) + Send + Sync + 'static) {
        let _ = ON_FIRE.set(Box::new(on_fire));
    }

    fn worker() -> MutexGuard<'static, Option<(u32, JoinHandle<()>)>> {
        WORKER.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// Hooks (or, with `None`, releases) one slot. The hook thread starts with
    /// the first shortcut and stops with the last.
    pub fn set(slot: usize, chord: Option<Chord>) -> Result<(), String> {
        let mut worker = worker();
        altgr_layout();
        CHORDS[slot].store(Chord::pack(chord), Ordering::SeqCst);
        if CHORDS.iter().all(|c| c.load(Ordering::SeqCst) == 0) {
            stop(&mut worker);
        } else if worker.as_ref().is_none_or(|(_, t)| t.is_finished()) {
            match start() {
                Ok(started) => *worker = Some(started),
                Err(e) => {
                    CHORDS[slot].store(0, Ordering::SeqCst);
                    return Err(e);
                }
            }
        }
        Ok(())
    }

    /// Unhooks everything; for quitting.
    pub fn shutdown() {
        let mut worker = worker();
        for chord in &CHORDS {
            chord.store(0, Ordering::SeqCst);
        }
        stop(&mut worker);
    }

    fn stop(worker: &mut Option<(u32, JoinHandle<()>)>) {
        if let Some((id, thread)) = worker.take() {
            // SAFETY: posts a quit message to our own thread.
            if unsafe { PostThreadMessageW(id, WM_QUIT, WPARAM(0), LPARAM(0)) }.is_ok() {
                let _ = thread.join();
            }
        }
    }

    fn start() -> Result<(u32, JoinHandle<()>), String> {
        let (ready, started) = mpsc::channel();
        let thread = std::thread::Builder::new()
            .name("wisp-keyhook".into())
            .spawn(move || run(ready))
            .map_err(|e| e.to_string())?;
        let id = started
            .recv()
            .map_err(|_| "the keyboard hook thread stopped".to_string())??;
        Ok((id, thread))
    }

    fn install() -> windows::core::Result<HHOOK> {
        // SAFETY: `hook` matches HOOKPROC and lives as long as the program.
        unsafe {
            let module = GetModuleHandleW(None)?;
            SetWindowsHookExW(WH_KEYBOARD_LL, Some(hook), Some(module.into()), 0)
        }
    }

    /// The hook thread: a low-level hook is only called while its thread pumps
    /// messages, so this does nothing else.
    fn run(ready: mpsc::Sender<Result<u32, String>>) {
        let mut message = MSG::default();
        // SAFETY: plain message-loop calls on the current thread.
        unsafe {
            // Creates the message queue before anyone posts to it.
            let _ = PeekMessageW(&mut message, None, 0, 0, PM_NOREMOVE);
            let _ = SetThreadPriority(GetCurrentThread(), THREAD_PRIORITY_HIGHEST);
            let mut hooked = match install() {
                Ok(hooked) => hooked,
                Err(e) => {
                    let _ = ready.send(Err(format!("could not install the keyboard hook: {e}")));
                    return;
                }
            };
            let _ = ready.send(Ok(GetCurrentThreadId()));
            let timer = SetTimer(None, 0, REFRESH_MS, None);
            while GetMessageW(&mut message, None, 0, 0).0 > 0 {
                match message.message {
                    WM_FIRE => {
                        if let Some(on_fire) = ON_FIRE.get() {
                            on_fire(message.wParam.0);
                        }
                    }
                    // New hook first, so there is no gap.
                    WM_TIMER => match install() {
                        Ok(fresh) => {
                            // Layouts can be added while running.
                            altgr_layout();
                            if UnhookWindowsHookEx(hooked).is_err() {
                                log::warn!("Windows had removed the keyboard hook; restored");
                            }
                            hooked = fresh;
                        }
                        Err(e) => log::warn!("keyboard hook refresh: {e}"),
                    },
                    _ => {}
                }
            }
            let _ = KillTimer(None, timer);
            let _ = UnhookWindowsHookEx(hooked);
        }
    }

    fn is_down(vk: u16) -> bool {
        // SAFETY: reads global key state only.
        unsafe { GetAsyncKeyState(vk as i32) < 0 }
    }

    /// Presses and releases a key that means nothing. While Win or Alt is held
    /// this stops their release opening the Start menu or a menu bar, and it
    /// makes Wisp the last process to send input, so it may take the foreground.
    pub fn tap_mask_key() {
        let key = |flags: KEYBD_EVENT_FLAGS| INPUT {
            r#type: INPUT_KEYBOARD,
            Anonymous: INPUT_0 {
                ki: KEYBDINPUT {
                    wVk: VIRTUAL_KEY(MASK_KEY),
                    dwFlags: flags,
                    ..Default::default()
                },
            },
        };
        let inputs = [key(KEYBD_EVENT_FLAGS(0)), key(KEYEVENTF_KEYUP)];
        // SAFETY: a fixed array of initialised keyboard inputs.
        unsafe { SendInput(&inputs, size_of::<INPUT>() as i32) };
    }

    unsafe extern "system" fn hook(code: i32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
        if code == HC_ACTION as i32 {
            // SAFETY: for HC_ACTION, lparam points at a KBDLLHOOKSTRUCT.
            let key = unsafe { &*(lparam.0 as *const KBDLLHOOKSTRUCT) };
            let chords = std::array::from_fn(|i| Chord::unpack(CHORDS[i].load(Ordering::Relaxed)));
            let mut matcher = MATCHER.get();
            let verdict = matcher.on_key(
                chords,
                key.vkCode as u16,
                !key.flags.contains(LLKHF_UP),
                key.time,
                ALTGR.load(Ordering::Relaxed),
                is_down,
            );
            // Stored before the mask key re-enters this function.
            MATCHER.set(matcher);
            match verdict {
                Verdict::Pass => {}
                Verdict::Swallow => return LRESULT(1),
                Verdict::Fire(slot) => {
                    tap_mask_key();
                    // SAFETY: posts to this thread's own queue.
                    unsafe {
                        let _ = PostThreadMessageW(
                            GetCurrentThreadId(),
                            WM_FIRE,
                            WPARAM(slot),
                            LPARAM(0),
                        );
                    }
                    return LRESULT(1);
                }
            }
        }
        // SAFETY: passes the event on unchanged.
        unsafe { CallNextHookEx(None, code, wparam, lparam) }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const C: u16 = b'C' as u16;
    const WIN_SHIFT_C: Chord = Chord {
        mods: Mods {
            win: true,
            shift: true,
            ctrl: false,
            alt: false,
        },
        vk: C,
    };
    const CHORDS: [Option<Chord>; SLOTS] = [None, Some(WIN_SHIFT_C), None, None];

    fn press(m: &mut Matcher, down_keys: &[u16], time: u32) -> Verdict {
        m.on_key(CHORDS, C, true, time, false, |vk| down_keys.contains(&vk))
    }

    fn release(m: &mut Matcher) -> Verdict {
        m.on_key(CHORDS, C, false, 0, false, |_| false)
    }

    #[test]
    fn fires_with_either_win_key() {
        for win in [VK_LWIN, VK_RWIN] {
            let mut m = Matcher::new();
            assert_eq!(press(&mut m, &[win, VK_SHIFT], 0), Verdict::Fire(1));
            assert_eq!(release(&mut m), Verdict::Swallow);
        }
    }

    #[test]
    fn modifiers_must_match_exactly() {
        for keys in [
            &[][..],
            &[VK_LWIN],
            &[VK_SHIFT],
            &[VK_LWIN, VK_SHIFT, VK_CONTROL],
            &[VK_LWIN, VK_SHIFT, VK_MENU],
        ] {
            let mut m = Matcher::new();
            assert_eq!(press(&mut m, keys, 0), Verdict::Pass, "{keys:?}");
            assert_eq!(release(&mut m), Verdict::Pass);
        }
    }

    #[test]
    fn repeat_is_swallowed_even_after_modifiers_are_released() {
        let mut m = Matcher::new();
        press(&mut m, &[VK_LWIN, VK_SHIFT], 0);
        assert_eq!(press(&mut m, &[VK_LWIN, VK_SHIFT], 500), Verdict::Swallow);
        assert_eq!(press(&mut m, &[], 530), Verdict::Swallow);
        assert_eq!(release(&mut m), Verdict::Swallow);
        assert_eq!(release(&mut m), Verdict::Pass);
    }

    #[test]
    fn a_lost_key_up_does_not_block_the_next_press() {
        let mut m = Matcher::new();
        press(&mut m, &[VK_LWIN, VK_SHIFT], 0);
        assert_eq!(
            press(&mut m, &[VK_LWIN, VK_SHIFT], 60_000),
            Verdict::Fire(1)
        );
    }

    #[test]
    fn a_key_already_down_is_not_a_new_press() {
        let mut m = Matcher::new();
        assert_eq!(press(&mut m, &[C, VK_LWIN, VK_SHIFT], 0), Verdict::Pass);
    }

    #[test]
    fn other_keys_are_never_inspected_further() {
        let mut m = Matcher::new();
        let verdict = m.on_key(CHORDS, b'X' as u16, true, 0, false, |_| {
            panic!("key state read for an unrelated key")
        });
        assert_eq!(verdict, Verdict::Pass);
    }

    #[test]
    fn same_key_with_other_modifiers_picks_its_slot() {
        let ctrl_c = Chord {
            mods: Mods {
                ctrl: true,
                alt: true,
                ..Mods::default()
            },
            vk: C,
        };
        let mut m = Matcher::new();
        let held = |vk| [VK_CONTROL, VK_MENU].contains(&vk);
        let verdict = m.on_key([Some(ctrl_c), Some(WIN_SHIFT_C), None, None], C, true, 0, false, held);
        assert_eq!(verdict, Verdict::Fire(0));
    }

    #[test]
    fn altgr_is_not_ctrl_alt() {
        let ctrl_alt_c = Chord {
            mods: Mods {
                ctrl: true,
                alt: true,
                ..Mods::default()
            },
            vk: C,
        };
        // What Windows reports while AltGr is held.
        let altgr = |vk| [VK_CONTROL, VK_MENU, VK_RMENU].contains(&vk);
        let chords = [Some(ctrl_alt_c), None, None, None];
        let verdict = Matcher::new().on_key(chords, C, true, 0, true, altgr);
        assert_eq!(verdict, Verdict::Pass);
        // Without AltGr in the layout, right Alt is just Alt.
        let verdict = Matcher::new().on_key(chords, C, true, 0, false, altgr);
        assert_eq!(verdict, Verdict::Fire(0));
        assert!(ctrl_alt_c.clashes_with_altgr(true));
        assert!(!ctrl_alt_c.clashes_with_altgr(false));
        assert!(!WIN_SHIFT_C.clashes_with_altgr(true));
    }

    #[test]
    fn only_modified_non_system_chords_are_hooked() {
        // (win, shift, ctrl, alt, key)
        let chord = |(win, shift, ctrl, alt, vk): (bool, bool, bool, bool, u16)| Chord {
            mods: Mods {
                win,
                shift,
                ctrl,
                alt,
            },
            vk,
        };
        let (t, f) = (true, false);
        for ok in [
            (t, t, f, f, C),
            (f, f, t, f, C),
            (f, f, f, t, VK_SPACE),
            (f, f, f, f, VK_F1),
            (f, t, f, f, VK_F24),
            (f, f, t, f, VK_F4),
        ] {
            assert!(chord(ok).hookable(), "{ok:?}");
        }
        for no in [
            (f, f, f, f, C),
            (f, t, f, f, C),
            (f, f, f, f, VK_SPACE),
            (f, f, f, t, VK_TAB),
            (f, t, f, t, VK_TAB),
            (t, f, f, f, VK_TAB),
            (f, f, f, t, VK_F4),
            (f, f, f, t, VK_ESCAPE),
            (f, f, t, f, VK_ESCAPE),
            (f, t, t, f, VK_ESCAPE),
            (f, f, t, t, VK_DELETE),
            (t, f, f, f, b'L' as u16),
            (t, f, f, f, VK_SPACE),
            (f, t, f, t, VK_SPACE),
        ] {
            assert!(!chord(no).hookable(), "{no:?}");
        }
    }

    #[test]
    fn chords_survive_packing() {
        assert_eq!(
            Chord::unpack(Chord::pack(Some(WIN_SHIFT_C))),
            Some(WIN_SHIFT_C)
        );
        assert_eq!(Chord::unpack(Chord::pack(None)), None);
    }

    #[test]
    fn maps_key_names() {
        assert_eq!(vk_from_code("KeyC"), Some(C));
        assert_eq!(vk_from_code("Digit7"), Some(b'7' as u16));
        assert_eq!(vk_from_code("F12"), Some(0x7B));
        assert_eq!(vk_from_code("F24"), Some(0x87));
        assert_eq!(vk_from_code("Numpad3"), Some(0x63));
        assert_eq!(vk_from_code("Space"), Some(0x20));
        assert_eq!(vk_from_code("F25"), None);
        assert_eq!(vk_from_code("MediaPlay"), None);
    }

    /// Sends real (synthetic) input, so it only runs on request:
    /// `cargo test live_hook -- --ignored`. Uses Win+Shift+F24, which nothing
    /// else binds.
    #[cfg(windows)]
    #[test]
    #[ignore = "sends keystrokes to the desktop"]
    fn live_hook_fires_once_and_unhooks() {
        use std::sync::mpsc;
        use std::time::Duration;
        use windows::Win32::UI::Input::KeyboardAndMouse::{
            SendInput, INPUT, INPUT_0, INPUT_KEYBOARD, KEYBDINPUT, KEYBD_EVENT_FLAGS,
            KEYEVENTF_KEYUP, VIRTUAL_KEY,
        };

        fn send(vk: u16, up: bool) {
            let input = INPUT {
                r#type: INPUT_KEYBOARD,
                Anonymous: INPUT_0 {
                    ki: KEYBDINPUT {
                        wVk: VIRTUAL_KEY(vk),
                        dwFlags: if up {
                            KEYEVENTF_KEYUP
                        } else {
                            KEYBD_EVENT_FLAGS(0)
                        },
                        ..Default::default()
                    },
                },
            };
            // SAFETY: one initialised keyboard input.
            unsafe { SendInput(&[input], size_of::<INPUT>() as i32) };
            std::thread::sleep(Duration::from_millis(20));
        }
        fn chord() {
            const F24: u16 = 0x87;
            send(VK_LWIN, false);
            send(VK_SHIFT, false);
            send(F24, false);
            send(F24, false); // auto-repeat
            send(F24, true);
            send(VK_SHIFT, true);
            send(VK_LWIN, true);
        }

        let (fired, fires) = mpsc::channel();
        init(move |slot| {
            let _ = fired.send(slot);
        });
        let f24 = Chord {
            mods: WIN_SHIFT_C.mods,
            vk: 0x87,
        };
        set(1, Some(f24)).unwrap();
        chord();
        assert_eq!(fires.recv_timeout(Duration::from_secs(2)), Ok(1));
        assert!(fires.recv_timeout(Duration::from_millis(300)).is_err());
        set(1, None).unwrap();
        chord();
        assert!(fires.recv_timeout(Duration::from_millis(300)).is_err());
        shutdown();
    }
}
