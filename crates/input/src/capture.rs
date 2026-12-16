//! Foreground-only capture with a session-scoped keyboard hook and raw mouse input.
use crate::{Pressed, hid::Pointer};
use std::{
    ptr::{null, null_mut},
    time::{Duration, Instant},
};
use windows_sys::Win32::{
    Foundation::*,
    UI::{Input::*, WindowsAndMessaging::*},
};

struct Guard {
    window: HWND,
    previous: HWND,
    origin: POINT,
    clipped: bool,
    registered: bool,
}
impl Drop for Guard {
    fn drop(&mut self) {
        // SAFETY: runs on the creating thread, including on early returns.
        unsafe {
            if self.registered {
                let remove = [2].map(|usage| RAWINPUTDEVICE {
                    usUsagePage: 1,
                    usUsage: usage,
                    dwFlags: RIDEV_REMOVE,
                    hwndTarget: null_mut(),
                });
                RegisterRawInputDevices(remove.as_ptr(), 1, size_of::<RAWINPUTDEVICE>() as u32);
            }
            if self.clipped {
                ClipCursor(null());
                ShowCursor(1);
                SetCursorPos(self.origin.x, self.origin.y);
            }
            if GetForegroundWindow() == self.window && !self.previous.is_null() {
                SetForegroundWindow(self.previous);
            }
            DestroyWindow(self.window);
        }
    }
}

pub enum Event {
    Entered,
    Return,
    Navigation(u8),
    Mouse([u8; 7]),
    Keyboard([u8; 8]),
}

