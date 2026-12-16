use crate::control::{self, Control};
use rustinput_config::{Chord, Shortcuts};
use rustinput_core::Preferences;
use std::{
    ptr::null_mut,
    sync::{Mutex, mpsc},
    thread,
};
use tauri::{AppHandle, Manager};
use windows_sys::Win32::{
    System::Threading::GetCurrentThreadId,
    UI::{Input::KeyboardAndMouse::*, WindowsAndMessaging::*},
};

struct Registration {
    thread_id: u32,
    join: Option<thread::JoinHandle<()>>,
}
impl Drop for Registration {
    fn drop(&mut self) {
        // SAFETY: this thread created the message queue before reporting its ID.
        if unsafe { PostThreadMessageW(self.thread_id, WM_QUIT, 0, 0) } != 0 {
            if let Some(join) = self.join.take() {
                let _ = join.join();
            }
        }
    }
}

fn register(app: AppHandle, chord: Chord) -> Result<Registration, String> {
    listen(chord, move || control::toggle(app.clone()))
}
fn listen(chord: Chord, pressed: impl Fn() + Send + 'static) -> Result<Registration, String> {
    let (tx, rx) = mpsc::sync_channel(1);
    let join = thread::spawn(move || {
        // SAFETY: thread-local registration and queue, no borrowed window handles.
        unsafe {
            let mut msg = MSG::default();
            PeekMessageW(&mut msg, null_mut(), 0, 0, PM_NOREMOVE);
            if RegisterHotKey(null_mut(), 1, chord.mods | MOD_NOREPEAT, chord.vk.into()) == 0 {
                let _ = tx.send(None);
                return;
            }
            if tx.send(Some(GetCurrentThreadId())).is_ok() {
                while GetMessageW(&mut msg, null_mut(), 0, 0) > 0 {
                    if msg.message == WM_HOTKEY && msg.wParam == 1 {
                        pressed();
                    }
                }
            }
            UnregisterHotKey(null_mut(), 1);
        }
    });
    let thread_id = rx
        .recv()
        .ok()
        .flatten()
        .ok_or("全局快捷键已被占用或由系统保留，请更换组合")?;
    Ok(Registration {
        thread_id,
        join: Some(join),
    })
}

#[derive(Default)]
pub struct Hotkeys(Mutex<Option<Registration>>);
pub fn init(app: &AppHandle) {
    let keys = app.state::<Preferences>().shortcuts();
    match keys
        .validate()
        .and_then(|_| register(app.clone(), keys.device))
    {
        Ok(r) => *app.state::<Hotkeys>().0.lock().unwrap() = Some(r),
        Err(e) => app.state::<Control>().notice(e),
    }
}

#[tauri::command]
pub fn shortcuts(app: AppHandle, change: Option<Shortcuts>) -> Result<(Shortcuts, bool), String> {
    let prefs = app.state::<Preferences>();
    let state = app.state::<Hotkeys>();
    let mut current = state.0.lock().unwrap();
    if let Some(keys) = change {
        if app.state::<Control>().busy() {
            return Err("请先返回电脑再修改快捷键".into());
        }
        keys.validate()?;
        let next = if current.is_none() || keys.device != prefs.shortcuts().device {
            Some(register(app.clone(), keys.device)?)
        } else {
            None
        };
        prefs.save_shortcuts(keys)?;
        if next.is_some() {
            *current = next;
        }
    }
    Ok((prefs.shortcuts(), current.is_some()))
}

#[tauri::command]
pub fn default_shortcuts() -> Shortcuts {
    Shortcuts::default()
}

pub fn label(c: Chord) -> String {
    let mut label = String::new();
    for (mask, name) in [(2, "Ctrl"), (1, "Alt"), (4, "Shift"), (8, "Win")] {
        if c.mods & mask != 0 {
            label.push_str(name);
            label.push('+');
        }
    }
    label.push_str(&match c.vk {
        65..=90 | 48..=57 => (c.vk as u8 as char).to_string(),
        112..=135 => format!("F{}", c.vk - 111),
        96..=105 => format!("Num {}", c.vk - 96),
        vk => match vk {
            8 => "Backspace",
            9 => "Tab",
            13 => "Enter",
            27 => "Esc",
            32 => "Space",
            33 => "PageUp",
            34 => "PageDown",
            35 => "End",
            36 => "Home",
            37 => "Left",
            38 => "Up",
            39 => "Right",
            40 => "Down",
            45 => "Insert",
            46 => "Delete",
            _ => "?",
        }
        .to_owned(),
    });
    label
}

#[test]
fn registration_conflict_and_release() {
    let chord = Chord { mods: 7, vk: 135 };
    let (tx, rx) = mpsc::channel();
    let first = listen(chord, move || {
        let _ = tx.send(());
    })
    .unwrap();
    assert!(listen(chord, || {}).is_err());
    // Only exercise our private message queue. No desktop or device input.
    assert_ne!(
        unsafe { PostThreadMessageW(first.thread_id, WM_HOTKEY, 1, 0) },
        0
    );
    rx.recv_timeout(std::time::Duration::from_secs(2)).unwrap();
    drop(first);
    assert!(listen(chord, || {}).is_ok());
}
