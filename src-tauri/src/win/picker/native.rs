//! The picker's Win32 side.
//!
//! Threads: the caller of [`pick`] owns the windows and moves them once per
//! display frame. Reading a screen pixel waits for the next composition (about
//! a frame), so a second thread does that, or it would hold the pill back. A
//! third owns the low-level mouse and keyboard hooks and does nothing else, so
//! nothing here can delay the pointer. All of it exists only while picking.

use super::*;
use crate::color::Format;
use std::cell::RefCell;
use std::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, Ordering};
use std::sync::{mpsc, Arc};
use std::time::{Duration, Instant};
use windows::core::{w, PCWSTR};
use windows::Win32::Foundation::{
    CloseHandle, COLORREF, HANDLE, HINSTANCE, HWND, LPARAM, LRESULT, POINT, RECT, SIZE, WPARAM,
};
use windows::Win32::Graphics::Dwm::{
    DwmExtendFrameIntoClientArea, DwmSetWindowAttribute, DWMSBT_TRANSIENTWINDOW,
    DWMWA_BORDER_COLOR, DWMWA_CAPTION_COLOR, DWMWA_COLOR_NONE, DWMWA_SYSTEMBACKDROP_TYPE,
    DWMWA_USE_IMMERSIVE_DARK_MODE, DWMWA_WINDOW_CORNER_PREFERENCE, DWMWCP_ROUND,
};
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::System::Registry::{RegGetValueW, HKEY_CURRENT_USER, RRF_RT_REG_DWORD};
use windows::Win32::System::Threading::{
    CreateWaitableTimerExW, GetCurrentThread, GetCurrentThreadId, SetThreadPriority,
    SetWaitableTimer, CREATE_WAITABLE_TIMER_HIGH_RESOLUTION, INFINITE, THREAD_PRIORITY_HIGHEST,
    TIMER_ALL_ACCESS,
};
use windows::Win32::UI::Controls::MARGINS;
use windows::Win32::UI::HiDpi::{
    GetDpiForMonitor, SetThreadDpiAwarenessContext, DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2,
    MDT_EFFECTIVE_DPI,
};
use windows::Win32::UI::Input::KeyboardAndMouse::{
    GetAsyncKeyState, VK_CONTROL, VK_LWIN, VK_MENU, VK_RWIN, VK_SHIFT,
};
use windows::Win32::UI::WindowsAndMessaging::*;

static OPEN: AtomicBool = AtomicBool::new(false);
/// The thread the hooks report to.
static TARGET: AtomicU32 = AtomicU32::new(0);

const PILL_CLASS: PCWSTR = w!("WispColorPicker");
const ZOOM_CLASS: PCWSTR = w!("WispColorZoom");
const TEXT_FACE: PCWSTR = w!("Segoe UI Variable Text");

const WM_COMMAND_FINISH: u32 = WM_APP + 1;
const WM_COMMAND_ZOOM: u32 = WM_APP + 2;
const WM_COMMAND_NUDGE: u32 = WM_APP + 3;

/// WinUI's `SurfaceStrokeColorDefault`, the same in both themes.
const STROKE: (Rgb, f32) = (
    Rgb {
        r: 117,
        g: 117,
        b: 117,
    },
    0.4,
);

/// The WinUI brushes that differ between light and dark.
#[derive(Clone, Copy)]
struct Theme {
    dark: bool,
    /// `TextFillColorPrimary`.
    text: (Rgb, f32),
    /// `LayerFillColorDefault`, behind the zoomed image.
    layer: (Rgb, f32),
    /// Only where the system backdrop is unavailable.
    solid: Rgb,
}

impl Theme {
    fn new(dark: bool) -> Self {
        let grey = |v: u8| Rgb::new(v, v, v);
        if dark {
            Self {
                dark,
                text: (grey(255), 1.0),
                layer: (grey(58), 0.3),
                solid: grey(44),
            }
        } else {
            Self {
                dark,
                text: (grey(0), 0.894),
                layer: (grey(255), 0.5),
                solid: grey(249),
            }
        }
    }

    /// Follows the Windows app mode.
    fn current() -> Self {
        let mut light = 1u32;
        let mut size = size_of::<u32>() as u32;
        // A missing value leaves the default (light), as Windows does.
        let _ = unsafe {
            RegGetValueW(
                HKEY_CURRENT_USER,
                w!("Software\\Microsoft\\Windows\\CurrentVersion\\Themes\\Personalize"),
                w!("AppsUseLightTheme"),
                RRF_RT_REG_DWORD,
                None,
                Some(&mut light as *mut u32 as *mut _),
                Some(&mut size),
            )
        };
        Self::new(light == 0)
    }
}

/// A memory DC holding a top-down 32-bit bitmap we can also read directly.
struct Surface {
    dc: HDC,
    bitmap: HBITMAP,
    previous: HGDIOBJ,
    bits: *mut u8,
    width: i32,
    height: i32,
}

impl Surface {
    fn new(width: i32, height: i32) -> Option<Self> {
        let info = BITMAPINFO {
            bmiHeader: BITMAPINFOHEADER {
                biSize: size_of::<BITMAPINFOHEADER>() as u32,
                biWidth: width,
                biHeight: -height,
                biPlanes: 1,
                biBitCount: 32,
                biCompression: BI_RGB.0,
                ..Default::default()
            },
            ..Default::default()
        };
        let mut bits = std::ptr::null_mut();
        // SAFETY: a plain DIB section, released in Drop.
        unsafe {
            let bitmap = CreateDIBSection(None, &info, DIB_RGB_COLORS, &mut bits, None, 0).ok()?;
            let dc = CreateCompatibleDC(None);
            let previous = SelectObject(dc, bitmap.into());
            Some(Self {
                dc,
                bitmap,
                previous,
                bits: bits as *mut u8,
                width,
                height,
            })
        }
    }

