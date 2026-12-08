//! The screen colour picker: a native overlay across every monitor with a
//! magnifier loupe. The screen is captured once when picking starts (so the
//! overlay never samples itself) and lives only in memory until it closes.
//!
//! Click, Enter or Space picks; arrows nudge one pixel (Shift: ten); the wheel
//! zooms; Esc or right-click cancels.

use crate::color::Rgb;

/// Source pixels across the loupe, most zoomed in first.
const ZOOMS: [i32; 5] = [7, 11, 15, 21, 31];
const DEFAULT_ZOOM: usize = 1;

// The overlay is drawn natively, so these mirror the dark values in
// src/styles/tokens.css (--kit-bg-card-solid, --kit-fg, --kit-fg-muted).
const CARD: Rgb = Rgb {
    r: 36,
    g: 36,
    b: 40,
};
const FG: Rgb = Rgb {
    r: 245,
    g: 245,
    b: 247,
};
const MUTED: Rgb = Rgb {
    r: 164,
    g: 164,
    b: 172,
};

/// A top-down BGRA image (the layout of a 32-bit DIB).
pub struct Image<'a> {
    pub pixels: &'a [u8],
    pub width: i32,
    pub height: i32,
}

impl Image<'_> {
    pub fn get(&self, x: i32, y: i32) -> Option<Rgb> {
        if x < 0 || y < 0 || x >= self.width || y >= self.height {
            return None;
        }
        let i = (y as usize * self.width as usize + x as usize) * 4;
        let p = self.pixels.get(i..i + 3)?;
        Some(Rgb::new(p[2], p[1], p[0]))
    }
}

/// Sizes of the loupe panel at one DPI and zoom.
#[derive(Clone, Copy)]
pub struct Layout {
    scale: f32,
    /// Source pixels across (odd, so one is the centre).
    across: i32,
    /// Screen pixels per source pixel.
    cell: i32,
    pad: i32,
    pub width: i32,
    pub height: i32,
}

impl Layout {
    pub fn new(scale: f32, zoom: usize) -> Self {
        let across = ZOOMS[zoom.min(ZOOMS.len() - 1)];
        let cell = ((176.0 * scale / across as f32).round() as i32).max(2);
        let pad = (6.0 * scale).round() as i32;
        let lens = across * cell;
        let gap = (8.0 * scale) as i32;
        let label = (48.0 * scale) as i32;
        Self {
            scale,
            across,
            cell,
            pad,
            width: lens + 2 * pad,
            height: lens + gap + label + 2 * pad,
        }
    }

    fn lens(&self) -> i32 {
        self.across * self.cell
    }

    fn label_top(&self) -> i32 {
        self.pad + self.lens() + (8.0 * self.scale) as i32
    }

    fn label_height(&self) -> i32 {
        (48.0 * self.scale) as i32
    }
}

/// Distance from `(x, y)` to the edge of a rounded rectangle (negative inside).
fn rounded_sdf(x: f32, y: f32, rect: [f32; 4], radius: f32) -> f32 {
    let [left, top, w, h] = rect;
    let qx = (x - left - w / 2.0).abs() - (w / 2.0 - radius);
    let qy = (y - top - h / 2.0).abs() - (h / 2.0 - radius);
    qx.max(0.0).hypot(qy.max(0.0)) + qx.max(qy).min(0.0) - radius
}

fn blend(under: &mut [u8], over: Rgb, alpha: f32) {
    let alpha = alpha.clamp(0.0, 1.0);
    for (channel, top) in under.iter_mut().zip([over.b, over.g, over.r]) {
        *channel = (*channel as f32 + (top as f32 - *channel as f32) * alpha).round() as u8;
    }
}

