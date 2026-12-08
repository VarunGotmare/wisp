//! Colour parsing, conversion and formats for the colour view, plus the pick
//! history. Colours are opaque sRGB; alpha in the input is ignored.

use serde::{Deserialize, Serialize};
use std::path::PathBuf;
use std::sync::Mutex;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Rgb {
    pub r: u8,
    pub g: u8,
    pub b: u8,
}

/// The format copied by default.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Format {
    #[default]
    Hex,
    Rgb,
    Hsl,
    Hsv,
    Oklch,
    Cmyk,
    Css,
    Xaml,
}

impl Format {
    pub fn label(self) -> &'static str {
        FORMATS
            .iter()
            .find(|(f, _)| *f == self)
            .map_or("HEX", |(_, label)| label)
    }
}

pub const FORMATS: [(Format, &str); 8] = [
    (Format::Hex, "HEX"),
    (Format::Rgb, "RGB"),
    (Format::Hsl, "HSL"),
    (Format::Hsv, "HSV"),
    (Format::Oklch, "OKLCH"),
    (Format::Cmyk, "CMYK"),
    (Format::Css, "CSS var"),
    (Format::Xaml, "XAML"),
];

fn byte(x: f64) -> u8 {
    (x * 255.0).round().clamp(0.0, 255.0) as u8
}

impl Rgb {
    pub fn new(r: u8, g: u8, b: u8) -> Self {
        Self { r, g, b }
    }

    fn unit(self) -> [f64; 3] {
        [self.r, self.g, self.b].map(|c| c as f64 / 255.0)
    }

    pub fn hex(self) -> String {
        format!("#{:02X}{:02X}{:02X}", self.r, self.g, self.b)
    }

    /// Hue in degrees, saturation and lightness in 0..=1.
    pub fn hsl(self) -> [f64; 3] {
        let [r, g, b] = self.unit();
        let (max, min) = (r.max(g).max(b), r.min(g).min(b));
        let (l, d) = ((max + min) / 2.0, max - min);
        let s = if d == 0.0 {
            0.0
        } else {
            d / (1.0 - (2.0 * l - 1.0).abs())
        };
        [hue(r, g, b), s.min(1.0), l]
    }

    pub fn from_hsl(h: f64, s: f64, l: f64) -> Self {
        let c = (1.0 - (2.0 * l - 1.0).abs()) * s;
        from_chroma(h, c, l - c / 2.0)
    }

    pub fn hsv(self) -> [f64; 3] {
        let [r, g, b] = self.unit();
        let (max, min) = (r.max(g).max(b), r.min(g).min(b));
        let s = if max == 0.0 { 0.0 } else { (max - min) / max };
        [hue(r, g, b), s, max]
    }

    pub fn from_hsv(h: f64, s: f64, v: f64) -> Self {
        let c = v * s;
        from_chroma(h, c, v - c)
    }

    /// Cyan, magenta, yellow, black in 0..=1 (naive, no colour profile).
    pub fn cmyk(self) -> [f64; 4] {
        let [r, g, b] = self.unit();
        let k = 1.0 - r.max(g).max(b);
        if k >= 1.0 {
            return [0.0, 0.0, 0.0, 1.0];
        }
        let f = |c: f64| (1.0 - c - k) / (1.0 - k);
        [f(r), f(g), f(b), k]
    }

    pub fn from_cmyk(c: f64, m: f64, y: f64, k: f64) -> Self {
        let f = |x: f64| byte((1.0 - x) * (1.0 - k));
        Self::new(f(c), f(m), f(y))
    }

    fn linear(self) -> [f64; 3] {
        self.unit().map(|c| {
            if c <= 0.04045 {
                c / 12.92
            } else {
                ((c + 0.055) / 1.055).powf(2.4)
            }
        })
    }