    fn pixels(&mut self) -> &mut [u8] {
        let len = self.width as usize * self.height as usize * 4;
        // SAFETY: the DIB section is exactly this long and lives with self.
        unsafe { std::slice::from_raw_parts_mut(self.bits, len) }
    }

    fn canvas(&mut self) -> Canvas<'_> {
        let (width, height) = (self.width, self.height);
        Canvas {
            pixels: self.pixels(),
            width,
            height,
        }
    }

    fn rgb(&mut self, x: i32, y: i32) -> Rgb {
        let i = (y * self.width + x) as usize * 4;
        let p = &self.pixels()[i..i + 3];
        Rgb::new(p[2], p[1], p[0])
    }
}

impl Drop for Surface {
    fn drop(&mut self) {
        unsafe {
            SelectObject(self.dc, self.previous);
            let _ = DeleteDC(self.dc);
            let _ = DeleteObject(self.bitmap.into());
        }
    }
}

/// Copies a block of the live screen. Wisp's picker windows are excluded from
/// capture, so they are never in it.
struct Screen(HDC);

impl Screen {
    fn new() -> Self {
        // SAFETY: released in Drop.
        Self(unsafe { GetDC(None) })
    }

    fn copy(&self, into: &Surface, x: i32, y: i32) -> bool {
        // SAFETY: copies into a surface of exactly this size.
        unsafe {
            let copied = BitBlt(
                into.dc,
                0,
                0,
                into.width,
                into.height,
                Some(self.0),
                x,
                y,
                SRCCOPY,
            );
            let _ = GdiFlush();
            copied.is_ok()
        }
    }
}

impl Drop for Screen {
    fn drop(&mut self) {
        unsafe { ReleaseDC(None, self.0) };
    }
}

/// What the two sides of the [`Sampler`] share.
#[derive(Default)]
struct Shared {
    /// Where to look: x and y.
    at: AtomicU64,
    /// 0 until something was read, else 1 in the top byte then RGB.
    colour: AtomicU32,
    stop: AtomicBool,
}

impl Shared {
    fn aim(&self, at: POINT) {
        let packed = (at.x as u32 as u64) << 32 | at.y as u32 as u64;
        self.at.store(packed, Ordering::Relaxed);
    }
}

fn read_pixel(screen: &Screen, dot: &mut Surface, at: POINT) -> Option<Rgb> {
    screen.copy(dot, at.x, at.y).then(|| dot.rgb(0, 0))
}

/// Keeps reading the one pixel under the pointer, once per frame.
struct Sampler {
    shared: Arc<Shared>,
    join: Option<std::thread::JoinHandle<()>>,
}

impl Sampler {
    fn start(at: POINT, frame: Duration) -> Option<Self> {
        let shared = Arc::new(Shared::default());
        shared.aim(at);
        let theirs = shared.clone();
        let join = std::thread::Builder::new()
            .name("wisp-picksample".into())
            .spawn(move || {
                // SAFETY: only affects this thread.
                unsafe { SetThreadDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2) };
                let screen = Screen::new();
                let Some(mut dot) = Surface::new(1, 1) else {
                    return;
                };
                while !theirs.stop.load(Ordering::Relaxed) {
                    let began = Instant::now();
                    let packed = theirs.at.load(Ordering::Relaxed);
                    let at = POINT {
                        x: (packed >> 32) as u32 as i32,
                        y: packed as u32 as i32,
                    };
                    // Fails on the lock screen; keep what was last read.
                    if let Some(c) = read_pixel(&screen, &mut dot, at) {
                        let packed = u32::from_be_bytes([1, c.r, c.g, c.b]);
                        theirs.colour.store(packed, Ordering::Relaxed);
                    }
                    // The read usually waits a frame by itself.
                    let spent = began.elapsed();
                    if spent < frame / 2 {
                        std::thread::sleep(frame - spent);
                    }
                }
            })
            .ok()?;
        Some(Self {
            shared,
            join: Some(join),
        })
    }

    fn latest(&self) -> Option<Rgb> {
        let [read, r, g, b] = self.shared.colour.load(Ordering::Relaxed).to_be_bytes();
        (read == 1).then(|| Rgb::new(r, g, b))
    }
}

impl Drop for Sampler {
    fn drop(&mut self) {
        self.shared.stop.store(true, Ordering::Relaxed);
        if let Some(join) = self.join.take() {
            let _ = join.join();
        }
    }
}

unsafe fn font(px: i32, weight: u32) -> HFONT {
    CreateFontW(
        -px,
        0,
        0,
        0,
        weight as i32,
        0,
        0,
        0,
        DEFAULT_CHARSET,
        OUT_DEFAULT_PRECIS,
        CLIP_DEFAULT_PRECIS,
        // Greyscale smoothing: the coverage becomes our alpha.
        ANTIALIASED_QUALITY,
        0,
        TEXT_FACE,
    )
}

fn text_width(value: &str, px_size: i32) -> i32 {
    let Some(probe) = Surface::new(1, 1) else {
        return 0;
    };
    let wide: Vec<u16> = value.encode_utf16().collect();
    let mut size = SIZE::default();
    // SAFETY: the font is selected out again before it is deleted.
    unsafe {
        let face = font(px_size, FW_SEMIBOLD.0);
        let previous = SelectObject(probe.dc, face.into());
        let _ = GetTextExtentPoint32W(probe.dc, &wide, &mut size);
        SelectObject(probe.dc, previous);
        let _ = DeleteObject(face.into());
    }
    size.cx
}

