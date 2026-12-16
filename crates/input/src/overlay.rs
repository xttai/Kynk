//! Foreground Raw Input host. Only paints on demand, on its own UI thread.
use std::{
    cell::RefCell,
    ptr::{null, null_mut},
};
use windows_sys::{
    Win32::{
        Foundation::*,
        Graphics::{Dwm::*, Gdi::*},
        System::LibraryLoader::GetModuleHandleW,
        UI::{HiDpi::*, WindowsAndMessaging::*},
    },
    w,
};

thread_local! {static CONTENT: RefCell<(String,String)>=RefCell::default();}
static ENGLISH: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
pub fn set_english(value: bool) {
    ENGLISH.store(value, std::sync::atomic::Ordering::Relaxed)
}
pub fn english() -> bool {
    ENGLISH.load(std::sync::atomic::Ordering::Relaxed)
}
static MOTION: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(true);
pub fn set_motion(on: bool) {
    MOTION.store(on, std::sync::atomic::Ordering::Relaxed)
}
thread_local! {static SLIDE:std::cell::Cell<Option<(std::time::Instant,i32,i32,i32)>>=const{std::cell::Cell::new(None)};}
const TIMER: usize = 29;
fn offset(distance: i32, ms: u128) -> i32 {
    let t = 1.0 - (ms.min(210) as f64 / 210.0);
    (distance as f64 * t * t * t).round() as i32
}
#[test]
fn slide_settles() {
    assert_eq!(offset(32, 0), 32);
    assert_eq!(offset(32, 105), 4);
    assert_eq!(offset(32, 230), 0);
}
const CLASS: *const u16 = w!("Kynk.ControlStrip");
fn scale(v: i32, dpi: u32) -> i32 {
    (v * dpi as i32 + 48) / 96
}

