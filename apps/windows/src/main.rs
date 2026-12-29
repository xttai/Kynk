#![windows_subsystem = "windows"]
mod adb_service;
mod audio;
mod control;
mod copy_text;
mod popup;
mod updates;

#[tauri::command]
fn open_project() -> Result<(), &'static str> {
    open_github(windows_sys::w!("https://github.com/xttai/Kynk"))
}

#[tauri::command]
fn open_releases() -> Result<(), &'static str> {
    open_github(windows_sys::w!(
        "https://github.com/xttai/Kynk/releases/latest"
    ))
}

fn open_github(url: *const u16) -> Result<(), &'static str> {
    use std::ptr::{null, null_mut};
    use windows_sys::{
        Win32::UI::{Shell::ShellExecuteW, WindowsAndMessaging::SW_SHOWNORMAL},
        w,
    };
    // Both callers supply constant GitHub URLs. No command or URL comes from the webview.
    let result =
        unsafe { ShellExecuteW(null_mut(), w!("open"), url, null(), null(), SW_SHOWNORMAL) };
    if result as isize <= 32 {
        return Err("无法打开默认浏览器，请检查 Windows 默认应用设置。");
    }
    Ok(())
}

fn english_for_langid(id: u16) -> bool {
    // PRIMARYLANGID strips the regional sublanguage.
    id & 0x03ff != 4
}
fn system_english() -> bool {
    english_for_langid(unsafe { windows_sys::Win32::Globalization::GetUserDefaultUILanguage() })
}
#[test]
fn display_language_fallback() {
    for id in [0x0804, 0x0404, 0x0c04, 0x7c04] {
        assert!(!english_for_langid(id));
    }
    for id in [0x0409, 0x0809, 0x040c, 0x0411] {
        assert!(english_for_langid(id));
    }
}
#[tauri::command]
fn language(
    state: tauri::State<Preferences>,
    change: Option<String>,
) -> Result<(&'static str, bool), String> {
    let update = match change.as_deref() {
        None => None,
        Some("system") => Some(None),
        Some("zh-CN") => Some(Some(false)),
        Some("en") => Some(Some(true)),
        _ => return Err("Unsupported language".into()),
    };
    let preference = state.language(update).map_err(|e| e.to_string())?;
    let english = preference.unwrap_or_else(system_english);
    if english != rustinput_input::english() {
        rustinput_input::set_english(english);
        tray::refresh_language();
    }
    Ok((
        match preference {
            None => "system",
            Some(true) => "en",
            Some(false) => "zh-CN",
        },
        english,
    ))
}

#[tauri::command]
fn close_to_tray(state: tauri::State<Preferences>, change: Option<bool>) -> Result<bool, String> {
    state.close_to_tray(change).map_err(|e| e.to_string())
}

#[tauri::command]
fn windows_accent() -> String {
    use windows_sys::{
        Win32::{Graphics::Dwm::*, System::Registry::*},
        w,
    };
    let mut color = 0u32;
    let mut size = 4;
    // Explorer stores AccentColor as ABGR, DWM returns ARGB.
    unsafe {
        if RegGetValueW(
            HKEY_CURRENT_USER,
            w!("Software\\Microsoft\\Windows\\DWM"),
            w!("AccentColor"),
            RRF_RT_REG_DWORD,
            std::ptr::null_mut(),
            (&mut color as *mut u32).cast(),
            &mut size,
        ) == 0
        {
            return format!(
                "#{:02x}{:02x}{:02x}",
                color & 255,
                (color >> 8) & 255,
                (color >> 16) & 255
            );
        }
        let mut opaque = 0;
        if DwmGetColorizationColor(&mut color, &mut opaque) >= 0 {
            return format!("#{:06x}", color & 0xffffff);
        }
    }
    "#e45301".to_owned()
}
mod hotkeys;
mod link;
mod restore;
mod startup;
mod tray;
mod wireless;
use rustinput_core::{
    Preferences,
    monitor::{Monitor, Snapshot},
};
#[tauri::command]
fn caption(window: tauri::WebviewWindow, dark: bool, motion: bool) -> Result<(), String> {
    popup::set_dark(dark);
    rustinput_input::set_motion(motion);
    use windows_sys::Win32::Graphics::Dwm::*;
    let hwnd = window.hwnd().map_err(|e| e.to_string())?.0;
    let (bg, fg) = if dark {
        (0x202020u32, 0xfafafa)
    } else {
        (0xf3f3f3, 0x1b1b1b)
    };
    for (attr, value) in [
        (DWMWA_USE_IMMERSIVE_DARK_MODE, u32::from(dark)),
        (DWMWA_CAPTION_COLOR, bg),
        (DWMWA_TEXT_COLOR, fg),
    ] {
        // SAFETY: each attribute takes one DWORD copied during this call.
        let hr =
            unsafe { DwmSetWindowAttribute(hwnd, attr as u32, (&value as *const u32).cast(), 4) };
        if hr < 0 {
            return Err(format!("标题栏颜色设置失败 {hr:x}"));
        }
    }
    Ok(())
}