/// Draws one vertically centred line onto premultiplied alpha. GDI ignores
/// alpha, so it renders a white-on-black mask that is blended in by hand.
fn draw_text(target: &mut Surface, value: &str, x: i32, px_size: i32, colour: (Rgb, f32)) {
    let Some(mut mask) = Surface::new(target.width, target.height) else {
        return;
    };
    let mut wide: Vec<u16> = value.encode_utf16().collect();
    let mut rect = RECT {
        left: x,
        top: 0,
        right: target.width,
        bottom: target.height,
    };
    // SAFETY: the font is selected out again before it is deleted.
    unsafe {
        let face = font(px_size, FW_SEMIBOLD.0);
        let previous = SelectObject(mask.dc, face.into());
        SetBkMode(mask.dc, TRANSPARENT);
        SetTextColor(mask.dc, COLORREF(0x00FF_FFFF));
        DrawTextW(
            mask.dc,
            &mut wide,
            &mut rect,
            DT_SINGLELINE | DT_VCENTER | DT_NOPREFIX | DT_LEFT,
        );
        SelectObject(mask.dc, previous);
        let _ = DeleteObject(face.into());
        let _ = GdiFlush();
    }
    let (width, height) = (target.width, target.height);
    let mut canvas = target.canvas();
    for y in 0..height {
        for x in 0..width {
            let coverage = mask.rgb(x, y).g as f32 / 255.0;
            canvas.blend(x, y, colour.0, colour.1 * coverage);
        }
    }
}

fn register(class: PCWSTR, proc: WNDPROC) -> Option<HINSTANCE> {
    // SAFETY: registering fails harmlessly when already done.
    unsafe {
        let instance: HINSTANCE = GetModuleHandleW(None).ok()?.into();
        RegisterClassW(&WNDCLASSW {
            lpfnWndProc: proc,
            hInstance: instance,
            lpszClassName: class,
            hCursor: LoadCursorW(None, IDC_CROSS).unwrap_or_default(),
            ..Default::default()
        });
        Some(instance)
    }
}

// ---- The pill ------------------------------------------------------------

thread_local! {
    /// What the pill paints: this thread's picker only.
    static PILL: RefCell<Option<Surface>> = const { RefCell::new(None) };
}

unsafe extern "system" fn pill_proc(
    window: HWND,
    message: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    match message {
        // The whole window is client area; DWM still rounds and shadows it.
        WM_NCCALCSIZE if wparam.0 != 0 => LRESULT(0),
        // Always drawn as if active, or the acrylic turns solid.
        WM_NCACTIVATE => DefWindowProcW(window, message, WPARAM(1), lparam),
        WM_NCHITTEST => LRESULT(HTTRANSPARENT as isize),
        WM_ERASEBKGND => LRESULT(1),
        WM_PAINT => {
            let mut ps = PAINTSTRUCT::default();
            let dc = BeginPaint(window, &mut ps);
            PILL.with(|p| {
                if let Some(s) = p.borrow().as_ref() {
                    let _ = BitBlt(dc, 0, 0, s.width, s.height, Some(s.dc), 0, 0, SRCCOPY);
                }
            });
            let _ = EndPaint(window, &ps);
            LRESULT(0)
        }
        _ => DefWindowProcW(window, message, wparam, lparam),
    }
}

struct Pill {
    window: HWND,
    theme: Theme,
    backdrop: bool,
    /// What is drawn now: colour and scale.
    drawn: Option<(Rgb, u32)>,
    size: (i32, i32),
    placed: Rect,
    shown: bool,
}

unsafe fn attribute<T>(
    window: HWND,
    id: windows::Win32::Graphics::Dwm::DWMWINDOWATTRIBUTE,
    value: T,
) -> bool {
    DwmSetWindowAttribute(
        window,
        id,
        &value as *const T as *const _,
        size_of::<T>() as u32,
    )
    .is_ok()
}

impl Pill {
    fn new(theme: Theme) -> Option<Self> {
        let instance = register(PILL_CLASS, Some(pill_proc))?;
        // SAFETY: the window is owned by this thread and destroyed in Drop.
        unsafe {
            let window = CreateWindowExW(
                WS_EX_TOPMOST | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE,
                PILL_CLASS,
                w!("Wisp colour picker"),
                // The frame is never drawn; it gets the window Windows 11
                // corners, shadow and backdrop. No caption: Windows would
                // paint it in the accent colour.
                WS_POPUP | WS_THICKFRAME,
                0,
                0,
                1,
                1,
                None,
                None,
                Some(instance),
                None,
            )
            .ok()?;
            attribute(
                window,
                DWMWA_USE_IMMERSIVE_DARK_MODE,
                windows::core::BOOL::from(theme.dark),
            );
            attribute(window, DWMWA_WINDOW_CORNER_PREFERENCE, DWMWCP_ROUND);
            // Both overrule "accent colour on title bars and borders".
            attribute(window, DWMWA_CAPTION_COLOR, DWMWA_COLOR_NONE);
            // `SurfaceStrokeColorDefault` as it looks over the card.
            let border = if theme.dark {
                0x0042_4242u32
            } else {
                0x00D0_D0D0
            };
            attribute(window, DWMWA_BORDER_COLOR, COLORREF(border));
            let margins = MARGINS {
                cxLeftWidth: -1,
                cxRightWidth: -1,
                cyTopHeight: -1,
                cyBottomHeight: -1,
            };
            let backdrop = DwmExtendFrameIntoClientArea(window, &margins).is_ok()
                && attribute(window, DWMWA_SYSTEMBACKDROP_TYPE, DWMSBT_TRANSIENTWINDOW);
            let _ = SetWindowDisplayAffinity(window, WDA_EXCLUDEFROMCAPTURE);
            Some(Self {
                window,
                theme,
                backdrop,
                drawn: None,
                size: (0, 0),
                placed: Rect::default(),
                shown: false,
            })
        }
    }