/// Draws the loupe for the cursor at `(cx, cy)` into `panel` (BGRA,
/// `layout.width` × `layout.height`), whose top-left sits at `origin` on the
/// image. Text is added separately.
pub fn compose(screen: &Image, cx: i32, cy: i32, origin: (i32, i32), l: Layout, panel: &mut [u8]) {
    let s = l.scale;
    let lens = l.lens() as f32;
    let radius = lens / 2.0;
    let centre = l.pad as f32 + radius;
    let label = [
        l.pad as f32,
        l.label_top() as f32,
        lens,
        l.label_height() as f32,
    ];
    let swatch = [
        label[0] + 8.0 * s,
        label[1] + 8.0 * s,
        label[3] - 16.0 * s,
        label[3] - 16.0 * s,
    ];
    let picked = screen.get(cx, cy).unwrap_or(CARD);
    let half = l.across / 2;
    let white = Rgb::new(255, 255, 255);
    let black = Rgb::new(0, 0, 0);

    for y in 0..l.height {
        for x in 0..l.width {
            let i = (y * l.width + x) as usize * 4;
            let out = &mut panel[i..i + 4];
            let under = screen.get(origin.0 + x, origin.1 + y).unwrap_or(black);
            out.copy_from_slice(&[under.b, under.g, under.r, 255]);
            let (fx, fy) = (x as f32 + 0.5, y as f32 + 0.5);

            // The round lens: magnified pixels, grid, centre cell and rim.
            let d = (fx - centre).hypot(fy - centre) - radius;
            // Soft shadow so the lens reads on any background.
            if d > 0.0 && d < l.pad as f32 {
                blend(out, black, 0.35 * (1.0 - d / l.pad as f32));
            }
            if d < 0.5 {
                let (lx, ly) = (x - l.pad, y - l.pad);
                let (col, row) = (lx.div_euclid(l.cell), ly.div_euclid(l.cell));
                let mut colour = screen.get(cx + col - half, cy + row - half).unwrap_or(CARD);
                let (mx, my) = (lx.rem_euclid(l.cell), ly.rem_euclid(l.cell));
                if l.cell >= 5 && (mx == 0 || my == 0) {
                    let mut px = [colour.b, colour.g, colour.r];
                    blend(&mut px, black, 0.22);
                    colour = Rgb::new(px[2], px[1], px[0]);
                }
                // Distance, in screen px, outside the centre cell.
                let start = (half * l.cell) as f32;
                let end = start + l.cell as f32;
                let (px, py) = (lx as f32 + 0.5, ly as f32 + 0.5);
                let ring = (start - px).max(px - end).max((start - py).max(py - end));
                let line = (1.5 * s).max(1.0);
                if ring >= 0.0 && ring < line {
                    colour = white;
                } else if ring >= line && ring < 2.0 * line {
                    colour = black;
                }
                // Glass rim, brighter towards the top left.
                let coverage = 0.5 - d;
                blend(out, colour, coverage);
                if d > -2.5 * s {
                    let light = ((centre - fx) + (centre - fy)) / (2.0 * radius);
                    blend(out, white, (0.45 + 0.45 * light) * coverage);
                }
            }

            // The label card with its swatch.
            let d = rounded_sdf(fx, fy, label, 14.0 * s);
            if d > 0.0 && d < l.pad as f32 {
                blend(out, black, 0.3 * (1.0 - d / l.pad as f32));
            }
            if d < 0.5 {
                blend(out, CARD, 0.5 - d);
                if d > -1.0 {
                    blend(out, white, 0.18 * (0.5 - d));
                }
                let d = rounded_sdf(fx, fy, swatch, 8.0 * s);
                if d < 0.5 {
                    blend(out, picked, 0.5 - d);
                    if d > -1.0 {
                        blend(out, white, 0.25 * (0.5 - d));
                    }
                }
            }
        }
    }
}

#[cfg(windows)]
pub use overlay::pick;

#[cfg(not(windows))]
pub fn pick() -> Option<Rgb> {
    None
}

#[cfg(windows)]
mod overlay {
    use super::*;
    use std::cell::RefCell;
    use std::sync::atomic::{AtomicBool, Ordering};
    use windows::core::{w, PCWSTR};
    use windows::Win32::Foundation::{HINSTANCE, HWND, LPARAM, LRESULT, POINT, RECT, WPARAM};
    use windows::Win32::Graphics::Dwm::DwmFlush;
    use windows::Win32::Graphics::Gdi::*;
    use windows::Win32::System::LibraryLoader::GetModuleHandleW;
    use windows::Win32::UI::HiDpi::{
        GetDpiForMonitor, SetThreadDpiAwarenessContext, DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2,
        MDT_EFFECTIVE_DPI,
    };
    use windows::Win32::UI::Input::KeyboardAndMouse::{
        GetKeyState, SetFocus, VK_DOWN, VK_ESCAPE, VK_LEFT, VK_RETURN, VK_RIGHT, VK_SHIFT,
        VK_SPACE, VK_UP,
    };
    use windows::Win32::UI::WindowsAndMessaging::*;

