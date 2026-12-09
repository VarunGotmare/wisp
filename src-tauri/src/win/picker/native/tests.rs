//! The ignored tests put windows on screen for a few seconds. They only ever
//! read pixels of their own test pattern window, never other apps'.
//!
//! `cargo test --release picker -- --ignored --nocapture --test-threads=1`

use super::*;
use std::sync::atomic::AtomicUsize;
use windows::Win32::Foundation::FILETIME;
use windows::Win32::System::Threading::{GetCurrentProcess, GetProcessTimes};
use windows::Win32::UI::Input::KeyboardAndMouse::{
    SendInput, INPUT, INPUT_0, INPUT_KEYBOARD, INPUT_MOUSE, KEYBDINPUT, KEYBD_EVENT_FLAGS,
    KEYEVENTF_KEYUP, MOUSEEVENTF_LEFTDOWN, MOUSEEVENTF_LEFTUP, MOUSEEVENTF_MIDDLEDOWN,
    MOUSEEVENTF_MIDDLEUP, MOUSEEVENTF_RIGHTDOWN, MOUSEEVENTF_RIGHTUP, MOUSEEVENTF_WHEEL,
    MOUSEINPUT, MOUSE_EVENT_FLAGS, VIRTUAL_KEY,
};

const GREEN: Rgb = Rgb {
    r: 111,
    g: 214,
    b: 154,
};

#[test]
fn toast_has_clear_corners_and_a_solid_body() {
    let mut toast = compose_toast("Copied #6FD69A", GREEN, Theme::new(true), 1.5).unwrap();
    let (width, height) = (toast.width as usize, toast.height as usize);
    assert_eq!(toast.pixels()[3], 0);
    assert_eq!(
        toast.pixels()[(height / 2 * width + width / 2) * 4 + 3],
        255
    );
}

#[test]
fn text_is_drawn_with_alpha() {
    let mut surface = Surface::new(120, 40).unwrap();
    draw_text(
        &mut surface,
        "#6FD69A",
        2,
        18,
        (Rgb::new(255, 255, 255), 1.0),
    );
    let solid = surface.pixels().chunks_exact(4).filter(|p| p[3] > 200);
    assert!(solid.count() > 40);
    assert_eq!(surface.pixels()[3], 0);
}

// ---- A test pattern window ------------------------------------------------

const WIDTH: i32 = 960;
const HEIGHT: i32 = 640;
/// Button messages that reached the pattern window.
static CLICKS: AtomicUsize = AtomicUsize::new(0);

/// Colour blocks above, gradients below.
fn pattern(x: i32, y: i32) -> Rgb {
    let blocks = [
        GREEN,
        Rgb::new(232, 93, 74),
        Rgb::new(66, 110, 232),
        Rgb::new(244, 200, 77),
        Rgb::new(245, 245, 245),
        Rgb::new(28, 28, 32),
    ];
    if y < HEIGHT * 2 / 3 {
        let i = x / 40 + y / 40;
        // Larger flat areas with a fine checker, so zooming shows pixels.
        if (x / 160 + y / 160) % 2 == 0 {
            blocks[(x / 160 + 3 * (y / 160)) as usize % blocks.len()]
        } else if (x / 3 + y / 3) % 2 == 0 {
            blocks[i as usize % blocks.len()]
        } else {
            blocks[(i + 2) as usize % blocks.len()]
        }
    } else {
        Rgb::new(
            (x * 255 / WIDTH) as u8,
            (y * 255 / HEIGHT) as u8,
            (255 - x * 255 / WIDTH) as u8,
        )
    }
}

unsafe extern "system" fn pattern_proc(
    window: HWND,
    message: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    if [WM_LBUTTONDOWN, WM_LBUTTONUP, WM_MBUTTONDOWN, WM_RBUTTONDOWN].contains(&message) {
        CLICKS.fetch_add(1, Ordering::SeqCst);
    }
    DefWindowProcW(window, message, wparam, lparam)
}

struct Pattern {
    window: HWND,
    /// Screen position of its top-left pixel.
    origin: POINT,
}