    fn draw(&mut self, rgb: Rgb, format: Format, scale: f32) {
        let key = (rgb, scale.to_bits());
        if self.drawn == Some(key) {
            return;
        }
        let code = rgb.format(format);
        let font_px = px(14.0, scale);
        // In steps, so the window is not resized for every pixel of text.
        let step = px(4.0, scale).max(1);
        let size = pill_size((text_width(&code, font_px) + step - 1) / step * step, scale);
        let Some(mut surface) = Surface::new(size.0, size.1) else {
            return;
        };
        {
            let mut canvas = surface.canvas();
            if !self.backdrop {
                canvas.fill(
                    Rect {
                        x: 0,
                        y: 0,
                        w: size.0,
                        h: size.1,
                    },
                    self.theme.solid,
                    1.0,
                );
            }
            let swatch = Rect {
                x: px(9.0, scale),
                y: px(9.0, scale),
                w: px(32.0, scale),
                h: px(32.0, scale),
            };
            canvas.round_rect(
                swatch,
                4.0 * scale,
                (rgb, 1.0),
                Some((STROKE.0, STROKE.1, scale)),
            );
        }
        draw_text(
            &mut surface,
            &code,
            px(49.0, scale),
            font_px,
            self.theme.text,
        );
        PILL.with(|p| *p.borrow_mut() = Some(surface));
        self.drawn = Some(key);
        self.size = size;
        // SAFETY: our own window.
        unsafe {
            let _ = InvalidateRect(Some(self.window), None, false);
        }
    }

    /// Moves it beside the pointer, above everything else.
    fn place(&mut self, at: POINT, monitor: &Monitor) {
        if self.size.0 == 0 {
            return;
        }
        let (x, y) = place_pill((at.x, at.y), self.size, monitor.bounds, monitor.scale);
        let rect = Rect {
            x,
            y,
            w: self.size.0,
            h: self.size.1,
        };
        // SAFETY: our own window.
        unsafe {
            if rect != self.placed || !self.shown {
                let resized = (rect.w, rect.h) != (self.placed.w, self.placed.h);
                self.placed = rect;
                // Moving alone is a third of the cost of a full update.
                let flags = if resized || !self.shown {
                    SWP_NOACTIVATE
                } else {
                    SWP_NOACTIVATE
                        | SWP_NOSIZE
                        | SWP_NOZORDER
                        | SWP_NOREDRAW
                        | SWP_DEFERERASE
                        | SWP_NOSENDCHANGING
                };
                let _ = SetWindowPos(self.window, Some(HWND_TOPMOST), x, y, rect.w, rect.h, flags);
            }
            // Paints now if the content changed.
            let _ = UpdateWindow(self.window);
            if !self.shown {
                self.shown = true;
                let _ = ShowWindow(self.window, SW_SHOWNOACTIVATE);
                SendMessageW(self.window, WM_NCACTIVATE, Some(WPARAM(1)), Some(LPARAM(0)));
                let _ = UpdateWindow(self.window);
            }
        }
    }

    /// Back above menus, tooltips and the zoom window.
    fn raise(&self) {
        unsafe {
            let _ = SetWindowPos(
                self.window,
                Some(HWND_TOPMOST),
                0,
                0,
                0,
                0,
                SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE,
            );
        }
    }
}

impl Drop for Pill {
    fn drop(&mut self) {
        PILL.with(|p| p.borrow_mut().take());
        unsafe {
            let _ = DestroyWindow(self.window);
        }
    }
}

// ---- The zoom window -----------------------------------------------------

unsafe extern "system" fn zoom_proc(
    window: HWND,
    message: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    DefWindowProcW(window, message, wparam, lparam)
}

struct Zoom {
    window: HWND,
    theme: Theme,
    /// 0 is closed.
    level: i32,
    /// The pixels around the pointer when the zoom opened.
    source: Vec<Rgb>,
    /// Where it opened; the window stays centred here.
    centre: (f32, f32),
    scale: f32,
    /// Image size in DIPs now, and the resize in progress.
    dip: f32,
    from: f32,
    started: Instant,
    /// What is on screen: image size and pointer, in pixels.
    drawn: Option<(i32, (i32, i32))>,
    /// The empty card and the surface drawn into, kept for one image size.
    cache: Option<(i32, Surface, Surface)>,
}

impl Zoom {
    fn new(theme: Theme) -> Option<Self> {
        let instance = register(ZOOM_CLASS, Some(zoom_proc))?;
        // SAFETY: the window is owned by this thread and destroyed in Drop.
        let window = unsafe {
            let window = CreateWindowExW(
                WS_EX_LAYERED
                    | WS_EX_TRANSPARENT
                    | WS_EX_TOPMOST
                    | WS_EX_TOOLWINDOW
                    | WS_EX_NOACTIVATE,
                ZOOM_CLASS,
                w!("Wisp colour zoom"),
                WS_POPUP,
                0,
                0,
                1,
                1,
                None,
                None,
                Some(instance),
                None,
            )
            .ok()?;
            let _ = SetWindowDisplayAffinity(window, WDA_EXCLUDEFROMCAPTURE);
            window
        };
        Some(Self {
            window,
            theme,
            level: 0,
            source: Vec::new(),
            centre: (0.0, 0.0),
            scale: 1.0,
            dip: 0.0,
            from: 0.0,
            started: Instant::now(),
            drawn: None,
            cache: None,
        })
    }

    /// One wheel notch in (`up`) or out.
    fn step(&mut self, up: bool, at: POINT, monitor: &Monitor, screen: &Screen) {
        let level = (self.level + if up { 1 } else { -1 }).clamp(0, MAX_ZOOM);
        if level == self.level {
            return;
        }
        if level == 0 {
            self.close();
            return;
        }
        if self.level == 0 {
            let Some(mut shot) = Surface::new(ZOOM_SOURCE, ZOOM_SOURCE) else {
                return;
            };
            let half = ZOOM_SOURCE / 2;
            if !screen.copy(&shot, at.x - half, at.y - half) {
                return;
            }
            self.source = (0..ZOOM_SOURCE * ZOOM_SOURCE)
                .map(|i| shot.rgb(i % ZOOM_SOURCE, i / ZOOM_SOURCE))
                .collect();
            self.centre = (at.x as f32 + 0.5, at.y as f32 + 0.5);
            self.scale = monitor.scale;
            self.dip = zoom_dip(level);
            self.from = self.dip;
        } else {
            self.from = self.dip;
            self.started = Instant::now();
        }
        self.level = level;
        self.drawn = None;
        // The zoom stays; only a new snapshot or size needs a new card.
        self.cache = None;
    }