    /// OKLab lightness (0..=1), chroma and hue in degrees.
    pub fn oklch(self) -> [f64; 3] {
        let [r, g, b] = self.linear();
        let l = (0.4122214708 * r + 0.5363325363 * g + 0.0514459929 * b).cbrt();
        let m = (0.2119034982 * r + 0.6806995451 * g + 0.1073969566 * b).cbrt();
        let s = (0.0883024619 * r + 0.2817188376 * g + 0.6299787005 * b).cbrt();
        let light = 0.2104542553 * l + 0.7936177850 * m - 0.0040720468 * s;
        let a = 1.9779984951 * l - 2.4285922050 * m + 0.4505937099 * s;
        let bb = 0.0259040371 * l + 0.7827717662 * m - 0.8086757660 * s;
        let chroma = a.hypot(bb);
        // Greys have no meaningful hue.
        let hue = if chroma < 1e-4 {
            0.0
        } else {
            bb.atan2(a).to_degrees().rem_euclid(360.0)
        };
        [light, if chroma < 1e-4 { 0.0 } else { chroma }, hue]
    }

    /// Out-of-gamut values are clipped per channel.
    pub fn from_oklch(light: f64, chroma: f64, hue: f64) -> Self {
        let (a, b) = (
            chroma * hue.to_radians().cos(),
            chroma * hue.to_radians().sin(),
        );
        let l = (light + 0.3963377774 * a + 0.2158037573 * b).powi(3);
        let m = (light - 0.1055613458 * a - 0.0638541728 * b).powi(3);
        let s = (light - 0.0894841775 * a - 1.2914855480 * b).powi(3);
        let linear = [
            4.0767416621 * l - 3.3077115913 * m + 0.2309699292 * s,
            -1.2684380046 * l + 2.6097574011 * m - 0.3413193965 * s,
            -0.0041960863 * l - 0.7034186147 * m + 1.7076147010 * s,
        ];
        let [r, g, b] = linear.map(|c| {
            byte(if c <= 0.0031308 {
                12.92 * c
            } else {
                1.055 * c.powf(1.0 / 2.4) - 0.055
            })
        });
        Self::new(r, g, b)
    }

    /// WCAG 2 relative luminance.
    fn luminance(self) -> f64 {
        let [r, g, b] = self.linear();
        0.2126 * r + 0.7152 * g + 0.0722 * b
    }

    /// WCAG 2 contrast ratio, 1..=21.
    pub fn contrast(self, other: Self) -> f64 {
        let (a, b) = (self.luminance(), other.luminance());
        (a.max(b) + 0.05) / (a.min(b) + 0.05)
    }

    /// `amount` 0..=1 of the way towards `other`.
    fn mix(self, other: Self, amount: f64) -> Self {
        let f = |a: u8, b: u8| (a as f64 + (b as f64 - a as f64) * amount).round() as u8;
        Self::new(f(self.r, other.r), f(self.g, other.g), f(self.b, other.b))
    }

    pub fn format(self, format: Format) -> String {
        let pct = |x: f64| (x * 100.0).round();
        let deg = |h: f64| h.round() % 360.0;
        match format {
            Format::Hex => self.hex(),
            Format::Rgb => format!("rgb({}, {}, {})", self.r, self.g, self.b),
            Format::Hsl => {
                let [h, s, l] = self.hsl();
                format!("hsl({}, {}%, {}%)", deg(h), pct(s), pct(l))
            }
            Format::Hsv => {
                let [h, s, v] = self.hsv();
                format!("hsv({}, {}%, {}%)", deg(h), pct(s), pct(v))
            }
            Format::Oklch => {
                let [l, c, h] = self.oklch();
                format!("oklch({:.2}% {:.4} {:.2})", l * 100.0, c, h)
            }
            Format::Cmyk => {
                let [c, m, y, k] = self.cmyk();
                format!("cmyk({}%, {}%, {}%, {}%)", pct(c), pct(m), pct(y), pct(k))
            }
            Format::Css => {
                let hex = self.hex().to_lowercase();
                format!("--color-{}: {hex};", &hex[1..])
            }
            Format::Xaml => format!("<SolidColorBrush Color=\"#FF{}\"/>", &self.hex()[1..]),
        }
    }
}

fn hue(r: f64, g: f64, b: f64) -> f64 {
    let (max, min) = (r.max(g).max(b), r.min(g).min(b));
    let d = max - min;
    if d == 0.0 {
        return 0.0;
    }
    let sector = if max == r {
        ((g - b) / d).rem_euclid(6.0)
    } else if max == g {
        (b - r) / d + 2.0
    } else {
        (r - g) / d + 4.0
    };
    sector * 60.0
}

