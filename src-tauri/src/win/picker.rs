//! The screen colour picker, matching PowerToys Color Picker while picking: the
//! live desktop stays visible, the pointer becomes a crosshair and a small
//! acrylic pill beside it shows the colour underneath. The wheel opens a zoom
//! window over a snapshot of the 50×50 pixels around the pointer.
//!
//! Sizes and behaviour follow PowerToys' `ColorPickerUI` (MIT); the code is
//! our own. This file holds the geometry, input mapping and zoom drawing;
//! `native` holds the Win32 windows and hooks. Only the pixels being shown are
//! ever read, and nothing is saved.
//!
//! Left click or Enter picks and opens the launcher; middle click, Space or
//! Ctrl+C copies and stays put; Esc, Backspace or right click cancels. Arrows
//! nudge one pixel (Shift: ten).

use crate::color::Rgb;

#[cfg(windows)]
mod native;
#[cfg(windows)]
pub use native::{pick, restore_cursor, shutdown, toast};

#[cfg(not(windows))]
pub fn pick(_format: crate::color::Format) -> Option<(Rgb, Choice)> {
    None
}
#[cfg(not(windows))]
pub fn toast(_message: &str, _colour: Rgb) {}
#[cfg(not(windows))]
pub fn restore_cursor() {}
#[cfg(not(windows))]
pub fn shutdown() {}

/// What a click or key asks the picker to do.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Choice {
    /// Pick and show the colour in the launcher.
    Open,
    /// Pick and copy it, without opening the launcher.
    Copy,
    Cancel,
}

// ---- Input ---------------------------------------------------------------

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Button {
    Left,
    Middle,
    Right,
    /// Back / forward: swallowed, otherwise ignored.
    Extra,
}

/// What a low-level hook saw.
#[derive(Debug, Clone, Copy)]
pub enum Event {
    Button {
        button: Button,
        down: bool,
    },
    Wheel(i32),
    Key {
        vk: u16,
        down: bool,
        ctrl: bool,
        shift: bool,
        /// Alt or Win is held, so this is somebody else's chord.
        system: bool,
    },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Command {
    Finish(Choice),
    /// Whole wheel notches; positive zooms in.
    Zoom(i32),
    Nudge(i32, i32),
}

const VK_BACK: u16 = 0x08;
const VK_RETURN: u16 = 0x0D;
const VK_ESCAPE: u16 = 0x1B;
const VK_SPACE: u16 = 0x20;
const VK_LEFT: u16 = 0x25;
const VK_UP: u16 = 0x26;
const VK_RIGHT: u16 = 0x27;
const VK_DOWN: u16 = 0x28;
const VK_C: u16 = b'C' as u16;

/// Keys the picker may take; their state at start-up is remembered.
pub const KEYS: [u16; 9] = [
    VK_BACK, VK_RETURN, VK_ESCAPE, VK_SPACE, VK_LEFT, VK_UP, VK_RIGHT, VK_DOWN, VK_C,
];

/// Turns hook events into commands. Picking happens on release, and only for a
/// press this picker swallowed, so the app underneath never sees half a click
/// and the key or button that started picking cannot also end it.
#[derive(Default)]
pub struct Input {
    buttons: Vec<Button>,
    keys: Vec<(u16, Option<Choice>)>,
    /// Keys already held when picking started: left alone until released.
    ignored: Vec<u16>,
    wheel: i32,
}

impl Input {
    pub fn new(held: Vec<u16>) -> Self {
        Self {
            ignored: held,
            ..Default::default()
        }
    }