impl Pattern {
    fn new() -> Self {
        unsafe {
            SetThreadDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
            let monitor = Monitor::at(POINT::default());
            let origin = POINT {
                x: monitor.bounds.x + (monitor.bounds.w - WIDTH) / 2,
                y: monitor.bounds.y + (monitor.bounds.h - HEIGHT) / 2,
            };
            let instance = register(w!("WispTestPattern"), Some(pattern_proc)).unwrap();
            let window = CreateWindowExW(
                WS_EX_LAYERED | WS_EX_TOPMOST | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE,
                w!("WispTestPattern"),
                w!("Wisp test pattern"),
                WS_POPUP,
                origin.x,
                origin.y,
                WIDTH,
                HEIGHT,
                None,
                None,
                Some(instance),
                None,
            )
            .unwrap();
            let mut surface = Surface::new(WIDTH, HEIGHT).unwrap();
            for (i, p) in surface.pixels().chunks_exact_mut(4).enumerate() {
                let c = pattern(i as i32 % WIDTH, i as i32 / WIDTH);
                p.copy_from_slice(&[c.b, c.g, c.r, 255]);
            }
            assert!(layered(window, &surface, origin));
            let _ = ShowWindow(window, SW_SHOWNOACTIVATE);
            pump(Duration::from_millis(300));
            Self { window, origin }
        }
    }

    fn point(&self, x: i32, y: i32) -> POINT {
        POINT {
            x: self.origin.x + x,
            y: self.origin.y + y,
        }
    }
}

impl Drop for Pattern {
    fn drop(&mut self) {
        unsafe {
            let _ = DestroyWindow(self.window);
        }
    }
}

fn pump(time: Duration) {
    let until = Instant::now() + time;
    let mut m = MSG::default();
    loop {
        unsafe {
            while PeekMessageW(&mut m, None, 0, 0, PM_REMOVE).as_bool() {
                DispatchMessageW(&m);
            }
        }
        if Instant::now() >= until {
            return;
        }
        std::thread::sleep(Duration::from_millis(2));
    }
}

/// CPU used by the whole process: drawing and sampling threads together.
fn cpu_time() -> Duration {
    let mut times = [FILETIME::default(); 4];
    let [created, exited, kernel, user] = &mut times;
    unsafe {
        GetProcessTimes(GetCurrentProcess(), created, exited, kernel, user).unwrap();
    }
    let ticks = |t: &FILETIME| (t.dwHighDateTime as u64) << 32 | t.dwLowDateTime as u64;
    Duration::from_nanos((ticks(kernel) + ticks(user)) * 100)
}

/// Runs frames at the display's rate along `path` and prints what they cost.
fn measure(name: &str, session: &mut Session, time: Duration, path: impl Fn(u32) -> POINT) {
    let timer = Timer::new().unwrap();
    let step = session.monitor.frame;
    let (start, cpu) = (Instant::now(), cpu_time());
    let mut next = start;
    let mut costs = Vec::new();
    while start.elapsed() < time {
        let began = Instant::now();
        session.frame(path(costs.len() as u32));
        costs.push(began.elapsed().as_secs_f64() * 1000.0);
        let mut m = MSG::default();
        unsafe {
            while PeekMessageW(&mut m, None, 0, 0, PM_REMOVE).as_bool() {
                DispatchMessageW(&m);
            }
        }
        next = (next + step).max(Instant::now());
        timer.arm(next.saturating_duration_since(Instant::now()));
        unsafe {
            MsgWaitForMultipleObjectsEx(Some(&[timer.0]), INFINITE, QS_ALLEVENTS, MWMO_NONE);
        }
    }
    let (wall, cpu) = (start.elapsed(), cpu_time() - cpu);
    costs.sort_by(f64::total_cmp);
    let n = costs.len();
    let cores = std::thread::available_parallelism().map_or(1, |c| c.get());
    let one_core = 100.0 * cpu.as_secs_f64() / wall.as_secs_f64();
    println!(
        "{name}: {n} frames, {:.0} fps (display {:.0} Hz); frame ms mean {:.2} p50 {:.2} \
         p99 {:.2} max {:.2}; CPU {one_core:.1}% of a core ({:.2}% of {cores})",
        n as f64 / wall.as_secs_f64(),
        1.0 / step.as_secs_f64(),
        costs.iter().sum::<f64>() / n as f64,
        costs[n / 2],
        costs[n * 99 / 100],
        costs[n - 1],
        one_core / cores as f64,
    );
}

/// Frames until the sampling thread has caught up with `at`.
fn settle(session: &mut Session, at: POINT) {
    for _ in 0..5 {
        session.frame(at);
        pump(Duration::from_millis(20));
    }
}

