//! Borderless per-pixel tray menu. Use the native menu for accessibility or on failure.
mod surface;

use std::ptr::{null, null_mut};
use std::sync::atomic::{AtomicBool, Ordering::Relaxed};
use windows_sys::{
    Win32::{
        Foundation::*,
        Graphics::Gdi::*,
        System::LibraryLoader::GetModuleHandleW,
        UI::{
            Accessibility::{HCF_HIGHCONTRASTON, HIGHCONTRASTW},
            Controls::WM_MOUSELEAVE,
            HiDpi::GetDpiForWindow,
            Input::KeyboardAndMouse::*,
            WindowsAndMessaging::*,
        },
    },
    w,
};

static DARK: AtomicBool = AtomicBool::new(false);
pub fn set_dark(dark: bool) {
    DARK.store(dark, Relaxed)
}
const ITEMS: [(u32, &str, &str); 3] = [
    (1, "显示 Kynk", "\u{e8a7}"),
    (2, "控制设备", "\u{e8ea}"),
    (4, "退出软件", "\u{e7e8}"),
];

fn localized(id: u32, zh: &'static str) -> &'static str {
    if !rustinput_input::english() {
        return zh;
    }
    match id {
        1 => "Show Kynk",
        2 => "Control device",
        4 => "Quit Kynk",
        _ => zh,
    }
}

pub const COMMAND: u32 = WM_APP + 26;
const CLASS: *const u16 = w!("Kynk.TrayMenu");

pub unsafe fn populate(menu: HMENU) {
    // SAFETY: Windows copies the strings into the caller's native fallback.
    unsafe {
        for (id, label, _) in ITEMS {
            let wide: Vec<_> = localized(id, label).encode_utf16().chain([0]).collect();
            AppendMenuW(menu, MF_STRING, id as usize, wide.as_ptr());
        }
    }
}

fn px(dpi: i32, value: i32) -> i32 {
    (value * dpi + 48) / 96
}

// One set of bounds for hit testing and painting, including fractional DPI.
fn rows(dpi: i32, width: i32) -> [RECT; 3] {
    [(0, 36), (36, 70), (70, 110)].map(|(top, bottom)| RECT {
        left: 0,
        top: px(dpi, top),
        right: width,
        bottom: px(dpi, bottom),
    })
}

pub unsafe fn show(owner: HWND, point: POINT) -> bool {
    // SAFETY: the tray thread owns both windows and the message pump.
    unsafe {
        let mut hc = HIGHCONTRASTW {
            cbSize: size_of::<HIGHCONTRASTW>() as u32,
            ..Default::default()
        };
        let mut reader = 0i32;
        if SystemParametersInfoW(
            SPI_GETHIGHCONTRAST,
            hc.cbSize,
            (&mut hc as *mut HIGHCONTRASTW).cast(),
            0,
        ) == 0
            || hc.dwFlags & HCF_HIGHCONTRASTON != 0
            || SystemParametersInfoW(SPI_GETSCREENREADER, 0, (&mut reader as *mut i32).cast(), 0)
                == 0
            || reader != 0
        {
            return false;
        }
        let Some(window) = create(owner, point) else {
            return false;
        };
        ShowWindow(window, SW_SHOW);
        SetForegroundWindow(window);
        SetFocus(window);
        if GetFocus() != window {
            DestroyWindow(window);
            return false;
        }
        true
    }
}

unsafe fn create(owner: HWND, point: POINT) -> Option<HWND> {
    // No system menu window, non-client frame, class shadow or background brush.
    unsafe {
        let instance = GetModuleHandleW(null());
        let class = WNDCLASSW {
            lpfnWndProc: Some(menu_proc),
            hInstance: instance,
            lpszClassName: CLASS,
            hCursor: LoadCursorW(null_mut(), IDC_ARROW),
            ..Default::default()
        };
        if RegisterClassW(&class) == 0 && GetLastError() != ERROR_CLASS_ALREADY_EXISTS {
            return None;
        }
        let mut monitor = MONITORINFO {
            cbSize: size_of::<MONITORINFO>() as u32,
            ..Default::default()
        };
        if GetMonitorInfoW(
            MonitorFromPoint(point, MONITOR_DEFAULTTONEAREST),
            &mut monitor,
        ) == 0
        {
            return None;
        }
        let window = CreateWindowExW(
            WS_EX_LAYERED | WS_EX_TOOLWINDOW | WS_EX_TOPMOST,
            CLASS,
            w!("Kynk"),
            WS_POPUP,
            point.x,
            point.y,
            1,
            1,
            owner,
            null_mut(),
            instance,
            null(),
        );
        if window.is_null() {
            return None;
        }
        let dpi = GetDpiForWindow(window).max(96) as i32;
        let width = px(dpi, if rustinput_input::english() { 164 } else { 138 });
        let height = px(dpi, 110);
        let work = monitor.rcWork;
        let fit = |at: i32, size: i32, start: i32, end: i32| {
            let pos = if at + size > end { at - size } else { at };
            pos.min(end - size).max(start)
        };
        let x = fit(point.x, width, work.left, work.right);
        let y = fit(point.y, height, work.top, work.bottom);
        if SetWindowPos(window, HWND_TOPMOST, x, y, width, height, SWP_NOACTIVATE) == 0
            || !surface::present(window, 0)
        {
            DestroyWindow(window);
            return None;
        }
        Some(window)
    }
}

unsafe extern "system" fn menu_proc(window: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    // GWLP_USERDATA is a one-based row number. Zero means no selection.
    unsafe {
        let selected = GetWindowLongPtrW(window, GWLP_USERDATA) as usize;
        let mut next = selected;
        let mut choose = false;
        match msg {
            WM_MOUSEMOVE | WM_LBUTTONUP | WM_RBUTTONUP => {
                let mut client = RECT::default();
                GetClientRect(window, &mut client);
                let point = POINT {
                    x: lp as i16 as i32,
                    y: (lp >> 16) as i16 as i32,
                };
                let dpi = GetDpiForWindow(window).max(96) as i32;
                next = rows(dpi, client.right)
                    .iter()
                    .position(|r| PtInRect(r, point) != 0)
                    .map_or(0, |i| i + 1);
                choose = msg != WM_MOUSEMOVE;
                if !choose {
                    TrackMouseEvent(&mut TRACKMOUSEEVENT {
                        cbSize: size_of::<TRACKMOUSEEVENT>() as u32,
                        dwFlags: TME_LEAVE,
                        hwndTrack: window,
                        dwHoverTime: 0,
                    });
                }
            }
            WM_MOUSELEAVE => next = 0,
            WM_KEYDOWN => match wp as u16 {
                VK_DOWN => next = selected % ITEMS.len() + 1,
                VK_UP => {
                    next = if selected <= 1 {
                        ITEMS.len()
                    } else {
                        selected - 1
                    }
                }
                VK_HOME => next = 1,
                VK_END => next = ITEMS.len(),
                VK_RETURN | VK_SPACE => choose = true,
                VK_ESCAPE | VK_TAB => {
                    DestroyWindow(window);
                    return 0;
                }
                _ => return DefWindowProcW(window, msg, wp, lp),
            },
            WM_CANCELMODE | WM_KILLFOCUS => {
                // Do not destroy the window mid-focus change.
                PostMessageW(window, WM_CLOSE, 0, 0);
                return 0;
            }
            _ => return DefWindowProcW(window, msg, wp, lp),
        }
        if choose {
            if let Some(&(id, _, _)) = ITEMS.get(next.wrapping_sub(1)) {
                PostMessageW(GetWindow(window, GW_OWNER), COMMAND, id as WPARAM, 0);
                DestroyWindow(window);
            }
        } else if next != selected {
            if surface::present(window, next) {
                SetWindowLongPtrW(window, GWLP_USERDATA, next as isize);
            } else {
                DestroyWindow(window);
            }
        }
        0
    }
}

unsafe fn draw_row(dc: HDC, dpi: i32, id: u32, rect: RECT, selected: bool) {
    unsafe {
        let px = |v| px(dpi, v);
        let Some(&(_, label, icon)) = ITEMS.iter().find(|v| v.0 == id) else {
            return;
        };
        let saved = SaveDC(dc);
        let mut r = rect;
        let (bg, hover, fg, line) = if DARK.load(Relaxed) {
            (0x292929, 0x414141, 0xf6f6f6, 0x494949)
        } else {
            (0xfafafa, 0xeaeaea, 0x202020, 0xdedede)
        };
        let brush = GetStockObject(DC_BRUSH);
        SelectObject(dc, brush);
        SelectObject(dc, GetStockObject(NULL_PEN));
        SetDCBrushColor(dc, bg);
        FillRect(dc, &r, brush);
        if id == 4 {
            SetDCBrushColor(dc, line);
            Rectangle(
                dc,
                r.left + px(12),
                r.top + px(2),
                r.right - px(12),
                r.top + px(2) + 1,
            );
            r.top += px(4)
        }
        if selected {
            SetDCBrushColor(dc, hover);
            let mut highlight = r;
            InflateRect(&mut highlight, -px(5), -px(2));
            FillRect(dc, &highlight, brush);
            // Both fill colours are neutral greys. Blend the edge into the
            // row before drawing the icon and label, preserving sharp text.
            surface::corners(highlight, px(7), |x, y, alpha| {
                let grey = ((hover & 255) * alpha + (bg & 255) * (255 - alpha) + 127) / 255;
                SetPixelV(dc, x, y, grey * 0x010101);
            });
        }
        SetBkMode(dc, TRANSPARENT as i32);
        for (text, face, left, size) in [
            (icon, w!("Segoe Fluent Icons"), 13, 14),
            (localized(id, label), w!("Microsoft YaHei UI"), 37, 13),
        ] {
            let font = CreateFontW(-px(size), 0, 0, 0, 400, 0, 0, 0, 1, 0, 0, 5, 0, face);
            let old = SelectObject(dc, font);
            SetTextColor(
                dc,
                if left == 13 && id == 4 {
                    if DARK.load(Relaxed) {
                        0x9999ff
                    } else {
                        0x2525ad
                    }
                } else {
                    fg
                },
            );
            let mut area = RECT {
                left: r.left + px(left),
                ..r
            };
            let wide: Vec<_> = text.encode_utf16().collect();
            DrawTextW(
                dc,
                wide.as_ptr(),
                wide.len() as i32,
                &mut area,
                DT_SINGLELINE | DT_VCENTER | DT_NOPREFIX,
            );
            SelectObject(dc, old);
            DeleteObject(font);
        }
        RestoreDC(dc, saved);
    }
}

#[test]
#[ignore = "tests the tray menu on a private, non-visible Windows desktop"]
fn frame_on_isolated_desktop() {
    use windows_sys::Win32::System::{StationsAndDesktops::*, Threading::GetCurrentThreadId};
    use windows_sys::Win32::UI::HiDpi::{
        DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2, SetThreadDpiAwarenessContext,
    };

    unsafe {
        let original = GetThreadDesktop(GetCurrentThreadId());
        let name: Vec<_> = format!("KynkMenuTest-{}\0", std::process::id())
            .encode_utf16()
            .collect();
        let desktop = CreateDesktopW(
            name.as_ptr(),
            null(),
            null(),
            0,
            DESKTOP_CREATEWINDOW | DESKTOP_CREATEMENU | DESKTOP_READOBJECTS | DESKTOP_WRITEOBJECTS,
            null(),
        );
        assert!(!desktop.is_null(), "{}", std::io::Error::last_os_error());
        assert_ne!(SetThreadDesktop(desktop), 0);
        let old_dpi = SetThreadDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
        let instance = GetModuleHandleW(null());
        let class = WNDCLASSW {
            lpfnWndProc: Some(DefWindowProcW),
            hInstance: instance,
            lpszClassName: name.as_ptr(),
            ..Default::default()
        };
        assert_ne!(RegisterClassW(&class), 0);
        let owner = CreateWindowExW(
            WS_EX_TOOLWINDOW,
            name.as_ptr(),
            null(),
            WS_POPUP,
            0,
            0,
            0,
            0,
            null_mut(),
            null_mut(),
            instance,
            null(),
        );
        assert!(!owner.is_null());
        let old_dark = DARK.load(Relaxed);
        let right = GetSystemMetrics(SM_CXSCREEN) - 40;
        let bottom = GetSystemMetrics(SM_CYSCREEN) - 10;

        for (dark, x, y) in [(false, 100, 100), (true, right, bottom)] {
            set_dark(dark);
            let point = POINT { x, y };
            let window = create(owner, point).unwrap();
            let style = GetWindowLongW(window, GWL_STYLE) as u32;
            let ext = GetWindowLongW(window, GWL_EXSTYLE) as u32;
            assert_eq!(style & (WS_CAPTION | WS_THICKFRAME | WS_BORDER), 0);
            assert_eq!(
                ext & (WS_EX_CLIENTEDGE | WS_EX_WINDOWEDGE | WS_EX_STATICEDGE | WS_EX_LAYERED),
                WS_EX_LAYERED
            );
            assert_eq!(GetClassLongW(window, GCL_STYLE) & CS_DROPSHADOW, 0);
            let mut rect = RECT::default();
            assert_ne!(GetClientRect(window, &mut rect), 0);
            let (w, h) = (rect.right as usize, rect.bottom as usize);
            let bg = if dark { 0xff292929 } else { 0xfffafafa };
            let hover = if dark { 0xff414141 } else { 0xffeaeaea };
            for selected in 0..=2 {
                if selected > 0 {
                    SendMessageW(window, WM_KEYDOWN, VK_DOWN as usize, 0);
                }
                let pixels = surface::SUBMITTED.take().unwrap();
                assert_eq!(pixels.len(), w * h);
                for i in [0, w - 1, (h - 1) * w, h * w - 1] {
                    assert_eq!(pixels[i], 0);
                }
                for i in [w / 2, (h - 1) * w + w / 2, (h / 2) * w, (h / 2 + 1) * w - 1] {
                    assert_eq!(pixels[i], bg);
                }
                assert!(
                    pixels
                        .iter()
                        .filter(|p| (1..255).contains(&(*p >> 24)))
                        .count()
                        >= 40
                );
                for row in 1..=2 {
                    assert_eq!(
                        pixels[(h * (row * 2 - 1) / 6) * w + w * 93 / 100],
                        if selected == row { hover } else { bg }
                    );
                }
            }
            SendMessageW(window, WM_KEYDOWN, VK_RETURN as usize, 0);
            assert_eq!(IsWindow(window), 0);
            let mut msg = MSG::default();
            assert_ne!(
                PeekMessageW(&mut msg, owner, COMMAND, COMMAND, PM_REMOVE),
                0
            );
            assert_eq!(msg.wParam, 2);

            let window = create(owner, point).unwrap();
            let pos = (((h / 6) << 16) + w / 2) as isize;
            SendMessageW(window, WM_MOUSEMOVE, 0, pos);
            assert_eq!(GetWindowLongPtrW(window, GWLP_USERDATA), 1);
            SendMessageW(window, WM_LBUTTONUP, 0, pos);
            assert_ne!(
                PeekMessageW(&mut msg, owner, COMMAND, COMMAND, PM_REMOVE),
                0
            );
            assert_eq!(msg.wParam, 1);
            for key in [true, false] {
                let window = create(owner, point).unwrap();
                if key {
                    SendMessageW(window, WM_KEYDOWN, VK_ESCAPE as usize, 0);
                } else {
                    SendMessageW(window, WM_KILLFOCUS, 0, 0);
                    assert_ne!(
                        PeekMessageW(&mut msg, window, WM_CLOSE, WM_CLOSE, PM_REMOVE),
                        0
                    );
                    DispatchMessageW(&msg);
                }
                assert_eq!(IsWindow(window), 0);
                assert_eq!(
                    PeekMessageW(&mut msg, owner, COMMAND, COMMAND, PM_REMOVE),
                    0
                );
            }
        }
        set_dark(old_dark);
        DestroyWindow(owner);
        UnregisterClassW(name.as_ptr(), instance);
        SetThreadDpiAwarenessContext(old_dpi);
        assert_ne!(SetThreadDesktop(original), 0);
        CloseDesktop(desktop);
    }
}