    /// Returns whether to swallow the event, and what it asks for.
    pub fn handle(&mut self, event: Event) -> (bool, Option<Command>) {
        match event {
            Event::Button { button, down: true } => {
                self.buttons.push(button);
                (true, None)
            }
            Event::Button {
                button,
                down: false,
            } => {
                let Some(i) = self.buttons.iter().position(|b| *b == button) else {
                    return (false, None);
                };
                self.buttons.remove(i);
                let choice = match button {
                    Button::Left => Some(Choice::Open),
                    Button::Middle => Some(Choice::Copy),
                    Button::Right => Some(Choice::Cancel),
                    Button::Extra => None,
                };
                (true, choice.map(Command::Finish))
            }
            Event::Wheel(delta) => {
                // Touchpads send many small deltas.
                self.wheel += delta;
                let notches = self.wheel / 120;
                self.wheel %= 120;
                (true, (notches != 0).then_some(Command::Zoom(notches)))
            }
            Event::Key {
                vk,
                down: true,
                ctrl,
                shift,
                system,
            } => self.key_down(vk, ctrl, shift, system),
            Event::Key {
                vk, down: false, ..
            } => {
                if let Some(i) = self.ignored.iter().position(|k| *k == vk) {
                    self.ignored.remove(i);
                    return (false, None);
                }
                let Some(i) = self.keys.iter().position(|(k, _)| *k == vk) else {
                    return (false, None);
                };
                let (_, choice) = self.keys.remove(i);
                (true, choice.map(Command::Finish))
            }
        }
    }

    fn key_down(
        &mut self,
        vk: u16,
        ctrl: bool,
        shift: bool,
        system: bool,
    ) -> (bool, Option<Command>) {
        // Auto-repeat of a key we already hold back.
        let held = self.keys.iter().any(|(k, _)| *k == vk);
        if system || self.ignored.contains(&vk) {
            return (held, None);
        }
        let step = if shift { 10 } else { 1 };
        let nudge = match vk {
            VK_LEFT => Some((-step, 0)),
            VK_RIGHT => Some((step, 0)),
            VK_UP => Some((0, -step)),
            VK_DOWN => Some((0, step)),
            _ => None,
        };
        let choice = match vk {
            VK_ESCAPE | VK_BACK => Some(Choice::Cancel),
            VK_RETURN if !ctrl => Some(Choice::Open),
            VK_SPACE if !ctrl => Some(Choice::Copy),
            VK_C if ctrl => Some(Choice::Copy),
            _ => None,
        };
        if nudge.is_none() && choice.is_none() {
            return (held, None);
        }
        if !held {
            self.keys.push((vk, choice));
        }
        (true, nudge.map(|(x, y)| Command::Nudge(x, y)))
    }
}

// ---- Geometry ------------------------------------------------------------

/// A rectangle in physical pixels.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Rect {
    pub x: i32,
    pub y: i32,
    pub w: i32,
    pub h: i32,
}

/// DIPs to physical pixels.
pub fn px(dip: f32, scale: f32) -> i32 {
    (dip * scale).round() as i32
}

/// The pill's card: a 32 swatch inside an 8 margin and 1px border, then the
/// colour code.
pub fn pill_size(text_width: i32, scale: f32) -> (i32, i32) {
    (
        px(49.0, scale) + text_width + px(9.0, scale),
        px(50.0, scale),
    )
}

/// Below and right of the pointer, flipped at the monitor's edges. The offsets
/// are PowerToys': (5, 10) plus the 16 of shadow padding around its card.
pub fn place_pill(cursor: (i32, i32), size: (i32, i32), bounds: Rect, scale: f32) -> (i32, i32) {
    let pad = px(16.0, scale);
    let axis = |at: i32, offset: i32, size: i32, edge: i32| {
        if at + offset + size + pad <= edge {
            at + offset
        } else {
            at - offset - size
        }
    };
    (
        axis(cursor.0, px(21.0, scale), size.0, bounds.x + bounds.w),
        axis(cursor.1, px(26.0, scale), size.1, bounds.y + bounds.h),
    )
}

// ---- Zoom ----------------------------------------------------------------

