use crate::control::{self, Control};
use rustinput_config::{Chord, Shortcuts};
use rustinput_core::Preferences;
use std::{
    ptr::null_mut,
    sync::{Mutex, mpsc},
    thread,
    time::{Duration, Instant},
};
use tauri::{AppHandle, Manager};
use windows_sys::Win32::{
    System::{SystemInformation::GetTickCount, Threading::GetCurrentThreadId},
    UI::{Input::KeyboardAndMouse::*, WindowsAndMessaging::*},
};

struct Registration {
    chord: Chord,
    thread_id: u32,
    join: Option<thread::JoinHandle<()>>,
}
impl Drop for Registration {
    fn drop(&mut self) {
        // SAFETY: this thread created the message queue before reporting its ID.
        if unsafe { PostThreadMessageW(self.thread_id, WM_QUIT, 0, 0) } != 0
            && let Some(join) = self.join.take()
        {
            let _ = join.join();
        }
    }
}

fn register(app: AppHandle, chord: Chord) -> Result<Registration, String> {
    listen(chord, move |pressed| {
        control::toggle(app.clone(), chord, pressed)
    })
}

fn press_time(chord: Chord, msg: &MSG, now: u32) -> Option<Instant> {
    let payload = msg.lParam as u32;
    let elapsed = now.wrapping_sub(msg.time);
    if msg.message != WM_HOTKEY
        || msg.wParam != 1
        || (payload >> 16) != u32::from(chord.vk)
        || payload & 0xffff & !MOD_NOREPEAT != chord.mods
        || elapsed > 750
    {
        return None;
    }
    Instant::now().checked_sub(Duration::from_millis(elapsed.into()))
}

fn listen(
    chord: Chord,
    pressed: impl Fn(Instant) + Send + 'static,
) -> Result<Registration, String> {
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
                    if let Some(time) = press_time(chord, &msg, GetTickCount()) {
                        pressed(time);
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
        chord,
        thread_id,
        join: Some(join),
    })
}

#[derive(Default)]
pub struct Hotkeys(Mutex<Option<Registration>>);

fn apply(
    current: &mut Option<Registration>,
    keys: Shortcuts,
    register: impl FnOnce(Chord) -> Result<Registration, String>,
    save: impl FnOnce() -> Result<(), String>,
) -> Result<(), String> {
    keys.validate()?;
    let desired = keys.global_switch();
    if desired == current.as_ref().map(|r| r.chord) {
        return save();
    }
    // A failed registration or save leaves the previous shortcut active.
    let next = desired.map(register).transpose()?;
    save()?;
    *current = next;
    Ok(())
}

pub fn init(app: &AppHandle) {
    let keys = app.state::<Preferences>().shortcuts();
    if let Err(e) = apply(
        &mut app.state::<Hotkeys>().0.lock().unwrap(),
        keys,
        |chord| register(app.clone(), chord),
        || Ok(()),
    ) {
        app.state::<Control>().notice(e);
    }
}

#[tauri::command]
pub fn shortcuts(app: AppHandle, change: Option<Shortcuts>) -> Result<(Shortcuts, bool), String> {
    let prefs = app.state::<Preferences>();
    let state = app.state::<Hotkeys>();
    let mut current = state.0.lock().unwrap();
    if let Some(keys) = change {
        let control = app.state::<Control>();
        if control.busy() {
            return Err("请先返回电脑再修改快捷键".into());
        }
        apply(
            &mut current,
            keys,
            |chord| register(app.clone(), chord),
            || control.save_shortcuts(&prefs, keys),
        )?;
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
fn wrong_or_stale_shortcut_is_ignored_even_across_tick_wraparound() {
    let chord = Shortcuts::default().device;
    let mut msg = MSG {
        message: WM_HOTKEY,
        wParam: 1,
        time: u32::MAX - 19,
        lParam: ((u32::from(chord.vk) << 16) | chord.mods) as isize,
        ..Default::default()
    };
    assert!(press_time(chord, &msg, 20).is_some());
    assert!(press_time(chord, &msg, 800).is_none());
    msg.lParam ^= 1;
    assert!(press_time(chord, &msg, 20).is_none());
    msg.lParam ^= 1 | (1 << 16);
    assert!(press_time(chord, &msg, 20).is_none());
    msg.lParam = 0;
    assert!(press_time(chord, &msg, 20).is_none());
}

#[test]
fn registration_conflict_and_release() {
    let chord = Chord { mods: 7, vk: 135 };
    let (tx, rx) = mpsc::channel();
    let first = listen(chord, move |_| {
        let _ = tx.send(());
    })
    .unwrap();
    assert!(listen(chord, |_| {}).is_err());
    // Only exercise our private message queue. No desktop or device input.
    assert_ne!(
        unsafe { PostThreadMessageW(first.thread_id, WM_HOTKEY, 1, ((135 << 16) | 7) as isize) },
        0
    );
    rx.recv_timeout(std::time::Duration::from_secs(2)).unwrap();
    let enabled = Shortcuts {
        device: chord,
        ..Shortcuts::default()
    };
    let disabled = Shortcuts {
        global_enabled: false,
        ..enabled
    };
    let mut current = Some(first);
    let register = |chord| listen(chord, |_| {});
    assert!(apply(&mut current, disabled, register, || Err("save".into())).is_err());
    assert!(register(chord).is_err());
    apply(&mut current, disabled, register, || Ok(())).unwrap();
    assert!(current.is_none());
    let other = register(chord).unwrap();
    // Starting disabled or changing Android actions must not claim the chord.
    apply(&mut current, disabled, register, || Ok(())).unwrap();
    assert!(
        apply(&mut current, enabled, register, || panic!(
            "saved on conflict"
        ))
        .is_err()
    );
    assert!(current.is_none());
    drop(other);
    apply(&mut current, enabled, register, || Ok(())).unwrap();
    assert!(current.is_some());
}