#[tauri::command]
fn adb_status(state: tauri::State<Monitor>) -> Snapshot {
    state.snapshot()
}

#[derive(serde::Serialize)]
struct RuntimeStatus {
    adb: Snapshot,
    control: control::ControlStatus,
    audio: audio::Phase,
    audio_to_android: bool,
    audio_mute_warning: bool,
    copy: u8,
    restore: (String, String, String),
    input: (rustinput_core::InputOptions, bool),
}

// One WebView round trip and one device snapshot per refresh. Read the
// one-shot control notice only after all fallible state reads succeed.
#[tauri::command]
fn runtime_status(app: tauri::AppHandle) -> Result<RuntimeStatus, String> {
    let adb = app.state::<Monitor>().snapshot();
    let link = app.state::<link::Link>();
    let prepared = adb
        .selected
        .as_deref()
        .is_some_and(|key| link.sender(key).is_some());
    let prefs = app.state::<Preferences>();
    let options = prefs.input_options(None).map_err(|err| err.to_string())?;
    let audio_state = app.state::<audio::AudioState>();
    let (audio, audio_to_android) = audio_state.snapshot();
    Ok(RuntimeStatus {
        adb,
        control: control::control_status(app.state(), link),
        audio,
        audio_to_android,
        audio_mute_warning: audio_state.mute_warning(),
        copy: app.state::<copy_text::CopyState>().status(),
        restore: restore::restore_status(app.state(), prefs),
        input: (options, prepared),
    })
}

#[tauri::command]
fn adb_refresh(state: tauri::State<Monitor>) {
    state.refresh()
}
#[tauri::command]
async fn adb_select(
    app: tauri::AppHandle,
    state: tauri::State<'_, Monitor>,
    key: Option<String>,
) -> Result<(), String> {
    if state.suspended() {
        return Err("请先启动 ADB".into());
    }
    let changed = state.snapshot().selected != key;
    state.select(key.clone())?;
    if changed {
        app.state::<audio::AudioState>().stop();
    }
    let restore = app.state::<restore::Restore>();
    if let Some(d) = state
        .snapshot()
        .devices
        .into_iter()
        .find(|d| Some(d.key()) == key)
    {
        let _guard = restore.gate.lock().await;
        if state.suspended() {
            return Err("请先启动 ADB".into());
        }
        restore::remember(&app, &d)
            .await
            .map_err(|e| e.to_string())?;
    }
    restore.reset(false);
    Ok(())
}

use tauri::Manager;

#[tauri::command]
fn protocol_version() -> u8 {
    #[cfg(debug_assertions)]
    eprintln!("protocol_version IPC received");
    rustinput_core::MAJOR
}

#[tauri::command]
fn reconnect(
    state: tauri::State<'_, Preferences>,
    restore: tauri::State<restore::Restore>,
    change: Option<bool>,
) -> Result<bool, String> {
    let value = state.reconnect(change).map_err(|e| e.to_string())?;
    if change.is_some() {
        restore.reset(false);
    }
    Ok(value)
}