fn from_chroma(h: f64, c: f64, m: f64) -> Rgb {
    let h = h.rem_euclid(360.0) / 60.0;
    let x = c * (1.0 - (h % 2.0 - 1.0).abs());
    let (r, g, b) = match h as u8 {
        0 => (c, x, 0.0),
        1 => (x, c, 0.0),
        2 => (0.0, c, x),
        3 => (0.0, x, c),
        4 => (x, 0.0, c),
        _ => (c, 0.0, x),
    };
    Rgb::new(byte(r + m), byte(g + m), byte(b + m))
}

/// `#rgb`, `#rrggbb[aa]`, `rgb()`, `hsl()`, `hsv()`, `oklch()`, `cmyk()` or a
/// CSS colour name.
pub fn parse(text: &str) -> Option<Rgb> {
    let text = text.trim().trim_end_matches(';').to_ascii_lowercase();
    if let Some(hex) = text.strip_prefix('#') {
        return parse_hex(hex);
    }
    if let Some((name, rest)) = text.split_once('(') {
        return parse_function(name.trim(), rest.strip_suffix(')')?);
    }
    named(&text)
}

fn parse_hex(hex: &str) -> Option<Rgb> {
    if !hex.bytes().all(|b| b.is_ascii_hexdigit()) {
        return None;
    }
    let full: String = match hex.len() {
        3 => hex.chars().flat_map(|c| [c, c]).collect(),
        6 | 8 => hex[..6].into(),
        _ => return None,
    };
    let n = u32::from_str_radix(&full, 16).ok()?;
    Some(Rgb::new((n >> 16) as u8, (n >> 8) as u8, n as u8))
}

fn parse_function(name: &str, body: &str) -> Option<Rgb> {
    // (value, had a % sign)
    let parts: Vec<(f64, bool)> = body
        .split(|c: char| c == ',' || c == '/' || c.is_whitespace())
        .filter(|p| !p.is_empty())
        .map(|p| {
            let number = p.trim_end_matches('%').trim_end_matches("deg");
            let value: f64 = number.parse().ok()?;
            value.is_finite().then_some((value, p.ends_with('%')))
        })
        .collect::<Option<_>>()?;
    let count = if name == "cmyk" { 4 } else { 3 };
    let alpha_allowed = matches!(name, "rgb" | "rgba" | "hsl" | "hsla" | "oklch");
    if parts.len() != count && !(alpha_allowed && parts.len() == count + 1) {
        return None;
    }
    let value = |i: usize| parts[i].0;
    // Percentages written with or without the sign.
    let percent = |i: usize| (parts[i].0 / 100.0).clamp(0.0, 1.0);
    Some(match name {
        "rgb" | "rgba" => {
            let channel = |i: usize| {
                let (v, is_pct) = parts[i];
                byte(if is_pct { v / 100.0 } else { v / 255.0 })
            };
            Rgb::new(channel(0), channel(1), channel(2))
        }
        "hsl" | "hsla" => Rgb::from_hsl(value(0), percent(1), percent(2)),
        "hsv" | "hsb" => Rgb::from_hsv(value(0), percent(1), percent(2)),
        "cmyk" => Rgb::from_cmyk(percent(0), percent(1), percent(2), percent(3)),
        "oklch" => {
            let (l, l_pct) = parts[0];
            let (c, c_pct) = parts[1];
            Rgb::from_oklch(
                (if l_pct || l > 1.0 { l / 100.0 } else { l }).clamp(0.0, 1.0),
                // CSS: 100% chroma is 0.4.
                (if c_pct { c * 0.004 } else { c }).clamp(0.0, 0.5),
                value(2),
            )
        }
        _ => return None,
    })
}

