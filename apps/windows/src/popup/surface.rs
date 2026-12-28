//! Render the whole borderless window before it becomes visible.
use std::ptr::{null, null_mut};
use windows_sys::Win32::{
    Foundation::*,
    Graphics::Gdi::*,
    UI::{HiDpi::GetDpiForWindow, WindowsAndMessaging::*},
};
#[cfg(test)]
thread_local! { pub(super) static SUBMITTED: std::cell::Cell<Option<Vec<u32>>> = const { std::cell::Cell::new(None) }; }

// Sample one quadrant and mirror it. Fully covered pixels already contain the
// fill colour. Coordinates are inset from the pixel boundary by half a sample.
pub(super) fn corners(rect: RECT, radius: i32, mut draw: impl FnMut(i32, i32, u32)) {
    let r = radius
        .min((rect.right - rect.left) / 2)
        .min((rect.bottom - rect.top) / 2);
    for y in 0..r {
        for x in 0..r {
            let (dx, dy) = (r - x, r - y);
            if dx * dx + dy * dy <= r * r {
                continue;
            }
            let mut covered = 0u32;
            for sy in 0..8 {
                for sx in 0..8 {
                    let u = dx * 16 - 2 * sx - 1;
                    let v = dy * 16 - 2 * sy - 1;
                    covered += u32::from(u * u + v * v <= r * r * 256);
                }
            }
            let alpha = (covered * 255 + 32) / 64;
            for py in [rect.top + y, rect.bottom - 1 - y] {
                for px in [rect.left + x, rect.right - 1 - x] {
                    draw(px, py, alpha);
                }
            }
        }
    }
}

// GDI ignores the alpha byte of a 32-bit DIB. Clear the non-client frame,
// keep all text opaque and premultiply the RGB components on the arc.
fn mask(pixels: &mut [u32], width: usize, client: RECT, radius: i32) {
    for (y, row) in pixels.chunks_exact_mut(width).enumerate() {
        if !(client.top..client.bottom).contains(&(y as i32)) {
            row.fill(0);
            continue;
        }
        row[..client.left as usize].fill(0);
        row[client.right as usize..].fill(0);
        for p in &mut row[client.left as usize..client.right as usize] {
            *p |= 0xff000000;
        }
    }
    corners(client, radius, |x, y, alpha| {
        let p = &mut pixels[y as usize * width + x as usize];
        let channel = |shift: u32| (((*p >> shift) & 255) * alpha + 127) / 255;
        *p = alpha << 24 | channel(16) << 16 | channel(8) << 8 | channel(0);
    });
}

pub(super) unsafe fn present(window: HWND, selected: usize) -> bool {
    // SAFETY: the temporary top-down bitmap is owned by this call. Flush
    // the GDI batch before accessing its pixels.
    unsafe {
        let mut client = RECT::default();
        if GetClientRect(window, &mut client) == 0 {
            return false;
        }
        let (w, h) = (client.right, client.bottom);
        if !(1..=4096).contains(&w) || !(1..=4096).contains(&h) {
            return false;
        }
        let bitmap = BITMAPINFO {
            bmiHeader: BITMAPINFOHEADER {
                biSize: size_of::<BITMAPINFOHEADER>() as u32,
                biWidth: w,
                biHeight: -h,
                biPlanes: 1,
                biBitCount: 32,
                ..Default::default()
            },
            ..Default::default()
        };
        let mut bits = null_mut();
        let dc = CreateCompatibleDC(null_mut());
        if dc.is_null() {
            return false;
        }
        let dib = CreateDIBSection(dc, &bitmap, DIB_RGB_COLORS, &mut bits, null_mut(), 0);
        if dib.is_null() {
            DeleteDC(dc);
            return false;
        }
        let old = SelectObject(dc, dib);
        let ok = !old.is_null()
            && !bits.is_null()
            && (|| {
                let dpi = GetDpiForWindow(window).max(96) as i32;
                for (i, rect) in super::rows(dpi, w).into_iter().enumerate() {
                    super::draw_row(dc, dpi, super::ITEMS[i].0, rect, selected == i + 1);
                }
                if GdiFlush() == 0 {
                    return false;
                }
                let pixels = std::slice::from_raw_parts_mut(bits.cast::<u32>(), (w * h) as usize);
                let radius = super::px(dpi, 10);
                mask(pixels, w as usize, client, radius);
                let blend = BLENDFUNCTION {
                    BlendOp: AC_SRC_OVER as u8,
                    BlendFlags: 0,
                    SourceConstantAlpha: 255,
                    AlphaFormat: AC_SRC_ALPHA as u8,
                };
                let shown = UpdateLayeredWindow(
                    window,
                    null_mut(),
                    null(),
                    &SIZE { cx: w, cy: h },
                    dc,
                    &POINT::default(),
                    0,
                    &blend,
                    ULW_ALPHA,
                ) != 0;
                #[cfg(test)]
                if shown {
                    SUBMITTED.set(Some(pixels.to_vec()));
                }
                shown
            })();
        SelectObject(dc, old);
        DeleteObject(dib);
        DeleteDC(dc);
        ok
    }
}

#[test]
fn transparent_frame_and_symmetric_premultiplied_corners() {
    for radius in [10, 13, 15, 20] {
        for bg in [0x292929, 0xfafafa] {
            let mut pixels = vec![0xffffff; 142 * 106];
            let client = RECT {
                left: 3,
                top: 3,
                right: 139,
                bottom: 103,
            };
            for row in &mut pixels.as_chunks_mut::<142>().0[3..103] {
                row[3..139].fill(bg);
            }
            mask(&mut pixels, 142, client, radius);
            let mut partial = 0;
            for y in 0..53 {
                for x in 0..71 {
                    let p = pixels[y * 142 + x];
                    assert_eq!(p, pixels[y * 142 + 141 - x]);
                    assert_eq!(p, pixels[(105 - y) * 142 + x]);
                    if x < 3 || y < 3 {
                        assert_eq!(p, 0);
                    } else if x >= 3 + radius as usize || y >= 3 + radius as usize {
                        assert_eq!(p, bg | 0xff000000);
                    }
                    let a = p >> 24;
                    let grey = ((bg & 255) * a + 127) / 255;
                    assert_eq!(p & 0xffffff, grey * 0x010101);
                    partial += i32::from(a > 0 && a < 255);
                }
            }
            assert!(partial >= radius);
        }
    }
}
