//! Keep native keyboard navigation and dismissal, draw only the three menu rows.
use std::sync::atomic::{AtomicBool, Ordering::Relaxed};
use windows_sys::{
    Win32::{
        Foundation::*,
        Graphics::Gdi::*,
        UI::{
            Accessibility::{HCF_HIGHCONTRASTON, HIGHCONTRASTW},
            Controls::*,
            HiDpi::GetDpiForWindow,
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
pub unsafe fn populate(menu: HMENU) {
    // SAFETY: item strings are copied into the live native menu.
    unsafe {
        let mut hc = HIGHCONTRASTW {
            cbSize: size_of::<HIGHCONTRASTW>() as u32,
            ..Default::default()
        };
        let custom = SystemParametersInfoW(
            SPI_GETHIGHCONTRAST,
            hc.cbSize,
            (&mut hc as *mut HIGHCONTRASTW).cast(),
            0,
        ) != 0
            && hc.dwFlags & HCF_HIGHCONTRASTON == 0;
        for (id, label, _) in ITEMS {
            let wide: Vec<_> = localized(id, label).encode_utf16().chain([0]).collect();
            AppendMenuW(menu, MF_STRING, id as usize, wide.as_ptr());
            if custom {
                let item = MENUITEMINFOW {
                    cbSize: size_of::<MENUITEMINFOW>() as u32,
                    fMask: MIIM_FTYPE,
                    fType: MFT_OWNERDRAW,
                    ..Default::default()
                };
                SetMenuItemInfoW(menu, id, 0, &item);
            }
        }
    }
}
// Clip only the transient menu owned by our tray thread. Windows takes
// ownership of the region on success. Leave high contrast menus untouched.
unsafe extern "system" fn round_menu(window: HWND, _: LPARAM) -> i32 {
    unsafe {
        let mut class = [0u16; 16];
        let len = GetClassNameW(window, class.as_mut_ptr(), class.len() as i32);
        if !class[..len as usize]
            .iter()
            .copied()
            .eq("#32768".encode_utf16())
        {
            return 1;
        }
        let mut rect = RECT::default();
        if GetWindowRect(window, &mut rect) == 0 {
            return 1;
        }
        let (width, height) = (rect.right - rect.left, rect.bottom - rect.top);
        if width < 32 || height < 32 {
            return 1;
        }
        let diameter = (20 * GetDpiForWindow(window).max(96) as i32 + 48) / 96;
        let clip = CreateRoundRectRgn(0, 0, width + 1, height + 1, diameter, diameter);
        if !clip.is_null() {
            let old = CreateRectRgn(0, 0, 0, 0);
            let same = !old.is_null() && GetWindowRgn(window, old) != 0 && EqualRgn(old, clip) != 0;
            if !old.is_null() {
                DeleteObject(old);
            }
            if same || SetWindowRgn(window, clip, 1) == 0 {
                DeleteObject(clip);
            }
        }
        0
    }
}

pub unsafe fn render(hwnd: HWND, msg: u32, lp: LPARAM) -> LRESULT {
    // SAFETY: called only for system measure/draw notifications for the popup.
    unsafe {
        let dpi = GetDpiForWindow(hwnd).max(96) as i32;
        let px = |v: i32| (v * dpi + 48) / 96;
        if msg == WM_MEASUREITEM {
            let m = &mut *(lp as *mut MEASUREITEMSTRUCT);
            m.itemWidth = px(if rustinput_input::english() { 144 } else { 122 }) as u32;
            m.itemHeight = px(if m.itemID == 4 { 36 } else { 32 }) as u32;
            return 1;
        }
        let item = &*(lp as *const DRAWITEMSTRUCT);
        if item.itemID == 1 && item.itemAction & ODA_DRAWENTIRE != 0 {
            EnumThreadWindows(
                GetWindowThreadProcessId(hwnd, std::ptr::null_mut()),
                Some(round_menu),
                0,
            );
        }
        let Some(&(_, label, icon)) = ITEMS.iter().find(|v| v.0 == item.itemID) else {
            return 0;
        };
        let dc = item.hDC;
        let saved = SaveDC(dc);
        let mut r = item.rcItem;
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
        if item.itemID == 4 {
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
        if item.itemState & ODS_SELECTED != 0 {
            SetDCBrushColor(dc, hover);
            RoundRect(
                dc,
                r.left + px(5),
                r.top + px(2),
                r.right - px(5),
                r.bottom - px(2),
                px(14),
                px(14),
            );
        }
        SetBkMode(dc, TRANSPARENT as i32);
        for (text, face, left, size) in [
            (icon, w!("Segoe Fluent Icons"), 13, 14),
            (
                localized(item.itemID, label),
                w!("Microsoft YaHei UI"),
                37,
                13,
            ),
        ] {
            let font = CreateFontW(-px(size), 0, 0, 0, 400, 0, 0, 0, 1, 0, 0, 5, 0, face);
            let old = SelectObject(dc, font);
            SetTextColor(
                dc,
                if left == 13 && item.itemID == 4 {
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
        1
    }
}