/// CSS named colours, `name:rrggbb`.
const NAMES: &str = "aliceblue:f0f8ff antiquewhite:faebd7 aqua:00ffff aquamarine:7fffd4 \
azure:f0ffff beige:f5f5dc bisque:ffe4c4 black:000000 blanchedalmond:ffebcd blue:0000ff \
blueviolet:8a2be2 brown:a52a2a burlywood:deb887 cadetblue:5f9ea0 chartreuse:7fff00 \
chocolate:d2691e coral:ff7f50 cornflowerblue:6495ed cornsilk:fff8dc crimson:dc143c cyan:00ffff \
darkblue:00008b darkcyan:008b8b darkgoldenrod:b8860b darkgray:a9a9a9 darkgreen:006400 \
darkgrey:a9a9a9 darkkhaki:bdb76b darkmagenta:8b008b darkolivegreen:556b2f darkorange:ff8c00 \
darkorchid:9932cc darkred:8b0000 darksalmon:e9967a darkseagreen:8fbc8f darkslateblue:483d8b \
darkslategray:2f4f4f darkslategrey:2f4f4f darkturquoise:00ced1 darkviolet:9400d3 \
deeppink:ff1493 deepskyblue:00bfff dimgray:696969 dimgrey:696969 dodgerblue:1e90ff \
firebrick:b22222 floralwhite:fffaf0 forestgreen:228b22 fuchsia:ff00ff gainsboro:dcdcdc \
ghostwhite:f8f8ff gold:ffd700 goldenrod:daa520 gray:808080 green:008000 greenyellow:adff2f \
grey:808080 honeydew:f0fff0 hotpink:ff69b4 indianred:cd5c5c indigo:4b0082 ivory:fffff0 \
khaki:f0e68c lavender:e6e6fa lavenderblush:fff0f5 lawngreen:7cfc00 lemonchiffon:fffacd \
lightblue:add8e6 lightcoral:f08080 lightcyan:e0ffff lightgoldenrodyellow:fafad2 \
lightgray:d3d3d3 lightgreen:90ee90 lightgrey:d3d3d3 lightpink:ffb6c1 lightsalmon:ffa07a \
lightseagreen:20b2aa lightskyblue:87cefa lightslategray:778899 lightslategrey:778899 \
lightsteelblue:b0c4de lightyellow:ffffe0 lime:00ff00 limegreen:32cd32 linen:faf0e6 \
magenta:ff00ff maroon:800000 mediumaquamarine:66cdaa mediumblue:0000cd mediumorchid:ba55d3 \
mediumpurple:9370db mediumseagreen:3cb371 mediumslateblue:7b68ee mediumspringgreen:00fa9a \
mediumturquoise:48d1cc mediumvioletred:c71585 midnightblue:191970 mintcream:f5fffa \
mistyrose:ffe4e1 moccasin:ffe4b5 navajowhite:ffdead navy:000080 oldlace:fdf5e6 olive:808000 \
olivedrab:6b8e23 orange:ffa500 orangered:ff4500 orchid:da70d6 palegoldenrod:eee8aa \
palegreen:98fb98 paleturquoise:afeeee palevioletred:db7093 papayawhip:ffefd5 peachpuff:ffdab9 \
peru:cd853f pink:ffc0cb plum:dda0dd powderblue:b0e0e6 purple:800080 rebeccapurple:663399 \
red:ff0000 rosybrown:bc8f8f royalblue:4169e1 saddlebrown:8b4513 salmon:fa8072 \
sandybrown:f4a460 seagreen:2e8b57 seashell:fff5ee sienna:a0522d silver:c0c0c0 skyblue:87ceeb \
slateblue:6a5acd slategray:708090 slategrey:708090 snow:fffafa springgreen:00ff7f \
steelblue:4682b4 tan:d2b48c teal:008080 thistle:d8bfd8 tomato:ff6347 turquoise:40e0d0 \
violet:ee82ee wheat:f5deb3 white:ffffff whitesmoke:f5f5f5 yellow:ffff00 yellowgreen:9acd32";

pub fn named(name: &str) -> Option<Rgb> {
    NAMES
        .split_whitespace()
        .filter_map(|entry| entry.split_once(':'))
        .find(|(n, _)| n.eq_ignore_ascii_case(name))
        .and_then(|(_, hex)| parse_hex(hex))
}