/// Frame time and CPU of the pill and zoom, and proof that neither shows up in
/// its own samples. No hooks, no cursor change, the pointer is not moved.
#[test]
#[ignore = "shows windows on screen for about 15 seconds"]
fn measures_the_pill_over_a_test_pattern() {
    let screen = Pattern::new();
    let start = screen.point(80, 80);
    let mut session = Session::new(Format::Hex, Theme::current(), start).unwrap();
    println!("scale {}", session.monitor.scale);

    session.frame(start);
    pump(Duration::from_millis(200));
    assert!(session.pill.backdrop, "no system backdrop");
    // Sampled right under where the pill was just drawn.
    let under_pill = POINT {
        x: session.pill.placed.x + 10,
        y: session.pill.placed.y + 10,
    };
    let mut dot = Surface::new(1, 1).unwrap();
    assert!(session.screen.copy(&dot, under_pill.x, under_pill.y));
    assert_eq!(
        dot.rgb(0, 0),
        pattern(
            under_pill.x - screen.origin.x,
            under_pill.y - screen.origin.y
        ),
        "the pill is in its own sample"
    );
    settle(&mut session, start);
    assert_eq!(session.colour, Some(pattern(80, 80)));

    let sweep = |i: u32| screen.point(80 + (i as i32 * 3) % 700, 60 + (i as i32) % 500);
    measure("moving", &mut session, Duration::from_secs(4), sweep);
    measure("still", &mut session, Duration::from_secs(3), |_| start);

    let middle = screen.point(480, 320);
    session.zoom(4, middle);
    pump(Duration::from_millis(100));
    session.frame(middle);
    assert_eq!(session.zoom.level, 4);
    assert_eq!(session.colour, Some(pattern(480, 320)), "zoom snapshot");
    // Moving over the zoomed image picks from the snapshot, 8x finer.
    session.frame(screen.point(480 + 8 * 5, 320));
    let finer = (4..=6).map(|dx| pattern(480 + dx, 320)).collect::<Vec<_>>();
    assert!(finer.contains(&session.colour.unwrap()));
    // The zoom window covers this pixel but is not in a screen sample.
    assert!(session.screen.copy(&dot, middle.x + 60, middle.y + 60));
    assert_eq!(dot.rgb(0, 0), pattern(540, 380), "the zoom is in samples");
    let circle = |i: u32| {
        let a = i as f32 / 40.0;
        screen.point(
            480 + (a.cos() * 150.0) as i32,
            320 + (a.sin() * 150.0) as i32,
        )
    };
    measure(
        "zoom 8x moving",
        &mut session,
        Duration::from_secs(4),
        circle,
    );

    for _ in 0..4 {
        session.zoom(-1, middle);
    }
    assert_eq!(session.zoom.level, 0);
    assert!(unsafe { !IsWindowVisible(session.zoom.window).as_bool() });
}

/// Writes `picker-*.png` of the test pattern, with the pill and zoom over it,
/// into `WISP_DEV_SHOT_DIR`.
#[test]
#[ignore = "shows windows on screen"]
fn screenshots() {
    let Some(dir) = crate::env::var_os("WISP_DEV_SHOT_DIR").map(std::path::PathBuf::from) else {
        return;
    };
    let screen = Pattern::new();
    for (name, dark) in [("dark", true), ("light", false)] {
        let at = screen.point(250, 190);
        let mut session = Session::new(Format::Hex, Theme::new(dark), at).unwrap();
        // So that this capture, of our own windows, includes them.
        for window in [session.pill.window, session.zoom.window] {
            unsafe { SetWindowDisplayAffinity(window, WDA_NONE).unwrap() };
        }
        // The pill samples before it is over that spot, so no self-capture.
        session.frame(at);
        pump(Duration::from_millis(600));
        save(&screen, &dir.join(format!("picker-pill-{name}.png")));

        let middle = screen.point(400, 320);
        // The snapshot must not contain the pill from the last frame.
        session.frame(screen.point(40, 40));
        pump(Duration::from_millis(100));
        // 4x: the whole card fits on the pattern.
        session.zoom(3, middle);
        let over = screen.point(400 + 36, 320 + 20);
        for _ in 0..20 {
            session.frame(over);
            pump(Duration::from_millis(20));
        }
        pump(Duration::from_millis(400));
        save(&screen, &dir.join(format!("picker-zoom-{name}.png")));
    }
}

/// Only the pattern window's own rectangle is read.
fn save(screen: &Pattern, path: &std::path::Path) {
    let mut shot = Surface::new(WIDTH, HEIGHT).unwrap();
    assert!(Screen::new().copy(&shot, screen.origin.x, screen.origin.y));
    let mut rgba = shot.pixels().to_vec();
    for p in rgba.chunks_exact_mut(4) {
        p.swap(0, 2);
        p[3] = 255;
    }
    let file = std::fs::File::create(path).unwrap();
    let mut enc = png::Encoder::new(file, WIDTH as u32, HEIGHT as u32);
    enc.set_color(png::ColorType::Rgba);
    enc.write_header().unwrap().write_image_data(&rgba).unwrap();
}

// ---- The real thing, driven by synthetic input ---------------------------

fn send(input: INPUT) {
    unsafe { SendInput(&[input], size_of::<INPUT>() as i32) };
    pump(Duration::from_millis(30));
}