    fn close(&mut self) {
        self.level = 0;
        self.source = Vec::new();
        self.drawn = None;
        self.cache = None;
        unsafe {
            let _ = ShowWindow(self.window, SW_HIDE);
        }
    }

    /// Redraws if needed and returns the snapshot colour under the pointer,
    /// or None when it is closed or the pointer is outside the image.
    fn frame(&mut self, at: POINT, now: Instant) -> Option<Rgb> {
        if self.level == 0 {
            return None;
        }
        let target = zoom_dip(self.level);
        let t = now.saturating_duration_since(self.started).as_secs_f32() * 1000.0;
        self.dip = if self.from == target {
            target
        } else {
            zoom_ease(self.from, target, t / ZOOM_ANIMATION_MS)
        };
        if self.dip == target {
            self.from = target;
        }
        let size = px(self.dip, self.scale).max(1);
        let pointer = (
            at.x as f32 + 0.5 - self.centre.0 + size as f32 / 2.0,
            at.y as f32 + 0.5 - self.centre.1 + size as f32 / 2.0,
        );
        let cell = zoom_cell(pointer, size);
        // Outside the image the grid is gone, so one drawing covers it all.
        let key = (
            size,
            cell.map_or((-1, -1), |_| (pointer.0 as i32, pointer.1 as i32)),
        );
        if self.drawn != Some(key) && self.render(size, pointer) {
            self.drawn = Some(key);
        }
        cell.map(|(x, y)| self.source[(y * ZOOM_SOURCE + x) as usize])
    }

    /// The card: 4px corners, a 1px stroke and 3px around the image.
    fn compose(&mut self, size: i32, pointer: (f32, f32)) -> Option<&Surface> {
        let inset = px(4.0, self.scale);
        let side = size + 2 * inset;
        if self.cache.as_ref().is_none_or(|(s, ..)| *s != size) {
            let mut card = Surface::new(side, side)?;
            card.canvas().round_rect(
                Rect {
                    x: 0,
                    y: 0,
                    w: side,
                    h: side,
                },
                4.0 * self.scale,
                self.theme.layer,
                Some((STROKE.0, STROKE.1, self.scale)),
            );
            self.cache = Some((size, card, Surface::new(side, side)?));
        }
        let (_, card, surface) = self.cache.as_mut()?;
        surface.pixels().copy_from_slice(card.pixels());
        draw_zoom(
            &mut surface.canvas(),
            (inset, inset),
            size,
            self.scale,
            &self.source,
            pointer,
        );
        Some(surface)
    }

    fn render(&mut self, size: i32, pointer: (f32, f32)) -> bool {
        let (window, centre) = (self.window, self.centre);
        let Some(surface) = self.compose(size, pointer) else {
            return false;
        };
        let side = surface.width;
        let at = POINT {
            x: (centre.0 - side as f32 / 2.0).round() as i32,
            y: (centre.1 - side as f32 / 2.0).round() as i32,
        };
        // SAFETY: our own window and surface.
        unsafe {
            let shown = layered(window, surface, at);
            if shown && !IsWindowVisible(window).as_bool() {
                let _ = ShowWindow(window, SW_SHOWNOACTIVATE);
            }
            shown
        }
    }
}

impl Drop for Zoom {
    fn drop(&mut self) {
        unsafe {
            let _ = DestroyWindow(self.window);
        }
    }
}

unsafe fn layered(window: HWND, surface: &Surface, at: POINT) -> bool {
    let size = SIZE {
        cx: surface.width,
        cy: surface.height,
    };
    let alpha = BLENDFUNCTION {
        BlendOp: AC_SRC_OVER as u8,
        BlendFlags: 0,
        SourceConstantAlpha: 255,
        AlphaFormat: AC_SRC_ALPHA as u8,
    };
    UpdateLayeredWindow(
        window,
        None,
        Some(&at),
        Some(&size),
        Some(surface.dc),
        Some(&POINT::default()),
        COLORREF(0),
        Some(&alpha),
        ULW_ALPHA,
    )
    .is_ok()
}

// ---- One picking session --------------------------------------------------

#[derive(Clone, Copy)]
struct Monitor {
    handle: HMONITOR,
    bounds: Rect,
    scale: f32,
    /// One display frame.
    frame: Duration,
}

impl Monitor {
    fn handle_at(at: POINT) -> HMONITOR {
        unsafe { MonitorFromPoint(at, MONITOR_DEFAULTTONEAREST) }
    }

    fn at(at: POINT) -> Self {
        let handle = Self::handle_at(at);
        let mut info = MONITORINFOEXW::default();
        info.monitorInfo.cbSize = size_of::<MONITORINFOEXW>() as u32;
        let (mut dpi, mut dpi_y) = (96u32, 96u32);
        let mut mode = DEVMODEW {
            dmSize: size_of::<DEVMODEW>() as u16,
            ..Default::default()
        };
        let mut hz = 60;
        // SAFETY: out-parameters of the sizes declared above.
        unsafe {
            let _ = GetMonitorInfoW(handle, &mut info.monitorInfo);
            let _ = GetDpiForMonitor(handle, MDT_EFFECTIVE_DPI, &mut dpi, &mut dpi_y);
            let device = PCWSTR(info.szDevice.as_ptr());
            if EnumDisplaySettingsW(device, ENUM_CURRENT_SETTINGS, &mut mode).as_bool()
                && mode.dmDisplayFrequency > 1
            {
                hz = mode.dmDisplayFrequency.min(480);
            }
        }
        let r = info.monitorInfo.rcMonitor;
        Self {
            handle,
            bounds: Rect {
                x: r.left,
                y: r.top,
                w: r.right - r.left,
                h: r.bottom - r.top,
            },
            scale: dpi as f32 / 96.0,
            frame: Duration::from_secs(1) / hz,
        }
    }
}