#[derive(Debug, Clone, Serialize)]
pub struct Formatted {
    pub id: Format,
    pub label: &'static str,
    pub value: String,
}

/// Everything the colour view shows for one colour.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Info {
    pub hex: String,
    /// What the editor nudges; kept unrounded so nudges do not drift.
    pub hsl: [f64; 3],
    pub formats: Vec<Formatted>,
    pub contrast_white: f64,
    pub contrast_black: f64,
    /// Darkest first, the colour itself in the middle.
    pub ramp: Vec<String>,
}

fn info_with(rgb: Rgb, hsl: [f64; 3]) -> Info {
    let (black, white) = (Rgb::new(0, 0, 0), Rgb::new(255, 255, 255));
    let ramp = [0.8, 0.6, 0.4, 0.2]
        .map(|a| rgb.mix(black, a))
        .into_iter()
        .chain([rgb])
        .chain([0.2, 0.4, 0.6, 0.8].map(|a| rgb.mix(white, a)))
        .map(Rgb::hex)
        .collect();
    Info {
        hex: rgb.hex(),
        hsl,
        formats: FORMATS
            .iter()
            .map(|&(id, label)| Formatted {
                id,
                label,
                value: rgb.format(id),
            })
            .collect(),
        contrast_white: rgb.contrast(white),
        contrast_black: rgb.contrast(black),
        ramp,
    }
}

pub fn info(rgb: Rgb) -> Info {
    info_with(rgb, rgb.hsl())
}

pub fn info_from_hsl(h: f64, s: f64, l: f64) -> Info {
    let hsl = [h.rem_euclid(360.0), s.clamp(0.0, 1.0), l.clamp(0.0, 1.0)];
    info_with(Rgb::from_hsl(hsl[0], hsl[1], hsl[2]), hsl)
}

const HISTORY: usize = 20;

/// Last picked colours, newest first, as `#RRGGBB`.
pub struct History {
    path: PathBuf,
    entries: Mutex<Vec<String>>,
}

impl History {
    pub fn load(path: PathBuf) -> Self {
        let entries: Vec<String> = std::fs::read(&path)
            .ok()
            .and_then(|b| serde_json::from_slice(&b).ok())
            .unwrap_or_default();
        let entries = entries
            .iter()
            .filter_map(|e| parse(e).map(Rgb::hex))
            .take(HISTORY)
            .collect();
        Self {
            path,
            entries: Mutex::new(entries),
        }
    }

    pub fn list(&self) -> Vec<String> {
        self.entries.lock().map(|e| e.clone()).unwrap_or_default()
    }

    pub fn add(&self, rgb: Rgb) -> Vec<String> {
        self.change(|entries| {
            let hex = rgb.hex();
            entries.retain(|e| *e != hex);
            entries.insert(0, hex);
            entries.truncate(HISTORY);
        })
    }

    pub fn clear(&self) -> Vec<String> {
        self.change(Vec::clear)
    }