pub fn capture(
    name: &str,
    switch: (u32, u16),
    navigation: [(u32, u16); 3],
    hint: &str,
    mut active: impl FnMut() -> bool,
    mut send: impl FnMut(Event) -> bool,
) -> Result<(), &'static str> {
    if !active() {
        return Ok(());
    }
    // SAFETY: all Win32 resources are local to this thread. Only read WM_INPUT
    // handles returned by its own message queue, before DefWindowProc cleanup.
    unsafe {
        let previous = GetForegroundWindow();
        let mut origin = POINT::default();
        if GetCursorPos(&mut origin) == 0 {
            return Err("无法读取光标位置");
        }
        let hwnd = crate::overlay::create(origin, name, hint, false)?;
        let mut rect = RECT::default();
        GetWindowRect(hwnd, &mut rect);
        let x = (rect.left + rect.right) / 2;
        let y = (rect.top + rect.bottom) / 2;
        let mut guard = Guard {
            window: hwnd,
            previous,
            origin,
            clipped: false,
            registered: false,
        };
        SetForegroundWindow(hwnd);
        // Activation across input queues can finish asynchronously. Never
        // register input until confirmed, or reclaim focus from a new target.
        let deadline = Instant::now() + Duration::from_millis(150);
        let mut pending = MSG::default();
        loop {
            let foreground = GetForegroundWindow();
            if foreground == hwnd {
                break;
            }
            if !active() {
                return Ok(());
            }
            if Instant::now() >= deadline || (!foreground.is_null() && foreground != previous) {
                return Err("控制窗口未取得焦点，请重新按切换快捷键");
            }
            if PeekMessageW(&mut pending, null_mut(), 0, 0, PM_REMOVE) != 0 {
                if pending.message == WM_QUIT {
                    return Ok(());
                }
                DispatchMessageW(&pending);
            } else {
                MsgWaitForMultipleObjects(0, null(), 0, 5, QS_ALLINPUT);
            }
        }
        let devices = [2].map(|usage| RAWINPUTDEVICE {
            usUsagePage: 1,
            usUsage: usage,
            dwFlags: RIDEV_NOLEGACY,
            hwndTarget: hwnd,
        });
        if RegisterRawInputDevices(devices.as_ptr(), 1, size_of::<RAWINPUTDEVICE>() as u32) == 0 {
            return Err("Raw Input 注册失败");
        }
        guard.registered = true;
        if ClipCursor(&RECT {
            left: x,
            top: y,
            right: x + 1,
            bottom: y + 1,
        }) == 0
        {
            return Err("无法限制本地光标");
        }
        guard.clipped = true;
        ShowCursor(0);
        let keyboard = crate::foreground::Keyboard::attach(hwnd)?;
        let mut pointer = Pointer::default();
        let mut keys = Pressed::default();
        if !active() || GetForegroundWindow() != hwnd || !send(Event::Entered) {
            return Ok(());
        }
        let mut sent = [0u8; 8];
        let mut mods = 0;
        let mut routing = [KeyRoute::Idle; 256];
        let mut last = Instant::now();
        let mut msg = MSG::default();
        let flush = |p: &mut Pointer, s: &mut dyn FnMut(Event) -> bool| {
            while let Some(report) = p.report() {
                if !s(Event::Mouse(report)) {
                    return Err("输入积压，已返回电脑");
                }
            }
            Ok(())
        };
        while active() && GetForegroundWindow() == hwnd {
            MsgWaitForMultipleObjects(
                0,
                null(),
                0,
                if pointer.pending() { 1 } else { 20 },
                QS_ALLINPUT,
            );
            for _ in 0..128 {
                if PeekMessageW(&mut msg, null_mut(), 0, 0, PM_REMOVE) == 0 {
                    break;
                }
                if msg.message == WM_QUIT || GetForegroundWindow() != hwnd {
                    return Ok(());
                }
                if msg.message == WM_INPUT && msg.wParam == 0 && msg.hwnd == hwnd {
                    let mut raw = RAWINPUT::default();
                    let mut len = size_of::<RAWINPUT>() as u32;
                    if GetRawInputData(
                        msg.lParam as _,
                        RID_INPUT,
                        (&mut raw as *mut RAWINPUT).cast(),
                        &mut len,
                        size_of::<RAWINPUTHEADER>() as u32,
                    ) == u32::MAX
                    {
                        return Err("无法读取输入事件");
                    }
                    if raw.header.dwType == RIM_TYPEMOUSE {
                        let m = raw.data.mouse;
                        if sent[0] != mods && m.Anonymous.Anonymous.usButtonFlags != 0 {
                            sent[0] = mods;
                            if !send(Event::Keyboard(sent)) {
                                return Err("连接中断，控制已释放");
                            }
                        }
                        if m.usFlags & 1 == 0 {
                            pointer.motion(m.lLastX, m.lLastY);
                        }
                        let info = m.Anonymous.Anonymous;
                        if info.usButtonFlags != 0 {
                            flush(&mut pointer, &mut send)?;
                            pointer.buttons(info.usButtonFlags, info.usButtonData as i16);
                            flush(&mut pointer, &mut send)?;
                        }
                    }
                } else if msg.message == crate::foreground::READY && msg.hwnd == hwnd {
                    let Some(k) = keyboard.take()? else { continue };
                    let chord = (modifiers(mods), k.vk);
                    let down = k.down;
                    match route(&mut routing, chord, down, switch, &navigation) {
                        Action::Switch => {
                            send(Event::Return);
                            return Ok(());
                        }
                        Action::Forward => {}
                        action => {
                            if let Action::Navigate(n) = action {
                                flush(&mut pointer, &mut send)?;
                                if !send(Event::Navigation(n)) {
                                    return Err("导航发送失败");
                                }
                            }
                            continue;
                        }
                    }
                    if let Some(data) = keys.key(k.scan, k.extended, down) {
                        mods = data[0];
                        // Keep the switch prefix local until an ordinary key or mouse uses it.
                        if defer_prefix(&sent, &data, switch.0) {
                            continue;
                        }
                        sent = data;
                        flush(&mut pointer, &mut send)?;
                        if !send(Event::Keyboard(data)) {
                            return Err("连接中断，控制已释放");
                        }
                    }
                    continue;
                }
                if !(WM_KEYFIRST..=WM_KEYLAST).contains(&msg.message) {
                    DispatchMessageW(&msg);
                }
            }
            if last.elapsed() >= Duration::from_millis(1) {
                flush(&mut pointer, &mut send)?;
                last = Instant::now();
            }
        }
    }
    Ok(())
}

fn defer_prefix(sent: &[u8; 8], next: &[u8; 8], switch: u32) -> bool {
    sent == &[0; 8]
        && next[1..] == [0; 7]
        && (modifiers(next[0]) & !switch == 0 || modifiers(next[0]) == 8)
}
#[test]
fn switch_prefix_stays_local() {
    let mut data = [0; 8];
    data[0] = 5;
    assert!(defer_prefix(&[0; 8], &data, 3));
    data[2] = 4;
    assert!(!defer_prefix(&[0; 8], &data, 3));
    assert!(!defer_prefix(&data, &[0; 8], 3));
}
fn modifiers(mask: u8) -> u32 {
    u32::from(mask & 0x44 != 0)
        | u32::from(mask & 0x11 != 0) << 1
        | u32::from(mask & 0x22 != 0) << 2
        | u32::from(mask & 0x88 != 0) << 3
}
#[test]
fn either_side_matches() {
    assert_eq!(modifiers(0x50), 3);
    assert_eq!(modifiers(0x05), 3);
    assert_eq!(modifiers(0xff), 15);
}