struct Session {
    format: Format,
    screen: Screen,
    sampler: Sampler,
    zoom: Zoom,
    pill: Pill,
    monitor: Monitor,
    /// The colour the pill shows.
    colour: Option<Rgb>,
    raised: Instant,
}

impl Session {
    fn new(format: Format, theme: Theme, at: POINT) -> Option<Self> {
        let monitor = Monitor::at(at);
        Some(Self {
            format,
            screen: Screen::new(),
            sampler: Sampler::start(at, monitor.frame)?,
            zoom: Zoom::new(theme)?,
            pill: Pill::new(theme)?,
            monitor,
            colour: None,
            raised: Instant::now(),
        })
    }

    fn follow(&mut self, at: POINT) {
        if Monitor::handle_at(at) != self.monitor.handle {
            self.monitor = Monitor::at(at);
        }
    }

    /// One display frame with the pointer at `at`. Never waits for the screen.
    fn frame(&mut self, at: POINT) {
        self.follow(at);
        self.sampler.shared.aim(at);
        let colour = self
            .zoom
            .frame(at, Instant::now())
            .or_else(|| self.sampler.latest());
        self.colour = colour.or(self.colour);
        self.show(at);
    }

    /// The colour exactly at `at`, for a pick: reads the screen right now.
    fn colour_at(&mut self, at: POINT) -> Option<Rgb> {
        let zoomed = self.zoom.frame(at, Instant::now());
        zoomed
            .or_else(|| read_pixel(&self.screen, &mut Surface::new(1, 1)?, at))
            .or(self.colour)
    }

    fn show(&mut self, at: POINT) {
        if let Some(rgb) = self.colour {
            self.pill.draw(rgb, self.format, self.monitor.scale);
            self.pill.place(at, &self.monitor);
            if self.raised.elapsed() > Duration::from_millis(500) {
                self.raised = Instant::now();
                self.pill.raise();
            }
        }
    }

    fn zoom(&mut self, notches: i32, at: POINT) {
        self.follow(at);
        let opening = self.zoom.level == 0;
        for _ in 0..notches.abs() {
            self.zoom.step(notches > 0, at, &self.monitor, &self.screen);
        }
        self.frame(at);
        // The pill stays above a zoom window that has just appeared.
        if opening && self.zoom.level > 0 {
            self.pill.raise();
        }
    }
}

// ---- Crosshair -----------------------------------------------------------

/// Reloads the user's own cursors. Safe to call at any time.
pub fn restore_cursor() {
    // SAFETY: re-reads the cursor scheme; changes no setting.
    unsafe {
        let _ = SystemParametersInfoW(
            SPI_SETCURSORS,
            0,
            None,
            SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS(0),
        );
    }
}

/// The system cursors replaced by a crosshair for as long as this lives. The
/// change is not written to the registry.
struct Crosshair;

impl Crosshair {
    fn new() -> Self {
        // Arrow, text, crosshair, up, the five resize ones, no, hand and
        // app-starting.
        let ids = [
            32512u32, 32513, 32515, 32516, 32642, 32643, 32644, 32645, 32646, 32648, 32649, 32650,
        ];
        // SAFETY: SetSystemCursor takes ownership of each copy.
        unsafe {
            if let Ok(cross) = LoadCursorW(None, IDC_CROSS) {
                let copies: Vec<_> = ids.iter().map(|_| CopyIcon(HICON(cross.0))).collect();
                for (id, copy) in ids.into_iter().zip(copies) {
                    if let Ok(copy) = copy {
                        let _ = SetSystemCursor(HCURSOR(copy.0), SYSTEM_CURSOR_ID(id));
                    }
                }
            }
        }
        Self
    }
}

impl Drop for Crosshair {
    fn drop(&mut self) {
        restore_cursor();
    }
}

/// For quitting while picking: the hooks die with the process, the crosshair
/// would not.
pub fn shutdown() {
    if OPEN.load(Ordering::SeqCst) {
        restore_cursor();
    }
}

// ---- Hooks ---------------------------------------------------------------

thread_local! {
    static INPUT: RefCell<Input> = RefCell::new(Input::default());
}

fn down(vk: u16) -> bool {
    // SAFETY: reads global key state only.
    unsafe { GetAsyncKeyState(vk as i32) < 0 }
}

/// Runs the event through [`Input`] and reports to the picker thread. True
/// means swallow it.
fn deliver(event: Event, at: POINT) -> bool {
    let (swallow, command) = INPUT.with(|i| {
        i.try_borrow_mut()
            .map_or((false, None), |mut i| i.handle(event))
    });
    if let Some(command) = command {
        let pair = |x: i32, y: i32| LPARAM((((y as u32) << 16) | (x as u32 & 0xFFFF)) as isize);
        let (message, wparam, lparam) = match command {
            Command::Finish(choice) => (WM_COMMAND_FINISH, choice as usize, pair(at.x, at.y)),
            Command::Zoom(notches) => (WM_COMMAND_ZOOM, notches as usize, pair(at.x, at.y)),
            Command::Nudge(x, y) => (WM_COMMAND_NUDGE, 0, pair(x, y)),
        };
        // SAFETY: posts to the picker thread, which has a queue by now.
        unsafe {
            let _ = PostThreadMessageW(
                TARGET.load(Ordering::SeqCst),
                message,
                WPARAM(wparam),
                lparam,
            );
        }
    }
    swallow
}

