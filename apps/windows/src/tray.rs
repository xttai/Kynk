use crate::control::{self, Control};
use std::{
    ptr::{null, null_mut},
    sync::{
        OnceLock,
        atomic::{AtomicIsize, AtomicUsize, Ordering},
    },
};
use tauri::{AppHandle, Manager};
use windows_sys::{
    Win32::{
        Foundation::*,
        System::LibraryLoader::GetModuleHandleW,
        UI::{Shell::*, WindowsAndMessaging::*},
    },
    w,
};

static APP: OnceLock<AppHandle> = OnceLock::new();
static OWNER: AtomicIsize = AtomicIsize::new(0);
static VISIBILITY: AtomicUsize = AtomicUsize::new(0);
const RETRY: usize = 17;
const CALLBACK: u32 = WM_APP + 21;
const CHECK: u32 = WM_APP + 22;
const REMOVE: u32 = WM_APP + 23;
const CLASS: *const u16 = w!("Kynk.Tray");

pub fn activate_existing(background: bool) -> bool {
    // The tray owner exists even when the main window is hidden.
    unsafe {
        let hwnd = FindWindowW(CLASS, w!("Kynk"));
        if hwnd.is_null() {
            return false;
        }
        if !background {
            PostMessageW(hwnd, CALLBACK, 1, WM_LBUTTONUP as isize);
        }
        true
    }
}

fn ready() -> bool {
    let hwnd = OWNER.load(Ordering::Acquire) as HWND;
    let mut accepted = 0;
    !hwnd.is_null()
        && unsafe { SendMessageTimeoutW(hwnd, CHECK, 0, 0, SMTO_ABORTIFHUNG, 350, &mut accepted) }
            != 0
        && accepted != 0
}

pub fn check_startup(app: &AppHandle) {
    let app = app.clone();
    std::thread::spawn(move || {
        // Explorer's notification area may start later than login applications.
        for delay in [100, 300, 600, 1000, 2000, 4000] {
            std::thread::sleep(std::time::Duration::from_millis(delay));
            if VISIBILITY.load(Ordering::Acquire) != 0 || ready() {
                return;
            }
        }
        if VISIBILITY.load(Ordering::Acquire) == 0 {
            app.state::<Control>()
                .notice("通知区域暂时不可用，已打开主窗口。".into());
            show(&app);
        }
    });
}

pub fn show(app: &AppHandle) {
    VISIBILITY.fetch_add(1, Ordering::AcqRel);
    let app = app.clone();
    tauri::async_runtime::spawn(async move {
        static CREATING: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
        if CREATING.swap(true, Ordering::AcqRel) {
            return;
        }
        if app.get_webview_window("main").is_none() && crate::build_window(&app).is_err() {
            app.state::<Control>()
                .notice("打开主窗口失败，请从托盘重试".into());
        }
        if let Some(w) = app.get_webview_window("main") {
            let _ = w.set_skip_taskbar(false);
            let _ = w.show();
            let _ = w.unminimize();
            let _ = w.set_focus();
        }
        CREATING.store(false, Ordering::Release);
    });
}
pub fn refresh_language() {
    if let Some(hwnd) = owner() {
        unsafe {
            PostMessageW(hwnd as HWND, WM_APP + 25, 0, 0);
        }
    }
}
pub fn owner() -> Option<isize> {
    let id = OWNER.load(Ordering::Acquire);
    (id != 0).then_some(id)
}

fn identity(hwnd: HWND) -> NOTIFYICONDATAW {
    NOTIFYICONDATAW {
        cbSize: size_of::<NOTIFYICONDATAW>() as u32,
        hWnd: hwnd,
        uID: 1,
        ..Default::default()
    }
}

