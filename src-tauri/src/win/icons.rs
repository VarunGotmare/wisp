//! Extracts app icons through the shell and caches them as PNG files.

use std::path::PathBuf;

/// Icon edge in pixels. Rows show icons at 32 CSS px, so 64 covers 200% DPI.
const ICON_SIZE: i32 = 64;

/// For each `(shell target, cache path)` pair, writes the icon PNG if it is
/// not cached yet. Runs on the calling (background) thread.
pub fn cache_icons(items: impl Iterator<Item = (String, PathBuf)>) {
    #[cfg(windows)]
    let _com = super::ComGuard::new();
    for (target, path) in items {
        if path.exists() {
            continue;
        }
        let Some(png) = extract_png(&target) else {
            continue;
        };
        if let Some(dir) = path.parent() {
            let _ = std::fs::create_dir_all(dir);
        }
        if let Err(e) = std::fs::write(&path, png) {
            log::warn!("could not cache icon for {target}: {e}");
        }
    }
}

#[cfg(windows)]
fn extract_png(target: &str) -> Option<Vec<u8>> {
    use windows::core::HSTRING;
    use windows::Win32::Foundation::SIZE;
    use windows::Win32::Graphics::Gdi::DeleteObject;
    use windows::Win32::UI::Shell::{
        IShellItemImageFactory, SHCreateItemFromParsingName, SIIGBF_BIGGERSIZEOK, SIIGBF_ICONONLY,
    };

    unsafe {
        let factory: IShellItemImageFactory =
            SHCreateItemFromParsingName(&HSTRING::from(target), None).ok()?;
        let bitmap = factory
            .GetImage(
                SIZE {
                    cx: ICON_SIZE,
                    cy: ICON_SIZE,
                },
                SIIGBF_ICONONLY | SIIGBF_BIGGERSIZEOK,
            )
            .ok()?;
        let pixels = bitmap_rgba(bitmap);
        let _ = DeleteObject(bitmap.into());
        let (w, h, rgba) = pixels?;
        encode_png(w, h, &rgba)
    }
}

#[cfg(not(windows))]
fn extract_png(_target: &str) -> Option<Vec<u8>> {
    None
}

/// Reads a 32-bit HBITMAP as straight-alpha RGBA.
#[cfg(windows)]
unsafe fn bitmap_rgba(
    bitmap: windows::Win32::Graphics::Gdi::HBITMAP,
) -> Option<(u32, u32, Vec<u8>)> {
    use windows::Win32::Graphics::Gdi::{
        GetDC, GetDIBits, GetObjectW, ReleaseDC, BITMAP, BITMAPINFO, BITMAPINFOHEADER, BI_RGB,
        DIB_RGB_COLORS,
    };

    let mut bm = BITMAP::default();
    let got = GetObjectW(
        bitmap.into(),
        std::mem::size_of::<BITMAP>() as i32,
        Some(&mut bm as *mut BITMAP as *mut _),
    );
    if got == 0 || bm.bmWidth <= 0 || bm.bmHeight <= 0 {
        return None;
    }
    let (w, h) = (bm.bmWidth, bm.bmHeight);
    let mut info = BITMAPINFO {
        bmiHeader: BITMAPINFOHEADER {
            biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32,
            biWidth: w,
            biHeight: -h, // negative = top-down rows
            biPlanes: 1,
            biBitCount: 32,
            biCompression: BI_RGB.0,
            ..Default::default()
        },
        ..Default::default()
    };
    let mut buf = vec![0u8; (w * h * 4) as usize];
    let hdc = GetDC(None);
    let lines = GetDIBits(
        hdc,
        bitmap,
        0,
        h as u32,
        Some(buf.as_mut_ptr() as *mut _),
        &mut info,
        DIB_RGB_COLORS,
    );
    ReleaseDC(None, hdc);
    if lines == 0 {
        return None;
    }
    bgra_to_rgba(&mut buf);
    Some((w as u32, h as u32, buf))
}

/// Converts premultiplied-or-straight BGRA to straight RGBA in place.
pub fn bgra_to_rgba(buf: &mut [u8]) {
    let any_alpha = buf.chunks_exact(4).any(|p| p[3] != 0);
    // If every colour channel is <= its alpha, the data is premultiplied.
    let premultiplied = any_alpha
        && buf
            .chunks_exact(4)
            .all(|p| p[0] <= p[3] && p[1] <= p[3] && p[2] <= p[3]);
    for p in buf.chunks_exact_mut(4) {
        p.swap(0, 2);
        if !any_alpha {
            p[3] = 255; // 24-bit icon with no alpha channel
        } else if premultiplied && p[3] > 0 && p[3] < 255 {
            let a = p[3] as u32;
            for c in &mut p[..3] {
                *c = ((*c as u32 * 255 + a / 2) / a).min(255) as u8;
            }
        }
    }
}

fn encode_png(w: u32, h: u32, rgba: &[u8]) -> Option<Vec<u8>> {
    let mut out = Vec::new();
    {
        let mut enc = png::Encoder::new(&mut out, w, h);
        enc.set_color(png::ColorType::Rgba);
        enc.set_depth(png::BitDepth::Eight);
        let mut writer = enc.write_header().ok()?;
        writer.write_image_data(rgba).ok()?;
    }
    Some(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn swaps_channels_and_fills_missing_alpha() {
        let mut px = vec![1, 2, 3, 0, 4, 5, 6, 0];
        bgra_to_rgba(&mut px);
        assert_eq!(px, [3, 2, 1, 255, 6, 5, 4, 255]);
    }

    #[test]
    fn unpremultiplies() {
        // Half-transparent pure blue, premultiplied: B=128, A=128.
        let mut px = vec![128, 0, 0, 128];
        bgra_to_rgba(&mut px);
        assert_eq!(px, [0, 0, 255, 128]);
    }

    #[test]
    fn encodes_png() {
        let png = encode_png(1, 1, &[255, 0, 0, 255]).unwrap();
        assert_eq!(&png[1..4], b"PNG");
    }
}