/// The two signed halves of a posted point.
fn unpair(lparam: LPARAM) -> POINT {
    POINT {
        x: (lparam.0 & 0xFFFF) as i16 as i32,
        y: ((lparam.0 >> 16) & 0xFFFF) as i16 as i32,
    }
}

unsafe extern "system" fn mouse_hook(code: i32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    if code == HC_ACTION as i32 {
        // SAFETY: for HC_ACTION, lparam points at an MSLLHOOKSTRUCT.
        let mouse = unsafe { &*(lparam.0 as *const MSLLHOOKSTRUCT) };
        let button = |button, down| Some(Event::Button { button, down });
        let event = match wparam.0 as u32 {
            WM_LBUTTONDOWN => button(Button::Left, true),
            WM_LBUTTONUP => button(Button::Left, false),
            WM_MBUTTONDOWN => button(Button::Middle, true),
            WM_MBUTTONUP => button(Button::Middle, false),
            WM_RBUTTONDOWN => button(Button::Right, true),
            WM_RBUTTONUP => button(Button::Right, false),
            WM_XBUTTONDOWN => button(Button::Extra, true),
            WM_XBUTTONUP => button(Button::Extra, false),
            WM_MOUSEWHEEL => Some(Event::Wheel((mouse.mouseData >> 16) as i16 as i32)),
            // Moves are never touched.
            _ => None,
        };
        if event.is_some_and(|e| deliver(e, mouse.pt)) {
            return LRESULT(1);
        }
    }
    // SAFETY: passes the event on unchanged.
    unsafe { CallNextHookEx(None, code, wparam, lparam) }
}

/// Only the picker's own keys are acted on; nothing is recorded.
unsafe extern "system" fn key_hook(code: i32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    if code == HC_ACTION as i32 {
        // SAFETY: for HC_ACTION, lparam points at a KBDLLHOOKSTRUCT.
        let key = unsafe { &*(lparam.0 as *const KBDLLHOOKSTRUCT) };
        let vk = key.vkCode as u16;
        if KEYS.contains(&vk) {
            let event = Event::Key {
                vk,
                down: !key.flags.contains(LLKHF_UP),
                ctrl: down(VK_CONTROL.0),
                shift: down(VK_SHIFT.0),
                system: down(VK_MENU.0) || down(VK_LWIN.0) || down(VK_RWIN.0),
            };
            if deliver(event, POINT::default()) {
                return LRESULT(1);
            }
        }
    }
    // SAFETY: passes the event on unchanged.
    unsafe { CallNextHookEx(None, code, wparam, lparam) }
}

/// The hook thread; unhooks and stops when dropped.
struct Hooks {
    thread: u32,
    join: Option<std::thread::JoinHandle<()>>,
}

impl Hooks {
    fn start() -> Option<Self> {
        let (ready, started) = mpsc::channel();
        let join = std::thread::Builder::new()
            .name("wisp-pickhook".into())
            .spawn(move || run_hooks(ready))
            .ok()?;
        let thread = started.recv().ok()??;
        Some(Self {
            thread,
            join: Some(join),
        })
    }
}

fn run_hooks(ready: mpsc::Sender<Option<u32>>) {
    let mut message = MSG::default();
    // SAFETY: hooks are installed and removed on this thread, which pumps.
    unsafe {
        SetThreadDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
        let _ = PeekMessageW(&mut message, None, 0, 0, PM_NOREMOVE);
        let _ = SetThreadPriority(GetCurrentThread(), THREAD_PRIORITY_HIGHEST);
        INPUT.with(|i| {
            *i.borrow_mut() = Input::new(KEYS.into_iter().filter(|k| down(*k)).collect())
        });
        let module = GetModuleHandleW(None).ok().map(HINSTANCE::from);
        let mouse = SetWindowsHookExW(WH_MOUSE_LL, Some(mouse_hook), module, 0);
        let keys = SetWindowsHookExW(WH_KEYBOARD_LL, Some(key_hook), module, 0);
        let hooked = mouse.is_ok() && keys.is_ok();
        let _ = ready.send(hooked.then(|| GetCurrentThreadId()));
        while hooked && GetMessageW(&mut message, None, 0, 0).0 > 0 {}
        if let Ok(mouse) = mouse {
            let _ = UnhookWindowsHookEx(mouse);
        }
        if let Ok(keys) = keys {
            let _ = UnhookWindowsHookEx(keys);
        }
    }
}

impl Drop for Hooks {
    fn drop(&mut self) {
        // SAFETY: posts a quit message to our own thread.
        if unsafe { PostThreadMessageW(self.thread, WM_QUIT, WPARAM(0), LPARAM(0)) }.is_ok() {
            if let Some(join) = self.join.take() {
                let _ = join.join();
            }
        }
    }
}

// ---- The loop ------------------------------------------------------------

struct Timer(HANDLE);

impl Timer {
    fn new() -> Option<Self> {
        // SAFETY: closed in Drop.
        unsafe {
            CreateWaitableTimerExW(
                None,
                None,
                CREATE_WAITABLE_TIMER_HIGH_RESOLUTION,
                TIMER_ALL_ACCESS.0,
            )
        }
        .ok()
        .map(Self)
    }

    fn arm(&self, wait: Duration) {
        // Negative is relative, in 100ns units.
        let due = -((wait.as_nanos() / 100).max(1) as i64);
        unsafe {
            let _ = SetWaitableTimer(self.0, &due, 0, None, None, false);
        }
    }
}

impl Drop for Timer {
    fn drop(&mut self) {
        unsafe {
            let _ = CloseHandle(self.0);
        }
    }
}

fn pointer() -> POINT {
    let mut at = POINT::default();
    unsafe {
        let _ = GetCursorPos(&mut at);
    }
    at
}