fn mouse(flags: MOUSE_EVENT_FLAGS, data: i32) {
    send(INPUT {
        r#type: INPUT_MOUSE,
        Anonymous: INPUT_0 {
            mi: MOUSEINPUT {
                dwFlags: flags,
                mouseData: data as u32,
                ..Default::default()
            },
        },
    });
}

fn key(vk: u16, up: bool) {
    send(INPUT {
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
    });
}

/// Where the arrow pointer's hot spot is: (0, 0) normally, central while the
/// crosshair has replaced it.
fn arrow_hot_spot() -> u32 {
    unsafe {
        let arrow = LoadCursorW(None, IDC_ARROW).unwrap();
        let mut info = ICONINFO::default();
        GetIconInfo(HICON(arrow.0), &mut info).unwrap();
        let _ = DeleteObject(info.hbmMask.into());
        let _ = DeleteObject(info.hbmColor.into());
        info.xHotspot
    }
}

fn visible(class: PCWSTR) -> bool {
    unsafe { FindWindowW(class, None).is_ok_and(|w| IsWindowVisible(w).as_bool()) }
}

#[test]
#[ignore = "moves the pointer and sends clicks and keys: hands off the mouse"]
fn live_picker_takes_clicks_and_keys_and_restores_the_cursor() {
    // A failed assertion ends the process with the picker still up, and the
    // crosshair would outlive it.
    struct Restore;
    impl Drop for Restore {
        fn drop(&mut self) {
            restore_cursor();
        }
    }
    let _restore = Restore;
    let screen = Pattern::new();
    let before = pointer();
    let normal = arrow_hot_spot();
    let foreground = unsafe { GetForegroundWindow() };
    // Over flat green.
    let at = screen.point(80, 80);
    assert_eq!(pattern(80, 80), GREEN);

    let run_with = |act: &dyn Fn()| {
        unsafe { SetCursorPos(at.x, at.y).unwrap() };
        pump(Duration::from_millis(50));
        let picker = std::thread::spawn(|| pick(Format::Hex));
        let ready = (0..200).any(|_| {
            pump(Duration::from_millis(10));
            visible(PILL_CLASS)
        });
        assert!(ready, "no pill");
        pump(Duration::from_millis(150));
        assert_ne!(arrow_hot_spot(), normal, "no crosshair");
        assert_eq!(unsafe { GetForegroundWindow() }, foreground, "took focus");
        unsafe { SetCursorPos(at.x, at.y).unwrap() };
        act();
        let done = (0..200).any(|_| {
            pump(Duration::from_millis(10));
            picker.is_finished()
        });
        if !done {
            // Never leave the hooks in place.
            key(0x1B, false);
            key(0x1B, true);
        }
        let result = picker.join().unwrap();
        assert!(done, "did not finish");
        assert_eq!(arrow_hot_spot(), normal, "cursor not restored");
        assert_eq!(CLICKS.load(Ordering::SeqCst), 0, "a click got through");
        assert!(!visible(PILL_CLASS));
        result
    };
    let click = |down, up| {
        mouse(down, 0);
        mouse(up, 0);
    };
    let press = |vk| {
        key(vk, false);
        key(vk, true);
    };

    assert_eq!(
        run_with(&|| click(MOUSEEVENTF_LEFTDOWN, MOUSEEVENTF_LEFTUP)),
        Some((GREEN, Choice::Open))
    );
    assert_eq!(
        run_with(&|| click(MOUSEEVENTF_MIDDLEDOWN, MOUSEEVENTF_MIDDLEUP)),
        Some((GREEN, Choice::Copy))
    );
    assert_eq!(
        run_with(&|| click(MOUSEEVENTF_RIGHTDOWN, MOUSEEVENTF_RIGHTUP)),
        None
    );
    assert_eq!(run_with(&|| press(0x1B)), None);
    assert_eq!(run_with(&|| press(0x0D)), Some((GREEN, Choice::Open)));
    assert_eq!(run_with(&|| press(0x20)), Some((GREEN, Choice::Copy)));
    assert_eq!(
        run_with(&|| {
            key(0x11, false);
            press(u16::from(b'C'));
            key(0x11, true);
        }),
        Some((GREEN, Choice::Copy))
    );
    // Wheel up opens the zoom, wheel down closes it.
    assert_eq!(
        run_with(&|| {
            mouse(MOUSEEVENTF_WHEEL, 120);
            pump(Duration::from_millis(200));
            assert!(visible(ZOOM_CLASS), "no zoom");
            mouse(MOUSEEVENTF_WHEEL, -120);
            assert!(!visible(ZOOM_CLASS), "zoom stayed");
            press(0x1B);
        }),
        None
    );
    unsafe {
        let _ = SetCursorPos(before.x, before.y);
    }
}