/// Screen pixels across the zoom snapshot.
pub const ZOOM_SOURCE: i32 = 50;
/// Level 0 is closed; 1–4 show the snapshot at 1×, 2×, 4× and 8×.
pub const MAX_ZOOM: i32 = 4;
pub const ZOOM_ANIMATION_MS: f32 = 200.0;

/// Size of the zoomed image in DIPs at a level.
pub fn zoom_dip(level: i32) -> f32 {
    (ZOOM_SOURCE << (level.clamp(1, MAX_ZOOM) - 1)) as f32
}

/// The size part way through a resize: sine ease-out growing, quadratic
/// ease-in shrinking.
pub fn zoom_ease(from: f32, to: f32, t: f32) -> f32 {
    let t = t.clamp(0.0, 1.0);
    let eased = if to > from {
        (t * std::f32::consts::FRAC_PI_2).sin()
    } else {
        t * t
    };
    from + (to - from) * eased
}

/// The snapshot pixel under a point given in canvas pixels.
pub fn zoom_cell(point: (f32, f32), size: i32) -> Option<(i32, i32)> {
    let inside = |v: f32| v >= 0.0 && v < size as f32;
    if !inside(point.0) || !inside(point.1) {
        return None;
    }
    let cell = |v: f32| ((v * ZOOM_SOURCE as f32 / size as f32) as i32).min(ZOOM_SOURCE - 1);
    Some((cell(point.0), cell(point.1)))
}

fn is_light(c: Rgb) -> bool {
    0.299 * c.r as f32 + 0.587 * c.g as f32 + 0.114 * c.b as f32 > 140.0
}

/// A BGRA buffer being drawn into.
pub struct Canvas<'a> {
    pub pixels: &'a mut [u8],
    pub width: i32,
    pub height: i32,
}

impl Canvas<'_> {
    /// Source-over onto premultiplied alpha.
    pub fn blend(&mut self, x: i32, y: i32, colour: Rgb, alpha: f32) {
        if x < 0 || y < 0 || x >= self.width || y >= self.height || alpha <= 0.0 {
            return;
        }
        // In 256ths: drawing the zoom grid is mostly this.
        let a = (alpha.min(1.0) * 256.0) as u32;
        let i = (y * self.width + x) as usize * 4;
        let over = [colour.b, colour.g, colour.r, 255];
        for (under, over) in self.pixels[i..i + 4].iter_mut().zip(over) {
            *under = ((over as u32 * a + *under as u32 * (256 - a) + 128) >> 8) as u8;
        }
    }

    pub fn fill(&mut self, rect: Rect, colour: Rgb, alpha: f32) {
        for y in rect.y.max(0)..(rect.y + rect.h).min(self.height) {
            for x in rect.x.max(0)..(rect.x + rect.w).min(self.width) {
                self.blend(x, y, colour, alpha);
            }
        }
    }

    /// A rounded rectangle, anti-aliased, with an optional 1px-style stroke
    /// just inside its edge.
    pub fn round_rect(
        &mut self,
        rect: Rect,
        radius: f32,
        fill: (Rgb, f32),
        stroke: Option<(Rgb, f32, f32)>,
    ) {
        for y in rect.y..rect.y + rect.h {
            for x in rect.x..rect.x + rect.w {
                let qx = (x as f32 + 0.5 - rect.x as f32 - rect.w as f32 / 2.0).abs()
                    - (rect.w as f32 / 2.0 - radius);
                let qy = (y as f32 + 0.5 - rect.y as f32 - rect.h as f32 / 2.0).abs()
                    - (rect.h as f32 / 2.0 - radius);
                let d = qx.max(0.0).hypot(qy.max(0.0)) + qx.max(qy).min(0.0) - radius;
                let coverage = (0.5 - d).clamp(0.0, 1.0);
                self.blend(x, y, fill.0, fill.1 * coverage);
                if let Some((colour, alpha, width)) = stroke {
                    self.blend(
                        x,
                        y,
                        colour,
                        alpha * coverage * (d + width + 0.5).clamp(0.0, 1.0),
                    );
                }
            }
        }
    }
}