#[derive(Clone, Copy, PartialEq)]
enum KeyRoute {
    Idle,
    Forward,
    Consumed,
}
#[derive(Debug, PartialEq)]
enum Action {
    Switch,
    Navigate(u8),
    Forward,
    Ignore,
}

// Keep the first press's routing until key-up, even if modifiers change.
fn route(
    keys: &mut [KeyRoute; 256],
    chord: (u32, u16),
    down: bool,
    switch: (u32, u16),
    navigation: &[(u32, u16); 3],
) -> Action {
    // Left and right modifiers may share a VKey but have different scan codes.
    if matches!(chord.1,16..=18|91|92|160..=165) {
        return Action::Forward;
    }
    let Some(slot) = keys.get_mut(chord.1 as usize) else {
        return Action::Ignore;
    };
    if !down {
        return match std::mem::replace(slot, KeyRoute::Idle) {
            KeyRoute::Consumed => Action::Ignore,
            _ => Action::Forward,
        };
    }
    if *slot != KeyRoute::Idle {
        return Action::Ignore;
    }
    *slot = KeyRoute::Consumed;
    if chord == switch {
        return Action::Switch;
    }
    if let Some(i) = navigation.iter().position(|&c| c == chord) {
        return Action::Navigate(i as u8 + 1);
    }
    // Android launchers do not consistently bind Meta+D to Home.
    if chord == (8, 0x44) {
        return Action::Navigate(2);
    }
    *slot = KeyRoute::Forward;
    Action::Forward
}

#[test]
fn navigation_consumes_repeat_and_release() {
    let mut keys = [KeyRoute::Idle; 256];
    let mut press = |mods, vk, down| {
        route(
            &mut keys,
            (mods, vk),
            down,
            (3, 83),
            &[(2, 65), (0, 113), (0, 114)],
        )
    };
    assert_eq!(press(2, 65, true), Action::Navigate(1));
    assert_eq!(press(0, 65, true), Action::Ignore);
    assert_eq!(press(0, 65, false), Action::Ignore);
    assert_eq!(press(0, 65, true), Action::Forward);
    assert_eq!(press(2, 65, false), Action::Forward);
    assert_eq!(press(3, 83, true), Action::Switch);
}

#[test]
fn tablet_shortcuts_preserve_explicit_bindings() {
    let mut routing = [KeyRoute::Idle; 256];
    let nav = [(0, 114), (0, 113), (0, 112)];
    let mut action = |mods, vk, down| route(&mut routing, (mods, vk), down, (3, 83), &nav);
    assert_eq!(action(8, 68, true), Action::Navigate(2));
    assert_eq!(action(8, 68, true), Action::Ignore);
    assert_eq!(action(0, 68, false), Action::Ignore);
    assert_eq!(action(1, 9, true), Action::Forward);
    assert_eq!(action(1, 9, false), Action::Forward);
    assert_eq!(action(5, 9, true), Action::Forward);
    assert_eq!(action(0, 9, false), Action::Forward);
    assert_eq!(action(3, 83, true), Action::Switch);
    assert_eq!(
        route(&mut routing, (8, 68), true, (8, 68), &nav),
        Action::Switch
    );
}

#[test]
fn alt_tab_releases_and_meta_prefix_stays_local() {
    let mut keys = Pressed::default();
    let win = keys.key(0x5b, true, true).unwrap();
    assert!(defer_prefix(&[0; 8], &win, 3));
    assert_eq!(keys.key(0x5b, true, false), Some([0; 8]));
    keys.key(0x38, false, true);
    assert_eq!(keys.key(0x0f, false, true), Some([4, 0, 43, 0, 0, 0, 0, 0]));
    assert_eq!(keys.key(0x0f, false, false), Some([4, 0, 0, 0, 0, 0, 0, 0]));
    assert_eq!(keys.key(0x38, false, false), Some([0; 8]));
}