unsafe fn install(hwnd: HWND) -> bool {
    // SAFETY: Load a private icon from the same resource as the executable.
    unsafe {
        let mut info = identity(hwnd);
        info.uFlags = NIF_MESSAGE | NIF_ICON | NIF_TIP;
        info.uCallbackMessage = CALLBACK;
        for (slot, c) in info.szTip.iter_mut().zip(
            (if rustinput_input::english() {
                "Kynk · Keyboard and mouse sharing"
            } else {
                "Kynk · 键鼠共享"
            })
            .encode_utf16(),
        ) {
            *slot = c;
        }
        info.hIcon = LoadImageW(
            GetModuleHandleW(null()),
            tauri::utils::platform::WINDOWS_APP_ICON_RESOURCE_ID as usize as *const u16,
            IMAGE_ICON,
            GetSystemMetrics(SM_CXSMICON),
            GetSystemMetrics(SM_CYSMICON),
            0,
        );
        if info.hIcon.is_null() {
            return false;
        }
        let ok =
            Shell_NotifyIconW(NIM_MODIFY, &info) != 0 || Shell_NotifyIconW(NIM_ADD, &info) != 0;
        if !ok {
            eprintln!("Windows tray: {}", std::io::Error::last_os_error());
            SetTimer(hwnd, RETRY, 1500, None);
        } else {
            KillTimer(hwnd, RETRY);
        }
        DestroyIcon(info.hIcon);
        ok
    }
}
unsafe fn menu(hwnd: HWND) -> i32 {
    // SAFETY: temporary popup belongs to this thread until TrackPopupMenu returns.
    unsafe {
        let popup = CreatePopupMenu();
        if popup.is_null() {
            return 0;
        }
        crate::popup::populate(popup);
        let mut point = POINT::default();
        GetCursorPos(&mut point);
        SetForegroundWindow(hwnd);
        let cmd = TrackPopupMenu(
            popup,
            TPM_RETURNCMD | TPM_RIGHTBUTTON,
            point.x,
            point.y,
            0,
            hwnd,
            null(),
        );
        PostMessageW(hwnd, WM_NULL, 0, 0);
        DestroyMenu(popup);
        cmd
    }
}