fn build_window(app: &tauri::AppHandle) -> tauri::Result<()> {
    let window = tauri::WebviewWindowBuilder::from_config(app, &app.config().app.windows[0])?;
    #[cfg(debug_assertions)]
    let window = {
        let cache = app.state::<control::Control>().settings.join("WebView2");
        std::fs::create_dir_all(&cache)?;
        window.data_directory(cache)
    };

    let main = window.build()?;
    let handle = app.clone();
    main.on_window_event(move |event| {
        if let tauri::WindowEvent::CloseRequested { api, .. } = event {
            let control = handle.state::<control::Control>();
            api.prevent_close();
            if !control.quitting.load(std::sync::atomic::Ordering::Acquire) {
                control.stop();
                if handle
                    .state::<Preferences>()
                    .close_to_tray(None)
                    .unwrap_or(true)
                {
                    tray::hide(&handle);
                } else {
                    tray::quit_app(handle.clone());
                }
            }
        }
    });

    Ok(())
}

fn main() {
    let background = std::env::args_os().skip(1).any(|arg| arg == startup::FLAG);
    if tray::activate_existing(background) {
        return;
    }
    rustinput_logging::init().expect("logging initialization failed");
    // Most tasks wait for ADB or UI events. Keep a small pool even on
    // many-core machines. Capture and WASAPI still use blocking workers.
    let runtime = tokio::runtime::Builder::new_multi_thread()
        .worker_threads(2)
        .enable_all()
        .build()
        .expect("async runtime initialization failed");
    tauri::async_runtime::set(runtime.handle().clone());
    tauri::Builder::default()
        .setup(move |app| {
            // Keep development data separate from installed builds.
            #[cfg(debug_assertions)]
            let root = std::env::current_exe()?
                .parent()
                .ok_or("missing executable directory")?
                .join("data");
            #[cfg(not(debug_assertions))]
            let root = app.path().app_config_dir()?;
            app.manage(copy_text::CopyState::default());
            app.manage(audio::AudioState::default());
            app.manage(updates::Updates::default());
            app.manage(Preferences::open(root.join("settings.json"))?);
            rustinput_input::set_english(
                app.state::<Preferences>()
                    .language(None)?
                    .unwrap_or_else(system_english),
            );
            let monitor = Monitor::default();
            app.manage(monitor.clone());
            let bin = std::env::current_exe()?
                .parent()
                .ok_or("missing executable directory")?
                .to_owned();
            app.manage(control::Control {
                wifi_state: Default::default(),
                switch: std::sync::Mutex::new(control::SwitchGate::load(&root)),
                root: bin.clone(),
                settings: root.clone(),
                quitting: Default::default(),
                message: Default::default(),
                cancel: Default::default(),
            });
            tauri::async_runtime::spawn(monitor.run(bin, root.clone()));
            app.manage(restore::Restore::default());
            app.manage(link::Link::default());
            tauri::async_runtime::spawn(link::run(app.handle().clone()));
            tauri::async_runtime::spawn(restore::run(app.handle().clone()));
            app.manage(hotkeys::Hotkeys::default());
            hotkeys::init(app.handle());
            if !background {
                build_window(app.handle())?;
            }
            tray::setup(app.handle());
            if background {
                tray::check_startup(app.handle());
            }
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            open_project,
            open_releases,
            updates::check_update,
            updates::download_update,
            updates::install_update,
            link::input_options,
            control::input_history,
            control::capture_log,
            startup::autostart,
            language,
            close_to_tray,
            windows_accent,
            copy_text::copy_text,
            audio::set_audio,
            audio::set_audio_mute,
            caption,
            protocol_version,
            reconnect,
            runtime_status,
            adb_status,
            adb_service::set_adb,
            adb_refresh,
            control::start_control,
            hotkeys::shortcuts,
            hotkeys::default_shortcuts,
            wireless::wireless_services,
            wireless::wireless_action,
            control::stop_control,
            adb_select
        ])
        .build(tauri::generate_context!())
        .expect("desktop startup failed")
        .run(|_, event| {
            // Destroying the last WebView releases its renderer, but the tray still owns the app.
            if let tauri::RunEvent::ExitRequested {
                code: None, api, ..
            } = event
            {
                api.prevent_exit();
            }
        });
}