/// Draws the snapshot (`ZOOM_SOURCE`² colours) enlarged to `size` pixels at
/// `origin`: nearest neighbour, a grid that adapts to each pixel's brightness
/// and fades away from the pointer, the pointed cell outlined, and a small
/// patch of its colour under the crosshair.
pub fn draw_zoom(
    canvas: &mut Canvas,
    origin: (i32, i32),
    size: i32,
    scale: f32,
    source: &[Rgb],
    pointer: (f32, f32),
) {
    let n = ZOOM_SOURCE;
    let at = |i: i32, j: i32| source[(j * n + i) as usize];
    // Which snapshot column or row each canvas pixel shows.
    let map: Vec<i32> = (0..size).map(|p| ((2 * p + 1) * n) / (2 * size)).collect();
    // Cards are never smaller than their image, so no clipping is needed.
    debug_assert!(origin.0 + size <= canvas.width && origin.1 + size <= canvas.height);
    let mut line_of_pixels = vec![0u8; size as usize * 4];
    let mut built = -1;
    for (y, &row) in map.iter().enumerate() {
        // Neighbouring lines repeat the same snapshot row.
        if row != built {
            for (p, &col) in line_of_pixels.chunks_exact_mut(4).zip(&map) {
                let c = at(col, row);
                p.copy_from_slice(&[c.b, c.g, c.r, 255]);
            }
            built = row;
        }
        let start = ((origin.1 + y as i32) * canvas.width + origin.0) as usize * 4;
        canvas.pixels[start..start + line_of_pixels.len()].copy_from_slice(&line_of_pixels);
    }
    // Only once the cells are big enough to see between the lines.
    if (size as f32 / scale) / (n as f32) < 4.0 {
        return;
    }
    let Some((px_, py_)) = zoom_cell(pointer, size) else {
        return;
    };
    let cell = size as f32 / n as f32;
    let corners = [(0.0, 0.0), (1.0, 0.0), (0.0, 1.0), (1.0, 1.0)];
    let far = corners
        .iter()
        .map(|(x, y)| (pointer.0 - x * size as f32).hypot(pointer.1 - y * size as f32))
        .fold(1.0f32, f32::max);
    let line = px(1.0, scale).max(1);
    let edge = |i: i32| (i as f32 * cell).round() as i32;
    for j in 0..n {
        for i in 0..n {
            let mid = ((i as f32 + 0.5) * cell, (j as f32 + 0.5) * cell);
            let fade = 1.0 - (mid.0 - pointer.0).hypot(mid.1 - pointer.1) / far;
            if fade <= 0.05 {
                continue;
            }
            let colour = contrast(at(i, j));
            let alpha = fade.min(1.0) * 160.0 / 255.0;
            let (x, y) = (origin.0 + edge(i), origin.1 + edge(j));
            let (w, h) = (edge(i + 1) - edge(i), edge(j + 1) - edge(j));
            // Left and top edges of the cell.
            canvas.fill(Rect { x, y, w: line, h }, colour, alpha);
            canvas.fill(
                Rect {
                    x: x + line,
                    y,
                    w: w - line,
                    h: line,
                },
                colour,
                alpha,
            );
        }
    }
    let picked = at(px_, py_);
    let outline = contrast(picked);
    let stroke = px(2.0, scale).max(2);
    let (left, top) = (
        origin.0 + edge(px_) - stroke / 2,
        origin.1 + edge(py_) - stroke / 2,
    );
    let (w, h) = (
        edge(px_ + 1) - edge(px_) + stroke,
        edge(py_ + 1) - edge(py_) + stroke,
    );
    for rect in [
        Rect {
            x: left,
            y: top,
            w,
            h: stroke,
        },
        Rect {
            x: left,
            y: top + h - stroke,
            w,
            h: stroke,
        },
        Rect {
            x: left,
            y: top + stroke,
            w: stroke,
            h: h - 2 * stroke,
        },
        Rect {
            x: left + w - stroke,
            y: top + stroke,
            w: stroke,
            h: h - 2 * stroke,
        },
    ] {
        canvas.fill(rect, outline, 1.0);
    }
    let patch = px(4.0, scale);
    canvas.fill(
        Rect {
            x: origin.0 + pointer.0 as i32 - patch / 2,
            y: origin.1 + pointer.1 as i32 - patch / 2,
            w: patch,
            h: patch,
        },
        picked,
        1.0,
    );
}