pub fn action(app: AppHandle, cmd: i32) {
    match cmd {
        1 => show(&app),
        2 => control::launch(app, None),
        4 => quit_app(app),
        _ => {}
    }
}
unsafe extern "system" fn proc(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    // SAFETY: only our message-loop thread handles the native notification window.
    unsafe {
        static RESTART: OnceLock<u32> = OnceLock::new();
        let restart = *RESTART.get_or_init(|| RegisterWindowMessageW(w!("TaskbarCreated")));
        match msg {
            WM_MEASUREITEM | WM_DRAWITEM if wp == 0 && lp != 0 => {
                crate::popup::render(hwnd, msg, lp)
            }
            _ if msg == WM_APP + 24 => {
                if let Some(app) = APP.get() {
                    quit_app(app.clone());
                }
                1
            }
            _ if msg == WM_APP + 25 => {
                install(hwnd);
                0
            }
            CHECK => {
                // A hidden overflow icon is still registered. Do not replace it on each close.
                let id = NOTIFYICONIDENTIFIER {
                    cbSize: size_of::<NOTIFYICONIDENTIFIER>() as u32,
                    hWnd: hwnd,
                    uID: 1,
                    ..Default::default()
                };
                let mut rect = RECT::default();
                (Shell_NotifyIconGetRect(&id, &mut rect) == 0 || install(hwnd)) as isize
            }
            WM_TIMER if wp == RETRY => {
                if APP
                    .get()
                    .is_some_and(|a| !a.state::<Control>().quitting.load(Ordering::Acquire))
                {
                    install(hwnd);
                }
                0
            }
            REMOVE => {
                KillTimer(hwnd, RETRY);
                Shell_NotifyIconW(NIM_DELETE, &identity(hwnd));
                0
            }
            CALLBACK if wp == 1 => {
                let cmd = match lp as u32 {
                    WM_LBUTTONUP => 1,
                    WM_RBUTTONUP => menu(hwnd),
                    _ => 0,
                };
                if cmd != 0
                    && let Some(app) = APP.get()
                {
                    let handle = app.clone();
                    tauri::async_runtime::spawn(async move {
                        action(handle, cmd);
                    });
                }
                0
            }
            WM_DESTROY => {
                Shell_NotifyIconW(NIM_DELETE, &identity(hwnd));
                PostQuitMessage(0);
                0
            }
            _ if msg == restart && restart != 0 => {
                install(hwnd);
                0
            }
            _ => DefWindowProcW(hwnd, msg, wp, lp),
        }
    }
}
pub fn setup(app: &AppHandle) {
    let _ = APP.set(app.clone());
    std::thread::spawn(|| {
        // SAFETY: process-lifetime class and WndProc, private hidden tool window.
        unsafe {
            let instance = GetModuleHandleW(null());
            let class = WNDCLASSW {
                lpfnWndProc: Some(proc),
                hInstance: instance,
                lpszClassName: CLASS,
                ..Default::default()
            };
            if RegisterClassW(&class) == 0 {
                return;
            }
            let hwnd = CreateWindowExW(
                WS_EX_TOOLWINDOW,
                CLASS,
                w!("Kynk"),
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
            if hwnd.is_null() {
                return;
            }
            OWNER.store(hwnd as isize, Ordering::Release);
            install(hwnd);
            let mut msg = MSG::default();
            while GetMessageW(&mut msg, null_mut(), 0, 0) > 0 {
                DispatchMessageW(&msg);
            }
            OWNER.store(0, Ordering::Release);
        }
    });
}
pub fn quit_app(app: AppHandle) {
    let control = app.state::<Control>();
    if control.quitting.swap(true, Ordering::AcqRel) {
        return;
    }
    VISIBILITY.fetch_add(1, Ordering::AcqRel);
    control.stop();
    // Bound shutdown even when the ADB or notification thread is unresponsive.
    std::thread::spawn(move || {
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(4);
        while (app.state::<Control>().busy()
            || app
                .state::<crate::link::Link>()
                .running
                .load(Ordering::Acquire)
            || app.state::<crate::copy_text::CopyState>().running())
            && std::time::Instant::now() < deadline
        {
            std::thread::sleep(std::time::Duration::from_millis(40));
        }
        let hwnd = OWNER.load(Ordering::Acquire) as HWND;
        if !hwnd.is_null() {
            unsafe {
                SendMessageTimeoutW(hwnd, REMOVE, 0, 0, SMTO_ABORTIFHUNG, 500, null_mut());
            }
        }
        app.exit(0);
    });
}
fn unavailable(app: AppHandle, ticket: usize) {
    if VISIBILITY.load(Ordering::Acquire) != ticket {
        return;
    }
    let Some(window) = app.get_webview_window("main") else {
        return;
    };
    let Ok(owner) = window.hwnd() else { return };
    // Never silently turn a request for background operation into a process exit.
    let answer = unsafe {
        MessageBoxW(
            owner.0,
            if rustinput_input::english() {
                w!(
                    "The notification area is unavailable. Quit Kynk? Select No to keep the window open."
                )
            } else {
                w!(
                    "Windows 通知区域暂时不可用，无法隐藏到托盘。是否退出 Kynk？\n选择“否”将保留主窗口。"
                )
            },
            w!("Kynk"),
            MB_YESNO | MB_DEFBUTTON2 | MB_ICONWARNING,
        )
    };
    if answer == IDYES && VISIBILITY.load(Ordering::Acquire) == ticket {
        quit_app(app);
    }
}

pub fn hide(app: &AppHandle) {
    let ticket = VISIBILITY.fetch_add(1, Ordering::AcqRel) + 1;
    let app = app.clone();
    std::thread::spawn(move || {
        for delay in [0, 150, 350, 850, 1500] {
            std::thread::sleep(std::time::Duration::from_millis(delay));
            if VISIBILITY.load(Ordering::Acquire) != ticket
                || app.state::<Control>().quitting.load(Ordering::Acquire)
            {
                return;
            }
            // Keep the UI responsive while Explorer starts or rebuilds its notification area.
            if ready() {
                if let Some(window) = app.get_webview_window("main") {
                    let handle = app.clone();
                    if app
                        .run_on_main_thread(move || {
                            if VISIBILITY.load(Ordering::Acquire) != ticket {
                                return;
                            }
                            if window.hide().is_ok() {
                                let _ = window.set_skip_taskbar(true);
                                // Never destroy the native tray owner, keyboard shortcut or ADB worker.
                                let _ = window.destroy();
                            } else {
                                std::thread::spawn(move || unavailable(handle, ticket));
                            }
                        })
                        .is_err()
                    {
                        unavailable(app, ticket);
                    }
                }
                return;
            }
        }
        unavailable(app, ticket);
    });
}