    fn change(&self, f: impl FnOnce(&mut Vec<String>)) -> Vec<String> {
        let Ok(mut entries) = self.entries.lock() else {
            return Vec::new();
        };
        f(&mut entries);
        let saved = self
            .path
            .parent()
            .map_or(Ok(()), std::fs::create_dir_all)
            .and_then(|()| std::fs::write(&self.path, serde_json::to_vec(&*entries)?));
        if let Err(e) = saved {
            log::warn!("colour history: {e}");
        }
        entries.clone()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A spread of colours including every extreme.
    fn samples() -> impl Iterator<Item = Rgb> {
        let steps = || (0..=255u16).step_by(15).map(|v| v as u8);
        steps()
            .flat_map(move |r| steps().flat_map(move |g| steps().map(move |b| Rgb::new(r, g, b))))
    }

    fn close(a: Rgb, b: Rgb, tolerance: u8) -> bool {
        a.r.abs_diff(b.r) <= tolerance
            && a.g.abs_diff(b.g) <= tolerance
            && a.b.abs_diff(b.b) <= tolerance
    }

    #[test]
    fn spaces_round_trip_exactly() {
        for c in samples() {
            let [l, ch, h] = c.oklch();
            assert_eq!(Rgb::from_oklch(l, ch, h), c, "oklch");
            let [h, s, l] = c.hsl();
            assert_eq!(Rgb::from_hsl(h, s, l), c, "hsl");
            let [h, s, v] = c.hsv();
            assert_eq!(Rgb::from_hsv(h, s, v), c, "hsv");
            let [cy, m, y, k] = c.cmyk();
            assert_eq!(Rgb::from_cmyk(cy, m, y, k), c, "cmyk");
        }
    }

    #[test]
    fn formatted_text_parses_back() {
        for c in samples() {
            // Whole-percent formats lose a little precision.
            for (format, tolerance) in [
                (Format::Hex, 0),
                (Format::Rgb, 0),
                (Format::Oklch, 1),
                (Format::Hsl, 3),
                (Format::Hsv, 3),
                (Format::Cmyk, 3),
            ] {
                let text = c.format(format);
                let back = parse(&text).unwrap_or_else(|| panic!("{text}"));
                assert!(close(c, back, tolerance), "{c:?} -> {text} -> {back:?}");
            }
        }
    }

    #[test]
    fn known_oklch_values() {
        let [l, c, h] = Rgb::new(255, 0, 0).oklch();
        assert!((l - 0.62796).abs() < 1e-4);
        assert!((c - 0.25768).abs() < 1e-4);
        assert!((h - 29.2339).abs() < 1e-2);
        assert_eq!(
            Rgb::new(255, 255, 255).format(Format::Oklch),
            "oklch(100.00% 0.0000 0.00)"
        );
    }

    #[test]
    fn parses_the_usual_spellings() {
        let mint = Rgb::new(111, 214, 154);
        for text in [
            "#6fd69a",
            "#6FD69A;",
            "#6fd69aff",
            "rgb(111, 214, 154)",
            "RGB(111 214 154 / 50%)",
        ] {
            assert_eq!(parse(text), Some(mint), "{text}");
        }
        assert_eq!(parse("#fff"), Some(Rgb::new(255, 255, 255)));
        assert_eq!(parse("hsl(0, 100%, 50%)"), Some(Rgb::new(255, 0, 0)));
        assert_eq!(parse("RebeccaPurple"), Some(Rgb::new(102, 51, 153)));
        for bad in [
            "#ff",
            "#ggg",
            "rgb(1,2)",
            "rgb(1,2,x)",
            "hsl(",
            "notepad",
            "",
        ] {
            assert_eq!(parse(bad), None, "{bad}");
        }
    }

    #[test]
    fn formats_and_contrast() {
        let c = Rgb::new(111, 214, 154);
        assert_eq!(c.format(Format::Hsl), "hsl(145, 56%, 64%)");
        assert_eq!(c.format(Format::Css), "--color-6fd69a: #6fd69a;");
        assert_eq!(
            c.format(Format::Xaml),
            "<SolidColorBrush Color=\"#FF6FD69A\"/>"
        );
        let black = Rgb::new(0, 0, 0);
        assert!((black.contrast(Rgb::new(255, 255, 255)) - 21.0).abs() < 1e-9);
        let i = info(c);
        assert_eq!((i.ramp.len(), i.ramp[4].as_str()), (9, "#6FD69A"));
        assert_eq!(i.formats.len(), 8);
    }

    #[test]
    fn editor_nudges_keep_the_hue() {
        // Fully white has no hue in RGB, but the editor remembers it.
        let white = info_from_hsl(145.0, 0.5, 1.4);
        assert_eq!(white.hex, "#FFFFFF");
        assert_eq!(white.hsl, [145.0, 0.5, 1.0]);
    }

    #[test]
    fn history_is_newest_first_capped_and_saved() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("colors.json");
        let history = History::load(path.clone());
        for i in 0..25u8 {
            history.add(Rgb::new(i, 0, 0));
        }
        history.add(Rgb::new(10, 0, 0));
        let list = History::load(path.clone()).list();
        assert_eq!(list.len(), HISTORY);
        assert_eq!(list[..2], ["#0A0000", "#180000"]);
        assert!(history.clear().is_empty());
        assert!(History::load(path).list().is_empty());
    }
}