/// Black on light pixels, white on dark ones.
fn contrast(colour: Rgb) -> Rgb {
    if is_light(colour) {
        Rgb::new(0, 0, 0)
    } else {
        Rgb::new(255, 255, 255)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn button(input: &mut Input, button: Button, down: bool) -> (bool, Option<Command>) {
        input.handle(Event::Button { button, down })
    }

    fn key(input: &mut Input, vk: u16, down: bool, ctrl: bool) -> (bool, Option<Command>) {
        input.handle(Event::Key {
            vk,
            down,
            ctrl,
            shift: false,
            system: false,
        })
    }

    #[test]
    fn clicks_are_swallowed_and_act_on_release() {
        for (b, choice) in [
            (Button::Left, Choice::Open),
            (Button::Middle, Choice::Copy),
            (Button::Right, Choice::Cancel),
        ] {
            let mut input = Input::default();
            assert_eq!(button(&mut input, b, true), (true, None));
            assert_eq!(
                button(&mut input, b, false),
                (true, Some(Command::Finish(choice)))
            );
        }
        let mut input = Input::default();
        button(&mut input, Button::Extra, true);
        assert_eq!(button(&mut input, Button::Extra, false), (true, None));
    }

    #[test]
    fn a_release_without_a_press_is_not_ours() {
        // The click that ran "Pick colour" is still being released.
        let mut input = Input::default();
        assert_eq!(button(&mut input, Button::Left, false), (false, None));
    }

    #[test]
    fn keys_map_to_actions() {
        for (vk, ctrl, choice) in [
            (VK_ESCAPE, false, Choice::Cancel),
            (VK_BACK, false, Choice::Cancel),
            (VK_RETURN, false, Choice::Open),
            (VK_SPACE, false, Choice::Copy),
            (VK_C, true, Choice::Copy),
        ] {
            let mut input = Input::default();
            assert_eq!(key(&mut input, vk, true, ctrl), (true, None));
            // Auto-repeat is eaten too.
            assert_eq!(key(&mut input, vk, true, ctrl), (true, None));
            assert_eq!(
                key(&mut input, vk, false, ctrl),
                (true, Some(Command::Finish(choice)))
            );
        }
    }

    #[test]
    fn other_keys_and_system_chords_pass_through() {
        let mut input = Input::default();
        assert_eq!(key(&mut input, VK_C, true, false), (false, None));
        assert_eq!(key(&mut input, VK_C, false, false), (false, None));
        assert_eq!(key(&mut input, 0x41, true, false), (false, None));
        let alt_space = Event::Key {
            vk: VK_SPACE,
            down: true,
            ctrl: false,
            shift: false,
            system: true,
        };
        assert_eq!(input.handle(alt_space), (false, None));
    }

    #[test]
    fn the_enter_that_started_picking_cannot_end_it() {
        let mut input = Input::new(vec![VK_RETURN]);
        assert_eq!(key(&mut input, VK_RETURN, true, false), (false, None));
        assert_eq!(key(&mut input, VK_RETURN, false, false), (false, None));
        assert_eq!(key(&mut input, VK_RETURN, true, false), (true, None));
    }

    #[test]
    fn arrows_nudge_and_the_wheel_zooms() {
        let mut input = Input::default();
        assert_eq!(
            key(&mut input, VK_LEFT, true, false),
            (true, Some(Command::Nudge(-1, 0)))
        );
        let shifted = Event::Key {
            vk: VK_DOWN,
            down: true,
            ctrl: false,
            shift: true,
            system: false,
        };
        assert_eq!(input.handle(shifted), (true, Some(Command::Nudge(0, 10))));
        assert_eq!(
            input.handle(Event::Wheel(120)),
            (true, Some(Command::Zoom(1)))
        );
        // A touchpad: three small deltas make one notch.
        assert_eq!(input.handle(Event::Wheel(-40)), (true, None));
        assert_eq!(input.handle(Event::Wheel(-40)), (true, None));
        assert_eq!(
            input.handle(Event::Wheel(-40)),
            (true, Some(Command::Zoom(-1)))
        );
    }

    const SCREEN: Rect = Rect {
        x: -1920,
        y: 0,
        w: 1920,
        h: 1080,
    };

    #[test]
    fn the_pill_never_covers_the_pointer_and_flips_at_edges() {
        for scale in [1.0, 1.25, 1.5, 2.0] {
            let size = pill_size(px(60.0, scale), scale);
            for cursor in [(-1900, 5), (-1, 5), (-1900, 1079), (-1, 1079), (-900, 500)] {
                let (x, y) = place_pill(cursor, size, SCREEN, scale);
                assert!(x > cursor.0 || x + size.0 < cursor.0, "{cursor:?}");
                assert!(y > cursor.1 || y + size.1 < cursor.1, "{cursor:?}");
                assert!(x >= SCREEN.x && x + size.0 <= SCREEN.x + SCREEN.w);
                assert!(y >= SCREEN.y && y + size.1 <= SCREEN.y + SCREEN.h);
            }
        }
        assert_eq!(place_pill((-900, 500), (120, 50), SCREEN, 1.0), (-879, 526));
    }

    #[test]
    fn zoom_levels_and_easing() {
        assert_eq!([1, 2, 3, 4].map(zoom_dip), [50.0, 100.0, 200.0, 400.0]);
        assert_eq!(zoom_ease(50.0, 100.0, 0.0), 50.0);
        assert_eq!(zoom_ease(50.0, 100.0, 2.0), 100.0);
        assert!(zoom_ease(50.0, 100.0, 0.5) > 75.0);
        assert!(zoom_ease(100.0, 50.0, 0.5) > 75.0);
        assert_eq!(zoom_cell((200.5, 200.5), 400), Some((25, 25)));
        assert_eq!(zoom_cell((-0.5, 3.0), 400), None);
        assert_eq!(zoom_cell((400.0, 3.0), 400), None);
    }

    #[test]
    fn zoom_draws_the_snapshot_and_marks_the_pointed_pixel() {
        let green = Rgb::new(111, 214, 154);
        let blue = Rgb::new(20, 30, 200);
        let mut source = vec![blue; (ZOOM_SOURCE * ZOOM_SOURCE) as usize];
        source[(25 * ZOOM_SOURCE + 25) as usize] = green;
        let size = 400;
        let mut pixels = vec![0u8; (size * size * 4) as usize];
        let mut canvas = Canvas {
            pixels: &mut pixels,
            width: size,
            height: size,
        };
        draw_zoom(&mut canvas, (0, 0), size, 1.0, &source, (204.0, 204.0));
        let at = |x: i32, y: i32| {
            let i = (y * size + x) as usize * 4;
            Rgb::new(pixels[i + 2], pixels[i + 1], pixels[i])
        };
        assert_eq!(at(204, 204), green);
        assert_eq!(at(202, 206), green);
        // The outline is black around a light pixel.
        assert_eq!(at(200, 204), Rgb::new(0, 0, 0));
        // Inside an ordinary cell, away from its grid lines.
        assert_eq!(at(4, 4), blue);
        // A grid line near the pointer is lighter than the dark cell.
        assert!(at(216, 220).r > blue.r);
    }
}