/// Blocks until the user picks or cancels. Call from a background thread.
/// Returns None if cancelled or if a picker is already open. `format` is the
/// colour code shown in the pill.
pub fn pick(format: Format) -> Option<(Rgb, Choice)> {
    if OPEN.swap(true, Ordering::SeqCst) {
        return None;
    }
    // Closed again even if drawing panics.
    struct Close;
    impl Drop for Close {
        fn drop(&mut self) {
            OPEN.store(false, Ordering::SeqCst);
        }
    }
    let _close = Close;
    let result = run(format);
    // A swallowed click or a hooked shortcut gives Wisp no right to the
    // foreground; sending input of our own does.
    if matches!(result, Some((_, Choice::Open))) {
        crate::win::keyhook::tap_mask_key();
    }
    result
}

fn run(format: Format) -> Option<(Rgb, Choice)> {
    let mut message = MSG::default();
    // SAFETY: windows, timer and queue all belong to this thread.
    unsafe {
        SetThreadDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
        // The queue must exist before the hooks post to it.
        let _ = PeekMessageW(&mut message, None, 0, 0, PM_NOREMOVE);
        TARGET.store(GetCurrentThreadId(), Ordering::SeqCst);
    }
    let timer = Timer::new()?;
    let mut session = Session::new(format, Theme::current(), pointer())?;
    // Dropped in reverse: hooks first, then the cursor, then the windows.
    let _cursor = Crosshair::new();
    let _hooks = Hooks::start()?;
    // The first colour is read here so the pill appears with it.
    session.colour = session.colour_at(pointer());
    session.frame(pointer());
    let mut next = Instant::now() + session.monitor.frame;
    loop {
        timer.arm(next.saturating_duration_since(Instant::now()));
        // SAFETY: plain wait and message pump on this thread.
        unsafe {
            MsgWaitForMultipleObjectsEx(
                Some(&[timer.0]),
                INFINITE,
                QS_ALLINPUT,
                MWMO_INPUTAVAILABLE,
            );
            while PeekMessageW(&mut message, None, 0, 0, PM_REMOVE).as_bool() {
                match message.message {
                    WM_COMMAND_FINISH => {
                        let choice = match message.wParam.0 {
                            c if c == Choice::Open as usize => Choice::Open,
                            c if c == Choice::Copy as usize => Choice::Copy,
                            _ => return None,
                        };
                        // Keys carry no position: use the pointer's.
                        let at = match unpair(message.lParam) {
                            POINT { x: 0, y: 0 } => pointer(),
                            at => at,
                        };
                        return session.colour_at(at).map(|rgb| (rgb, choice));
                    }
                    WM_COMMAND_ZOOM => {
                        session.zoom(message.wParam.0 as isize as i32, unpair(message.lParam));
                    }
                    WM_COMMAND_NUDGE => {
                        let by = unpair(message.lParam);
                        let at = pointer();
                        let _ = SetCursorPos(at.x + by.x, at.y + by.y);
                    }
                    _ => {
                        let _ = TranslateMessage(&message);
                        DispatchMessageW(&message);
                    }
                }
            }
        }
        let now = Instant::now();
        if now >= next {
            session.frame(pointer());
            // Keeps the cadence; skips frames rather than piling them up.
            next = (next + session.monitor.frame).max(now + session.monitor.frame / 2);
        }
    }
}

// ---- Toast ---------------------------------------------------------------

/// A small capsule: the colour and a message.
fn compose_toast(message: &str, colour: Rgb, theme: Theme, scale: f32) -> Option<Surface> {
    let font_px = px(13.0, scale);
    let width = px(34.0, scale) + text_width(message, font_px) + px(14.0, scale);
    let mut surface = Surface::new(width, px(32.0, scale))?;
    let (width, height) = (surface.width, surface.height);
    let side = px(16.0, scale);
    {
        let mut canvas = surface.canvas();
        canvas.round_rect(
            Rect {
                x: 0,
                y: 0,
                w: width,
                h: height,
            },
            height as f32 / 2.0,
            (theme.solid, 1.0),
            Some((STROKE.0, STROKE.1, scale)),
        );
        canvas.round_rect(
            Rect {
                x: px(10.0, scale),
                y: (height - side) / 2,
                w: side,
                h: side,
            },
            side as f32 / 2.0,
            (colour, 1.0),
            None,
        );
    }
    draw_text(&mut surface, message, px(34.0, scale), font_px, theme.text);
    Some(surface)
}

/// Shows a small capsule by the cursor for a moment. Blocks until it closes;
/// it never takes focus or clicks. Call from a background thread.
pub fn toast(message: &str, colour: Rgb) {
    // SAFETY: every handle is created, used and destroyed on this thread.
    unsafe {
        SetThreadDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
        let cursor = pointer();
        let monitor = Monitor::at(cursor);
        let Some(surface) = compose_toast(message, colour, Theme::current(), monitor.scale) else {
            return;
        };
        let size = (surface.width, surface.height);
        let (x, y) = place_pill((cursor.x, cursor.y), size, monitor.bounds, monitor.scale);
        let Ok(window) = CreateWindowExW(
            WS_EX_LAYERED | WS_EX_TRANSPARENT | WS_EX_TOPMOST | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE,
            w!("STATIC"),
            w!("Wisp toast"),
            WS_POPUP,
            x,
            y,
            size.0,
            size.1,
            None,
            None,
            None,
            None,
        ) else {
            return;
        };
        if layered(window, &surface, POINT { x, y }) {
            // Keeps it out of the next pick.
            let _ = SetWindowDisplayAffinity(window, WDA_EXCLUDEFROMCAPTURE);
            let _ = ShowWindow(window, SW_SHOWNOACTIVATE);
            let timer = SetTimer(Some(window), 1, 1400, None);
            let mut m = MSG::default();
            while timer != 0 && GetMessageW(&mut m, None, 0, 0).as_bool() {
                if m.message == WM_TIMER && m.hwnd == window {
                    break;
                }
                DispatchMessageW(&m);
            }
        }
        let _ = DestroyWindow(window);
    }
}

#[cfg(test)]
mod tests;
