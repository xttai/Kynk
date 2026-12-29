//! Foreground Raw Input host. Only paints on demand, on its own UI thread.
use std::{
    cell::{Cell, RefCell},
    ptr::{null, null_mut},
    time::Instant,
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

struct Content {
    name: String,
    hint: String,
    recovering: bool,
}

pub(crate) fn set_recovering(hwnd: HWND, recovering: bool) {
    CONTENT.with(|slot| {
        if let Some(content) = slot.borrow_mut().as_mut() {
            content.recovering = recovering;
        }
    });
    // SAFETY: called on the capture thread while it owns the live strip.
    unsafe {
        InvalidateRect(hwnd, null(), 0);
    }
}

#[derive(Clone, Copy)]
struct Entrance {
    start: Instant,
    x: i32,
    y: i32,
    distance: i32,
}

// The capture thread owns one strip for its entire lifetime.
thread_local! {
    static CONTENT: RefCell<Option<Content>> = const { RefCell::new(None) };
    static ENTRANCE: Cell<Option<Entrance>> = const { Cell::new(None) };
}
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
const TIMER: usize = 29;
const EXIT_MS: u128 = 180;
fn motion_enabled() -> bool {
    let mut enabled = 0i32;
    MOTION.load(std::sync::atomic::Ordering::Relaxed)
        // SAFETY: SPI_GETCLIENTAREAANIMATION writes a single BOOL.
        && unsafe {
            SystemParametersInfoW(
                SPI_GETCLIENTAREAANIMATION,
                0,
                (&mut enabled as *mut i32).cast(),
                0,
            )
        } != 0
        && enabled != 0
}

fn offset(distance: i32, ms: u128) -> i32 {
    let t = 1.0 - (ms.min(210) as f64 / 210.0);
    (distance as f64 * t * t * t).round() as i32
}

fn exit_offset(distance: i32, ms: u128) -> i32 {
    let t = ms.min(EXIT_MS) as f64 / EXIT_MS as f64;
    (distance as f64 * t * t).round() as i32
}

#[test]
fn exit_moves_up_from_current_position_until_fully_offscreen() {
    // Interrupting entry, a settled strip and a scaled strip below a top taskbar.
    for (top, bottom) in [(0, 68), (0, 92), (-1440, -1254)] {
        let at = |ms| bottom - exit_offset(bottom - top, ms);
        assert_eq!(at(0), bottom);
        assert!(at(EXIT_MS / 2) < bottom && at(EXIT_MS / 2) > top);
        assert!((1..=EXIT_MS).all(|ms| at(ms) <= at(ms - 1)));
        assert_eq!(at(EXIT_MS), top);
        assert_eq!(at(EXIT_MS + 50), top);
    }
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
                if let Some(slide) = ENTRANCE.get() {
                    let delta = offset(slide.distance, slide.start.elapsed().as_millis());
                    if delta == 0 {
                        KillTimer(hwnd, TIMER);
                        ENTRANCE.set(None);
                    }
                    SetWindowPos(
                        hwnd,
                        null_mut(),
                        slide.x,
                        slide.y - delta,
                        0,
                        0,
                        SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE,
                    );
                }
                0
            }
            WM_NCDESTROY => {
                ENTRANCE.set(None);
                CONTENT.with(|c| c.borrow_mut().take());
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
                        if let Some(c) = content.borrow().as_ref() {
                            paint(hwnd, dc, c);
                        }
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
unsafe fn paint(hwnd: HWND, dc: HDC, content: &Content) {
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
        let Content {
            name,
            hint,
            recovering,
        } = content;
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
        text(name, 68, 10, 252, 35, 15, 600, 0xfafafa, false, ui);
        text(
            match (*recovering, english()) {
                (true, true) => "Input paused · Reconnecting…",
                (true, false) => "输入已暂停，正在恢复连接…",
                (false, true) => "Controlling Android",
                (false, false) => "正在控制 Android",
            },
            68,
            34,
            252,
            57,
            12,
            400,
            if *recovering { 0x78aeff } else { 0xbcb8b5 },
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
        let height = scale(68, dpi);
        CONTENT.with(|v| {
            *v.borrow_mut() = Some(Content {
                name: name.into(),
                hint: hint.into(),
                recovering: false,
            })
        });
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
        let mut distance = 0;
        if motion_enabled() && SetTimer(hwnd, TIMER, 15, None) != 0 {
            distance = scale(24, dpi);
            ENTRANCE.set(Some(Entrance {
                start: Instant::now(),
                x,
                y,
                distance,
            }));
        }
        SetWindowPos(
            hwnd,
            HWND_TOPMOST,
            x,
            y - distance,
            width,
            height,
            SWP_SHOWWINDOW | if preview { SWP_NOACTIVATE } else { 0 },
        );
        UpdateWindow(hwnd);
        Ok(hwnd)
    }
}

// The input guard has already released the hook and cursor, and the caller
// has notified the transport. Only the strip's own thread waits for these frames.
pub(super) fn slide_out(hwnd: HWND) {
    // SAFETY: ControlStrip owns this HWND on this thread and drops it on return.
    unsafe {
        KillTimer(hwnd, TIMER);
        ENTRANCE.set(None);
        if !motion_enabled() || IsWindowVisible(hwnd) == 0 {
            return;
        }
        let mut rect = RECT::default();
        let mut info = MONITORINFO {
            cbSize: size_of::<MONITORINFO>() as u32,
            ..Default::default()
        };
        if GetWindowRect(hwnd, &mut rect) == 0
            || GetMonitorInfoW(MonitorFromWindow(hwnd, MONITOR_DEFAULTTONEAREST), &mut info) == 0
        {
            return;
        }
        // Start at the actual position, even if the entry timer was interrupted.
        // Travel past the physical edge, including any taskbar above the work area.
        let top = info.rcMonitor.top;
        let distance = rect.bottom - top;
        let style = GetWindowLongW(hwnd, GWL_EXSTYLE) as u32;
        let passive = WS_EX_NOACTIVATE | WS_EX_LAYERED | WS_EX_TRANSPARENT;
        if distance <= 0
            || SetWindowLongW(hwnd, GWL_EXSTYLE, (style | passive) as i32) == 0
            || SetLayeredWindowAttributes(hwnd, 0, 255, LWA_ALPHA) == 0
        {
            return;
        }
        let width = rect.right - rect.left;
        let height = rect.bottom - rect.top;
        let diameter = scale(16, GetDpiForWindow(hwnd));
        let stacked = GetSystemMetrics(SM_YVIRTUALSCREEN) < top;
        let mut msg = MSG::default();
        let start = Instant::now();
        let mut last = None;
        loop {
            let dy = exit_offset(distance, start.elapsed().as_millis());
            let y = rect.top - dy;
            if last != Some(y) {
                // Keep the original rounded silhouette and don't leak into a
                // second monitor directly above the one being controlled.
                if (last.is_none() || (stacked && y < top))
                    && !clip_strip(hwnd, width, height, diameter, (top - y).max(0))
                {
                    return;
                }
                if SetWindowPos(
                    hwnd,
                    null_mut(),
                    rect.left,
                    y,
                    0,
                    0,
                    SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE,
                ) == 0
                    || dy >= distance
                {
                    return;
                }
                last = Some(y);
            }
            MsgWaitForMultipleObjects(0, null(), 0, 15, QS_ALLINPUT);
            for _ in 0..32 {
                if PeekMessageW(&mut msg, hwnd, 0, 0, PM_REMOVE) == 0 {
                    break;
                }
                if msg.message == WM_QUIT {
                    return;
                }
                DispatchMessageW(&msg);
            }
        }
    }
}

unsafe fn clip_strip(hwnd: HWND, width: i32, height: i32, diameter: i32, hidden: i32) -> bool {
    // SAFETY: Windows takes ownership of the region only on SetWindowRgn success.
    unsafe {
        let region = CreateRoundRectRgn(0, 0, width + 1, height + 1, diameter, diameter);
        if region.is_null() {
            return false;
        }
        if hidden > 0 {
            let visible = CreateRectRgn(0, hidden, width, height);
            if visible.is_null() {
                DeleteObject(region);
                return false;
            }
            let result = CombineRgn(region, region, visible, RGN_AND);
            DeleteObject(visible);
            if result == 0 {
                DeleteObject(region);
                return false;
            }
        }
        if SetWindowRgn(hwnd, region, 1) == 0 {
            DeleteObject(region);
            return false;
        }
        true
    }
}

#[test]
#[ignore = "requires a Windows session with access to create a private, non-visible desktop"]
fn return_on_isolated_desktop() {
    use windows_sys::Win32::{
        System::{StationsAndDesktops::*, Threading::GetCurrentThreadId},
        UI::Input::KeyboardAndMouse::GetActiveWindow,
    };
    // Record native window movements without capturing input or switching desktops.
    thread_local! {
        static POSITIONS: RefCell<Vec<(HWND, i32)>> = const { RefCell::new(Vec::new()) };
    }
    unsafe extern "system" fn observe(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
        unsafe {
            if msg == WM_WINDOWPOSCHANGED {
                let mut rect = RECT::default();
                if GetWindowRect(hwnd, &mut rect) != 0 {
                    POSITIONS.with(|p| p.borrow_mut().push((hwnd, rect.bottom)));
                }
            }
            procedure(hwnd, msg, wp, lp)
        }
    }
    unsafe {
        let original = GetThreadDesktop(GetCurrentThreadId());
        let name: Vec<u16> = format!("KynkOverlayTest-{}\0", std::process::id())
            .encode_utf16()
            .collect();
        let desktop = CreateDesktopW(
            name.as_ptr(),
            null(),
            null(),
            0,
            DESKTOP_CREATEWINDOW | DESKTOP_READOBJECTS | DESKTOP_WRITEOBJECTS,
            null(),
        );
        assert!(!desktop.is_null(), "{}", std::io::Error::last_os_error());
        assert_ne!(SetThreadDesktop(desktop), 0);
        let initial = GetActiveWindow();
        let mut msg = MSG::default();
        for (motion, interrupt) in [(true, false), (true, true), (false, false)] {
            set_motion(motion);
            let hwnd = create(POINT::default(), "Android Device", "Ctrl + Alt + S", true).unwrap();
            while let Some(slide) = ENTRANCE.get() {
                if interrupt {
                    break;
                }
                assert!(slide.start.elapsed().as_secs() < 3);
                MsgWaitForMultipleObjects(0, null(), 0, 20, QS_ALLINPUT);
                while PeekMessageW(&mut msg, null_mut(), 0, 0, PM_REMOVE) != 0 {
                    DispatchMessageW(&msg);
                }
            }
            let mut before = RECT::default();
            let mut info = MONITORINFO {
                cbSize: size_of::<MONITORINFO>() as u32,
                ..Default::default()
            };
            assert_ne!(GetWindowRect(hwnd, &mut before), 0);
            // The old dot straddled the rounded corner. Only the tile and strip
            // backgrounds should be present in that part of the rendered icon.
            let dpi = GetDpiForWindow(hwnd);
            let px = |n| scale(n, dpi);
            let dc = GetDC(hwnd);
            let image = CreateCompatibleDC(dc);
            let bitmap = CreateCompatibleBitmap(dc, px(60), px(60));
            let old = SelectObject(image, bitmap);
            SendMessageW(hwnd, WM_PRINTCLIENT, image as WPARAM, 0);
            let bar = GetPixel(image, px(5), px(34));
            let tile = GetPixel(image, px(18), px(34));
            let clean = (px(45)..px(53))
                .all(|y| (px(48)..px(56)).all(|x| [bar, tile].contains(&GetPixel(image, x, y))));
            SelectObject(image, old);
            DeleteObject(bitmap);
            DeleteDC(image);
            ReleaseDC(hwnd, dc);
            assert_ne!(bar, CLR_INVALID);
            assert_ne!(tile, CLR_INVALID);
            assert_ne!(bar, tile);
            assert!(clean);
            assert_ne!(
                GetMonitorInfoW(MonitorFromWindow(hwnd, MONITOR_DEFAULTTONEAREST), &mut info),
                0
            );
            assert_ne!(
                SetWindowLongPtrW(hwnd, GWLP_WNDPROC, observe as *const () as isize),
                0
            );
            // Destroying the previous case can itself send WM_WINDOWPOSCHANGED.
            POSITIONS.with(|p| p.borrow_mut().clear());
            let animate = motion_enabled();
            let start = Instant::now();
            slide_out(hwnd);
            let positions = POSITIONS.take();
            assert!(ENTRANCE.get().is_none());
            assert_eq!(GetActiveWindow(), initial);
            let mut after = RECT::default();
            assert_ne!(GetWindowRect(hwnd, &mut after), 0);
            assert_eq!(before.left, after.left);
            if animate {
                let passive = WS_EX_LAYERED | WS_EX_TRANSPARENT | WS_EX_NOACTIVATE;
                assert_eq!(GetWindowLongW(hwnd, GWL_EXSTYLE) as u32 & passive, passive);
                assert_eq!(after.bottom, info.rcMonitor.top);
                assert!(
                    positions
                        .iter()
                        .all(|&(window, y)| window == hwnd && y <= before.bottom),
                    "unexpected movement from {}: {positions:?}",
                    before.bottom
                );
                assert!(positions.windows(2).all(|w| w[0].1 >= w[1].1));
                assert!(
                    positions
                        .iter()
                        .any(|&(_, y)| y < before.bottom && y > after.bottom)
                );
            } else {
                assert_eq!(before.bottom, after.bottom);
                assert!(positions.is_empty());
            }
            println!(
                "animate={animate} interrupt={interrupt} distance={} positions={} elapsed={:?}",
                before.bottom - after.bottom,
                positions.len(),
                start.elapsed()
            );
            if !animate {
                // Exercise the upper-monitor clip on single-monitor machines too.
                assert!(clip_strip(hwnd, 400, 68, 16, 30));
                let mut bounds = RECT::default();
                assert_ne!(GetWindowRgnBox(hwnd, &mut bounds), 0);
                assert_eq!((bounds.top, bounds.bottom), (30, 68));
            }
            assert_ne!(DestroyWindow(hwnd), 0);
            assert_eq!(IsWindow(hwnd), 0);
            assert!(CONTENT.with(|c| c.borrow().is_none()));
        }
        set_motion(true);
        assert_ne!(SetThreadDesktop(original), 0);
        assert_ne!(CloseDesktop(desktop), 0);
    }
}

#[test]
#[ignore = "displays the overlay without capturing input"]
fn preview() {
    unsafe {
        let hwnd = create(POINT::default(), "Android Device", "Ctrl + Alt + S", true).unwrap();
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