unsafe extern "system" fn procedure(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    // SAFETY: the system calls us for the window created on this thread.
    unsafe {
        match msg {
            WM_TIMER if wp == TIMER => {
                SLIDE.with(|state| {
                    if let Some((start, x, y, distance)) = state.get() {
                        let delta = offset(distance, start.elapsed().as_millis());
                        SetWindowPos(
                            hwnd,
                            null_mut(),
                            x,
                            y - delta,
                            0,
                            0,
                            SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE,
                        );
                        if delta == 0 {
                            KillTimer(hwnd, TIMER);
                            state.set(None);
                        }
                    }
                });
                0
            }
            WM_NCDESTROY => {
                SLIDE.with(|s| s.set(None));
                DefWindowProcW(hwnd, msg, wp, lp)
            }
            WM_ERASEBKGND => 1,
            WM_PAINT | WM_PRINTCLIENT => {
                let mut ps = PAINTSTRUCT::default();
                let dc = if msg == WM_PAINT {
                    BeginPaint(hwnd, &mut ps)
                } else {
                    wp as HDC
                };
                if !dc.is_null() {
                    CONTENT.with(|content| {
                        let c = content.borrow();
                        paint(hwnd, dc, &c.0, &c.1);
                    });
                }
                if msg == WM_PAINT {
                    EndPaint(hwnd, &ps);
                }
                0
            }
            _ => DefWindowProcW(hwnd, msg, wp, lp),
        }
    }
}
unsafe fn paint(hwnd: HWND, dc: HDC, name: &str, hint: &str) {
    // SAFETY: DC is valid only for this paint. Restore every selected object.
    unsafe {
        let dpi = GetDpiForWindow(hwnd);
        let px = |n| scale(n, dpi);
        let saved = SaveDC(dc);
        SelectObject(dc, GetStockObject(DC_BRUSH));
        SelectObject(dc, GetStockObject(NULL_PEN));
        SetBkMode(dc, TRANSPARENT as i32);
        let shape = |x, y, r, b, radius, color| {
            SetDCBrushColor(dc, color);
            RoundRect(dc, px(x), px(y), px(r), px(b), px(radius), px(radius));
        };
        let text = |s: &str, x, y, r, b, size, weight, color, center, face| {
            let font = CreateFontW(-px(size), 0, 0, 0, weight, 0, 0, 0, 1, 0, 0, 5, 0, face);
            let old = SelectObject(dc, font);
            SetTextColor(dc, color);
            let mut area = RECT {
                left: px(x),
                top: px(y),
                right: px(r),
                bottom: px(b),
            };
            let wide: Vec<_> = s.encode_utf16().collect();
            DrawTextW(
                dc,
                wide.as_ptr(),
                wide.len() as i32,
                &mut area,
                DT_SINGLELINE
                    | DT_NOPREFIX
                    | DT_END_ELLIPSIS
                    | DT_VCENTER
                    | if center { DT_CENTER } else { DT_LEFT },
            );
            SelectObject(dc, old);
            DeleteObject(font);
        };
        let ui = w!("Microsoft YaHei UI");
        let width = strip_width(hint);
        shape(0, 0, width + 2, 70, 0, 0x252321);
        shape(14, 14, 54, 54, 18, 0x383032);
        text(
            "\u{e8ea}",
            14,
            13,
            54,
            54,
            22,
            400,
            0x78aeff,
            true,
            w!("Segoe Fluent Icons"),
        );
        shape(47, 44, 57, 54, 10, 0x252321);
        shape(48, 45, 56, 53, 8, 0x78d581);
        text(name, 68, 10, 252, 35, 15, 600, 0xfafafa, false, ui);
        text(
            if english() {
                "Controlling Android"
            } else {
                "正在控制 Android"
            },
            68,
            34,
            252,
            57,
            12,
            400,
            0xbcb8b5,
            false,
            ui,
        );
        shape(260, 15, 261, 53, 0, 0x464340);
        shape(276, 10, width - 15, 36, 9, 0x403c39);
        text(
            hint,
            280,
            10,
            width - 19,
            36,
            14,
            600,
            0x91c1ff,
            true,
            w!("Segoe UI"),
        );
        text(
            if english() {
                "Return to PC"
            } else {
                "按下返回电脑"
            },
            276,
            37,
            width - 15,
            58,
            12,
            400,
            0xcecbc8,
            true,
            ui,
        );
        RestoreDC(dc, saved);
    }
}
fn strip_width(hint: &str) -> i32 {
    291 + (hint.len() as i32 * 8 + 12).max(106)
}
pub fn create(origin: POINT, name: &str, hint: &str, preview: bool) -> Result<HWND, &'static str> {
    CONTENT.with(|v| *v.borrow_mut() = (name.into(), hint.into()));
    // SAFETY: class name and callback are static. Caller owns the HWND on this thread.
    unsafe {
        let instance = GetModuleHandleW(null());
        let class = WNDCLASSW {
            lpfnWndProc: Some(procedure),
            hInstance: instance,
            lpszClassName: CLASS,
            ..Default::default()
        };
        if RegisterClassW(&class) == 0 && GetLastError() != ERROR_CLASS_ALREADY_EXISTS {
            return Err("无法注册控制条");
        }
        let mut info = MONITORINFO {
            cbSize: size_of::<MONITORINFO>() as u32,
            ..Default::default()
        };
        if GetMonitorInfoW(
            MonitorFromPoint(origin, MONITOR_DEFAULTTONEAREST),
            &mut info,
        ) == 0
        {
            return Err("无法读取屏幕工作区");
        }
        let work = info.rcWork;
        let hwnd = CreateWindowExW(
            WS_EX_TOPMOST | WS_EX_TOOLWINDOW,
            CLASS,
            if english() {
                w!("Kynk · Controlling")
            } else {
                w!("Kynk · 控制中")
            },
            WS_POPUP,
            work.left,
            work.top,
            1,
            1,
            null_mut(),
            null_mut(),
            instance,
            null(),
        );
        if hwnd.is_null() {
            return Err("无法创建控制条");
        }
        let dpi = GetDpiForWindow(hwnd);
        let width = scale(strip_width(hint), dpi);
        let corner = DWMWCP_ROUND;
        DwmSetWindowAttribute(
            hwnd,
            DWMWA_WINDOW_CORNER_PREFERENCE as u32,
            (&corner as *const i32).cast(),
            4,
        );
        let border = 0x504a46u32;
        DwmSetWindowAttribute(
            hwnd,
            DWMWA_BORDER_COLOR as u32,
            (&border as *const u32).cast(),
            4,
        );
        let x = (work.left + work.right - width) / 2;
        let y = work.top + scale(24, dpi);
        let mut enabled = 0i32;
        let animate = MOTION.load(std::sync::atomic::Ordering::Relaxed)
            && SystemParametersInfoW(
                SPI_GETCLIENTAREAANIMATION,
                0,
                (&mut enabled as *mut i32).cast(),
                0,
            ) != 0
            && enabled != 0
            && SetTimer(hwnd, TIMER, 15, None) != 0;
        let distance = if animate { scale(24, dpi) } else { 0 };
        if animate {
            SLIDE.with(|s| s.set(Some((std::time::Instant::now(), x, y, distance))))
        }
        SetWindowPos(
            hwnd,
            HWND_TOPMOST,
            x,
            y - distance,
            width,
            scale(68, dpi),
            SWP_SHOWWINDOW | if preview { SWP_NOACTIVATE } else { 0 },
        );
        UpdateWindow(hwnd);
        Ok(hwnd)
    }
}

#[test]
#[ignore = "displays the overlay without capturing input"]
fn preview() {
    unsafe {
        let hwnd = create(
            POINT::default(),
            "Android Device",
            "Ctrl + Alt + S",
            true,
        )
        .unwrap();
        let mut msg = MSG::default();
        for _ in 0..120 {
            while PeekMessageW(&mut msg, null_mut(), 0, 0, PM_REMOVE) != 0 {
                DispatchMessageW(&msg);
            }
            std::thread::sleep(std::time::Duration::from_millis(25));
        }
        DestroyWindow(hwnd);
    }
}