    static OPEN: AtomicBool = AtomicBool::new(false);
    const CLASS: PCWSTR = w!("KitColorPicker");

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
        unsafe fn new(width: i32, height: i32) -> Option<Self> {
            let info = BITMAPINFO {
                bmiHeader: BITMAPINFOHEADER {
                    biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32,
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

        fn pixels(&mut self) -> &mut [u8] {
            let len = self.width as usize * self.height as usize * 4;
            // SAFETY: the DIB section is exactly this long and lives with self.
            unsafe { std::slice::from_raw_parts_mut(self.bits, len) }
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

    struct State {
        shot: Surface,
        panel: Option<Surface>,
        /// Virtual screen origin: client (0,0) of the overlay.
        left: i32,
        top: i32,
        /// Cursor, in client coordinates.
        cursor: POINT,
        zoom: usize,
        /// Where the loupe was last placed.
        placed: RECT,
        wheel: i32,
        result: Option<Rgb>,
        done: bool,
    }

    thread_local! {
        static STATE: RefCell<Option<State>> = const { RefCell::new(None) };
    }

    /// Runs `f` on the state, unless a message arrived while it was in use.
    fn with<T>(f: impl FnOnce(&mut State) -> T) -> Option<T> {
        STATE.with(|s| s.try_borrow_mut().ok()?.as_mut().map(f))
    }

    /// Blocks until the user picks or cancels. Call from a background thread.
    /// Returns None if cancelled or if a picker is already open.
    pub fn pick() -> Option<Rgb> {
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
        // SAFETY: every handle is created, used and destroyed on this thread.
        unsafe {
            SetThreadDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
            // Let a just-hidden launcher leave the screen before capturing.
            for _ in 0..2 {
                let _ = DwmFlush();
            }
            std::thread::sleep(std::time::Duration::from_millis(60));
            let (left, top) = (
                GetSystemMetrics(SM_XVIRTUALSCREEN),
                GetSystemMetrics(SM_YVIRTUALSCREEN),
            );
            let shot = capture(left, top)?;
            run(shot, left, top)
        }
    }

    unsafe fn capture(left: i32, top: i32) -> Option<Surface> {
        let width = GetSystemMetrics(SM_CXVIRTUALSCREEN);
        let height = GetSystemMetrics(SM_CYVIRTUALSCREEN);
        let shot = Surface::new(width, height)?;
        let screen = GetDC(None);
        let copied = BitBlt(
            shot.dc,
            0,
            0,
            width,
            height,
            Some(screen),
            left,
            top,
            SRCCOPY | CAPTUREBLT,
        );
        ReleaseDC(None, screen);
        let _ = GdiFlush();
        copied.map_err(|e| log::warn!("screen capture: {e}")).ok()?;
        Some(shot)
    }

    unsafe fn run(shot: Surface, left: i32, top: i32) -> Option<Rgb> {
        let instance: HINSTANCE = GetModuleHandleW(None).ok()?.into();
        let class = WNDCLASSW {
            lpfnWndProc: Some(wndproc),
            hInstance: instance,
            lpszClassName: CLASS,
            hCursor: LoadCursorW(None, IDC_CROSS).unwrap_or_default(),
            ..Default::default()
        };
        // Fails harmlessly when already registered.
        RegisterClassW(&class);

        let (width, height) = (shot.width, shot.height);
        let previous = GetForegroundWindow();
        let mut cursor = POINT::default();
        let _ = GetCursorPos(&mut cursor);
        STATE.with(|s| {
            *s.borrow_mut() = Some(State {
                shot,
                panel: None,
                left,
                top,
                cursor: POINT {
                    x: cursor.x - left,
                    y: cursor.y - top,
                },
                zoom: DEFAULT_ZOOM,
                placed: RECT::default(),
                wheel: 0,
                result: None,
                done: false,
            })
        });
        let window = CreateWindowExW(
            WS_EX_TOPMOST | WS_EX_TOOLWINDOW,
            CLASS,
            w!("Kit colour picker"),
            WS_POPUP,
            left,
            top,
            width,
            height,
            None,
            None,
            Some(instance),
            None,
        );
        let Ok(window) = window else {
            STATE.with(|s| s.borrow_mut().take());
            return None;
        };
        with(update);
        let _ = ShowWindow(window, SW_SHOW);
        let _ = SetForegroundWindow(window);
        let _ = SetFocus(Some(window));
        let _ = InvalidateRect(Some(window), None, false);

        let mut message = MSG::default();
        while GetMessageW(&mut message, None, 0, 0).as_bool() {
            let _ = TranslateMessage(&message);
            DispatchMessageW(&message);
            if with(|s| s.done).unwrap_or(true) {
                break;
            }
        }
        let had_focus = GetForegroundWindow() == window;
        let state = STATE.with(|s| s.borrow_mut().take());
        let _ = DestroyWindow(window);
        let result = state.and_then(|s| s.result);
        // Cancelled: give the keyboard back to where it was.
        if result.is_none() && had_focus {
            let _ = SetForegroundWindow(previous);
        }
        result
    }

    /// Moves the loupe next to the cursor and redraws its contents.
    fn update(s: &mut State) {
        let screen_point = POINT {
            x: s.cursor.x + s.left,
            y: s.cursor.y + s.top,
        };
        let mut info = MONITORINFO {
            cbSize: std::mem::size_of::<MONITORINFO>() as u32,
            ..Default::default()
        };
        let (mut dpi, mut dpi_y) = (96u32, 96u32);
        unsafe {
            let monitor = MonitorFromPoint(screen_point, MONITOR_DEFAULTTONEAREST);
            let _ = GetMonitorInfoW(monitor, &mut info);
            let _ = GetDpiForMonitor(monitor, MDT_EFFECTIVE_DPI, &mut dpi, &mut dpi_y);
        }
        let layout = Layout::new(dpi as f32 / 96.0, s.zoom);
        let bounds = info.rcMonitor;
        let offset = (22.0 * layout.scale) as i32;
        // Below and right of the cursor, flipped at the monitor's edges.
        let place = |at: i32, size: i32, edge: i32| {
            if at + offset + size <= edge {
                at + offset
            } else {
                at - offset - size
            }
        };
        let x = place(screen_point.x, layout.width, bounds.right) - s.left;
        let y = place(screen_point.y, layout.height, bounds.bottom) - s.top;

        let stale = s
            .panel
            .as_ref()
            .is_none_or(|p| p.width != layout.width || p.height != layout.height);
        if stale {
            s.panel = unsafe { Surface::new(layout.width, layout.height) };
        }
        let Some(panel) = s.panel.as_mut() else {
            return;
        };
        let (width, height) = (s.shot.width, s.shot.height);
        let screen = Image {
            pixels: s.shot.pixels(),
            width,
            height,
        };
        let picked = screen.get(s.cursor.x, s.cursor.y);
        compose(
            &screen,
            s.cursor.x,
            s.cursor.y,
            (x, y),
            layout,
            panel.pixels(),
        );
        if let Some(rgb) = picked {
            unsafe { label_text(panel.dc, layout, rgb) };
        }
        s.placed = RECT {
            left: x,
            top: y,
            right: x + layout.width,
            bottom: y + layout.height,
        };
    }

    unsafe fn label_text(dc: HDC, l: Layout, rgb: Rgb) {
        let left = l.pad + l.label_height() + (2.0 * l.scale) as i32;
        let right = l.pad + l.lens() - (4.0 * l.scale) as i32;
        let top = l.label_top();
        SetBkMode(dc, TRANSPARENT);
        let line = |text: String, size: f32, weight: u32, colour: Rgb, y: i32, h: i32| {
            let font = CreateFontW(
                -((size * l.scale).round() as i32),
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
                CLEARTYPE_QUALITY,
                0,
                w!("Cascadia Mono"),
            );
            let previous = SelectObject(dc, font.into());
            SetTextColor(
                dc,
                windows::Win32::Foundation::COLORREF(
                    colour.r as u32 | (colour.g as u32) << 8 | (colour.b as u32) << 16,
                ),
            );
            let mut wide: Vec<u16> = text.encode_utf16().collect();
            let mut rect = RECT {
                left,
                top: y,
                right,
                bottom: y + h,
            };
            DrawTextW(dc, &mut wide, &mut rect, DT_SINGLELINE | DT_VCENTER);
            SelectObject(dc, previous);
            let _ = DeleteObject(font.into());
        };
        let half = (20.0 * l.scale) as i32;
        let inset = (4.0 * l.scale) as i32;
        line(rgb.hex(), 16.0, FW_SEMIBOLD.0, FG, top + inset, half);
        line(
            format!("{} {} {}", rgb.r, rgb.g, rgb.b),
            11.0,
            FW_NORMAL.0,
            MUTED,
            top + inset + half,
            half,
        );
    }

    /// Redraws after the cursor or zoom changed.
    unsafe fn refresh(window: HWND, change: impl FnOnce(&mut State)) {
        let rects = with(|s| {
            let old = s.placed;
            change(s);
            update(s);
            (old, s.placed)
        });
        if let Some((old, new)) = rects {
            let _ = InvalidateRect(Some(window), Some(&old), false);
            let _ = InvalidateRect(Some(window), Some(&new), false);
        }
    }

    fn finish(pick: bool) {
        with(|s| {
            if pick {
                let (width, height) = (s.shot.width, s.shot.height);
                let (x, y) = (s.cursor.x, s.cursor.y);
                let screen = Image {
                    pixels: s.shot.pixels(),
                    width,
                    height,
                };
                s.result = screen.get(x, y);
            }
            s.done = true;
        });
        // Wake the loop if this came from a sent (not posted) message.
        unsafe {
            let _ = PostMessageW(None, WM_NULL, WPARAM(0), LPARAM(0));
        }
    }

    fn point(lparam: LPARAM) -> POINT {
        POINT {
            x: (lparam.0 & 0xFFFF) as i16 as i32,
            y: ((lparam.0 >> 16) & 0xFFFF) as i16 as i32,
        }
    }

    unsafe fn paint(window: HWND) {
        let mut ps = PAINTSTRUCT::default();
        let dc = BeginPaint(window, &mut ps);
        with(|s| {
            let dirty = ps.rcPaint;
            if let Some(panel) = &s.panel {
                let at = s.placed;
                let _ = BitBlt(
                    dc,
                    at.left,
                    at.top,
                    panel.width,
                    panel.height,
                    Some(panel.dc),
                    0,
                    0,
                    SRCCOPY,
                );
                // Everything else without flicker under the loupe.
                ExcludeClipRect(dc, at.left, at.top, at.right, at.bottom);
            }
            let _ = BitBlt(
                dc,
                dirty.left,
                dirty.top,
                dirty.right - dirty.left,
                dirty.bottom - dirty.top,
                Some(s.shot.dc),
                dirty.left,
                dirty.top,
                SRCCOPY,
            );
        });
        // BeginPaint's clip covers only the invalid rects, so the full-bounds
        // blit above cannot overdraw valid pixels.
        let _ = EndPaint(window, &ps);
    }

    unsafe extern "system" fn wndproc(
        window: HWND,
        message: u32,
        wparam: WPARAM,
        lparam: LPARAM,
    ) -> LRESULT {
        match message {
            WM_PAINT => paint(window),
            WM_ERASEBKGND => return LRESULT(1),
            WM_MOUSEMOVE => refresh(window, |s| s.cursor = point(lparam)),
            WM_LBUTTONUP => {
                with(|s| s.cursor = point(lparam));
                finish(true);
            }
            WM_RBUTTONUP | WM_CLOSE => finish(false),
            // Alt+Tab or another window taking over cancels.
            WM_ACTIVATE if wparam.0 & 0xFFFF == WA_INACTIVE as usize => finish(false),
            WM_MOUSEWHEEL => {
                let delta = (wparam.0 >> 16) as i16 as i32;
                refresh(window, |s| {
                    // Touchpads send many small deltas.
                    s.wheel += delta;
                    while s.wheel >= 120 {
                        s.wheel -= 120;
                        s.zoom = s.zoom.saturating_sub(1);
                    }
                    while s.wheel <= -120 {
                        s.wheel += 120;
                        s.zoom = (s.zoom + 1).min(ZOOMS.len() - 1);
                    }
                });
            }
            WM_KEYDOWN => {
                let key = wparam.0 as u16;
                let step = if GetKeyState(VK_SHIFT.0 as i32) < 0 {
                    10
                } else {
                    1
                };
                let nudge = match key {
                    k if k == VK_LEFT.0 => Some((-step, 0)),
                    k if k == VK_RIGHT.0 => Some((step, 0)),
                    k if k == VK_UP.0 => Some((0, -step)),
                    k if k == VK_DOWN.0 => Some((0, step)),
                    k if k == VK_ESCAPE.0 => {
                        finish(false);
                        None
                    }
                    k if k == VK_RETURN.0 || k == VK_SPACE.0 => {
                        finish(true);
                        None
                    }
                    _ => None,
                };
                if let Some((dx, dy)) = nudge {
                    let mut at = POINT::default();
                    if GetCursorPos(&mut at).is_ok() {
                        // Raises WM_MOUSEMOVE, which redraws.
                        let _ = SetCursorPos(at.x + dx, at.y + dy);
                    }
                }
            }
            _ => return DefWindowProcW(window, message, wparam, lparam),
        }
        LRESULT(0)
    }

    #[cfg(test)]
    mod tests {
        use super::*;

        /// Renders the loupe over a synthetic test pattern (never the real
        /// screen). `KIT_DEV_LOUPE_PNG=<file>` also writes it out to look at.
        #[test]
        fn loupe_shows_the_pixel_under_the_cursor() {
            let (w, h) = (420i32, 420i32);
            let mut pixels = vec![0u8; (w * h * 4) as usize];
            for y in 0..h {
                for x in 0..w {
                    let i = ((y * w + x) * 4) as usize;
                    let c = if x == 40 && y == 40 {
                        [154, 214, 111]
                    } else {
                        [
                            (x / 6 % 2 * 200) as u8,
                            (y * 255 / h) as u8,
                            (x * 255 / w) as u8,
                        ]
                    };
                    pixels[i..i + 4].copy_from_slice(&[c[0], c[1], c[2], 255]);
                }
            }
            let screen = Image {
                pixels: &pixels,
                width: w,
                height: h,
            };
            assert_eq!(screen.get(40, 40), Some(Rgb::new(111, 214, 154)));
            assert_eq!(screen.get(-1, 0), None);
            let layout = Layout::new(1.5, DEFAULT_ZOOM);
            let mut panel = unsafe { Surface::new(layout.width, layout.height) }.unwrap();
            compose(&screen, 40, 40, (70, 20), layout, panel.pixels());
            unsafe { label_text(panel.dc, layout, Rgb::new(111, 214, 154)) };
            // Inside the centre cell, which is outlined, not covered.
            let mid = layout.pad + layout.lens() / 2;
            let view = Image {
                pixels: panel.pixels(),
                width: layout.width,
                height: layout.height,
            };
            assert_eq!(view.get(mid, mid), Some(Rgb::new(111, 214, 154)));

            if let Some(path) = std::env::var_os("KIT_DEV_LOUPE_PNG") {
                let _ = unsafe { GdiFlush() };
                let mut rgba = panel.pixels().to_vec();
                for p in rgba.chunks_exact_mut(4) {
                    p.swap(0, 2);
                    p[3] = 255;
                }
                let file = std::fs::File::create(path).unwrap();
                let mut enc = png::Encoder::new(file, layout.width as u32, layout.height as u32);
                enc.set_color(png::ColorType::Rgba);
                enc.write_header().unwrap().write_image_data(&rgba).unwrap();
            }
        }

        /// Opens the real overlay window over a test pattern and sends it a
        /// click and an Esc. Ignored: it covers the screen for a moment.
        #[test]
        #[ignore]
        fn overlay_picks_and_cancels() {
            let run_with = |message: u32, wparam: usize, lparam: isize| unsafe {
                SetThreadDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
                let mut shot = Surface::new(300, 200).unwrap();
                for p in shot.pixels().chunks_exact_mut(4) {
                    p.copy_from_slice(&[154, 214, 111, 255]);
                }
                let sender = std::thread::spawn(move || {
                    std::thread::sleep(std::time::Duration::from_millis(400));
                    let window = FindWindowW(CLASS, None).expect("overlay window");
                    PostMessageW(Some(window), message, WPARAM(wparam), LPARAM(lparam)).unwrap();
                });
                let picked = run(shot, 100, 100);
                sender.join().unwrap();
                picked
            };
            let click = run_with(WM_LBUTTONUP, 0, (20 << 16) | 20);
            assert_eq!(click, Some(Rgb::new(111, 214, 154)));
            assert_eq!(run_with(WM_KEYDOWN, VK_ESCAPE.0 as usize, 0), None);
        }

        /// The real screen can be captured. Only the size is looked at.
        #[test]
        #[ignore]
        fn captures_the_virtual_screen() {
            unsafe {
                SetThreadDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
                let start = std::time::Instant::now();
                let shot = capture(
                    GetSystemMetrics(SM_XVIRTUALSCREEN),
                    GetSystemMetrics(SM_YVIRTUALSCREEN),
                )
                .unwrap();
                println!("{}x{} in {:?}", shot.width, shot.height, start.elapsed());
            }
        }
    }
}
