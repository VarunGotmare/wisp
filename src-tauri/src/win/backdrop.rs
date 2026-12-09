//! Our own blur behind the card, clipped to the card's large rounded corners.
//!
//! The system acrylic fills the window rectangle and DWM only rounds a window
//! at about 8px. Instead, a composition visual behind the webview samples the
//! desktop (the "host backdrop" brush, already blurred by DWM) and is clipped
//! by an anti-aliased rounded rectangle. A window region would be jagged.
//!
//! The clip follows the card's size as the page reports it, not the window's:
//! at fractional scaling the two differ by a pixel or two.
//!
//! Everything here runs on the UI thread.

use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use windows::core::{Interface, Result};
use windows::System::DispatcherQueueController;
use windows::Win32::Foundation::{HWND, RECT};
use windows::Win32::Graphics::Dwm::{DwmSetWindowAttribute, DWMWA_USE_HOSTBACKDROPBRUSH};
use windows::Win32::System::WinRT::Composition::ICompositorDesktopInterop;
use windows::Win32::System::WinRT::{
    CreateDispatcherQueueController, DispatcherQueueOptions, DQTAT_COM_NONE, DQTYPE_THREAD_CURRENT,
};
use windows::Win32::UI::HiDpi::GetDpiForWindow;
use windows::Win32::UI::WindowsAndMessaging::{GetClientRect, IsZoomed};
use windows::UI::Composition::Desktop::DesktopWindowTarget;
use windows::UI::Composition::{CompositionRoundedRectangleGeometry, Compositor, SpriteVisual};
use windows_numerics::Vector2;

/// `--kit-radius-bar` and `--kit-radius-card` in tokens.css.
const BAR_RADIUS: f32 = 28.0;
const CARD_RADIUS: f32 = 22.0;
/// A window no taller than this (logical px) is the bar on its own.
const BAR_HEIGHT: f32 = 60.0;

struct Backdrop {
    hwnd: HWND,
    visual: SpriteVisual,
    shape: CompositionRoundedRectangleGeometry,
    /// Logical size of the card; the whole window until the page reports it.
    card: Cell<Option<(f32, f32)>>,
    // Dropping any of these removes the backdrop.
    _target: DesktopWindowTarget,
    _compositor: Compositor,
    _queue: Option<DispatcherQueueController>,
}

thread_local! {
    /// One per window (the launcher, the tray flyout, Settings), by handle.
    static BACKDROPS: RefCell<HashMap<isize, Backdrop>> = RefCell::new(HashMap::new());
}

fn create(hwnd: HWND) -> Result<Backdrop> {
    // The compositor needs a dispatcher queue; this fails if the thread
    // already has one, which is just as good.
    let queue = unsafe {
        CreateDispatcherQueueController(DispatcherQueueOptions {
            dwSize: std::mem::size_of::<DispatcherQueueOptions>() as u32,
            threadType: DQTYPE_THREAD_CURRENT,
            apartmentType: DQTAT_COM_NONE,
        })
    }
    .ok();
    let enable = windows::core::BOOL(1);
    unsafe {
        DwmSetWindowAttribute(
            hwnd,
            DWMWA_USE_HOSTBACKDROPBRUSH,
            &enable as *const _ as *const _,
            std::mem::size_of_val(&enable) as u32,
        )?;
    }
    let compositor = Compositor::new()?;
    let interop: ICompositorDesktopInterop = compositor.cast()?;
    // Not topmost: the visual sits behind the webview's child window.
    let target = unsafe { interop.CreateDesktopWindowTarget(hwnd, false)? };
    let visual = compositor.CreateSpriteVisual()?;
    visual.SetRelativeSizeAdjustment(Vector2 { X: 1.0, Y: 1.0 })?;
    visual.SetBrush(&compositor.CreateHostBackdropBrush()?)?;
    let shape = compositor.CreateRoundedRectangleGeometry()?;
    visual.SetClip(&compositor.CreateGeometricClipWithGeometry(&shape)?)?;
    target.SetRoot(&visual)?;
    Ok(Backdrop {
        hwnd,
        visual,
        shape,
        card: Cell::new(None),
        _target: target,
        _compositor: compositor,
        _queue: queue,
    })
}

/// Fits the clip to the card at the window's current DPI.
fn reshape(b: &Backdrop) -> Result<()> {
    let scale = unsafe { GetDpiForWindow(b.hwnd) }.max(96) as f32 / 96.0;
    let size = match b.card.get() {
        Some((width, height)) => Vector2 {
            X: width * scale,
            Y: height * scale,
        },
        None => {
            let mut rect = RECT::default();
            unsafe { GetClientRect(b.hwnd, &mut rect)? };
            Vector2 {
                X: rect.right as f32,
                Y: rect.bottom as f32,
            }
        }
    };
    let radius = if unsafe { IsZoomed(b.hwnd) }.as_bool() {
        // Maximised: the window meets the screen edge, no corners.
        0.0
    } else if size.Y <= BAR_HEIGHT * scale {
        BAR_RADIUS
    } else {
        CARD_RADIUS
    };
    let radius = (radius * scale).min(size.Y / 2.0);
    b.shape.SetSize(size)?;
    b.shape.SetCornerRadius(Vector2 {
        X: radius,
        Y: radius,
    })
}

/// Creates the backdrop. On error the caller falls back to system acrylic.
pub fn install(hwnd: HWND) -> Result<()> {
    let backdrop = create(hwnd)?;
    reshape(&backdrop)?;
    BACKDROPS.with(|map| map.borrow_mut().insert(hwnd.0 as isize, backdrop));
    Ok(())
}

/// Whether `install` succeeded for this window.
pub fn is_installed(hwnd: HWND) -> bool {
    BACKDROPS.with(|map| map.borrow().contains_key(&(hwnd.0 as isize)))
}

/// Drops the window's backdrop, for a window that is about to be destroyed.
pub fn remove(hwnd: HWND) {
    BACKDROPS.with(|map| map.borrow_mut().remove(&(hwnd.0 as isize)));
}

fn with(hwnd: HWND, f: impl FnOnce(&Backdrop) -> Result<()>) {
    BACKDROPS.with(|map| {
        if let Some(b) = map.borrow().get(&(hwnd.0 as isize)) {
            if let Err(e) = f(b) {
                log::warn!("backdrop: {e}");
            }
        }
    });
}

/// Call after a resize or DPI change.
pub fn update(hwnd: HWND) {
    with(hwnd, reshape);
}

/// Records the card's logical size and clips to it.
pub fn set_card(hwnd: HWND, width: f32, height: f32) {
    with(hwnd, |b| {
        b.card.set(Some((width, height)));
        reshape(b)
    });
}

/// Hidden for the solid fallback.
pub fn set_visible(hwnd: HWND, visible: bool) {
    with(hwnd, |b| {
        b.visual.SetIsVisible(visible)?;
        reshape(b)
    });
}
