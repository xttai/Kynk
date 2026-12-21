//! The control strip owns the keyboard only for its foreground lifetime.
//! Raw Input alone cannot prevent the shell from handling Alt+Tab or Win+D.
use std::{cell::RefCell, collections::VecDeque, ptr::null_mut};
use windows_sys::Win32::{
    Foundation::*, System::LibraryLoader::GetModuleHandleW, UI::WindowsAndMessaging::*,
};

pub(super) const READY: u32 = WM_APP + 70;
#[derive(Clone, Copy)]
pub(super) struct Key {
    pub vk: u16,
    pub scan: u16,
    pub extended: bool,
    pub down: bool,
}

struct Session {
    window: HWND,
    pressed: [bool; 256],
    repeat_keys: [u16; 4],
    pending: VecDeque<Key>,
    failed: bool,
}
thread_local! {static SESSION:RefCell<Option<Session>>=const{RefCell::new(None)};}

pub(super) struct Keyboard(HHOOK);
impl Keyboard {
    pub fn any_held(&self) -> bool {
        SESSION.with(|slot| {
            slot.borrow()
                .as_ref()
                .is_some_and(|s| s.pressed.contains(&true))
        })
    }

    pub fn attach(window: HWND, repeat_keys: [u16; 4]) -> Result<Self, &'static str> {
        // LowLevelKeyboardProc runs on this same message-pumping thread.
        let hook = unsafe {
            SetWindowsHookExW(
                WH_KEYBOARD_LL,
                Some(on_key),
                GetModuleHandleW(std::ptr::null()),
                0,
            )
        };
        if hook.is_null() {
            return Err("无法接管键盘，请检查 Windows 权限");
        }
        SESSION.with(|slot| {
            *slot.borrow_mut() = Some(Session {
                window,
                pressed: [false; 256],
                repeat_keys,
                pending: VecDeque::with_capacity(32),
                failed: false,
            })
        });
        Ok(Self(hook))
    }

    pub fn take(&self) -> Result<Option<Key>, &'static str> {
        SESSION.with(|slot| {
            let mut state = slot.borrow_mut();
            let Some(session) = state.as_mut().filter(|s| !s.failed) else {
                return Err("输入积压，已返回电脑");
            };
            Ok(session.pending.pop_front())
        })
    }
}
impl Drop for Keyboard {
    fn drop(&mut self) {
        SESSION.with(|slot| {
            slot.borrow_mut().take();
        });
        unsafe {
            UnhookWindowsHookEx(self.0);
        }
    }
}

unsafe extern "system" fn on_key(code: i32, w: WPARAM, l: LPARAM) -> LRESULT {
    if code == HC_ACTION as i32
        && l != 0
        && SESSION.with(|slot| {
            let Ok(mut state) = slot.try_borrow_mut() else {
                return false;
            };
            let Some(s) = state.as_mut() else {
                return false;
            };
            if s.failed || unsafe { GetForegroundWindow() } != s.window {
                return false;
            }
            // SAFETY: Windows supplies a valid KBDLLHOOKSTRUCT for HC_ACTION.
            let k = unsafe { &*(l as *const KBDLLHOOKSTRUCT) };
            let Some(held) = s.pressed.get_mut(k.vkCode as usize) else {
                return false;
            };
            let down = k.flags & LLKHF_UP == 0;
            // Release the Windows-side shortcut that initiated this session.
            if !down && !*held {
                return false;
            }
            // Only the volume and brightness bindings can use Windows auto-repeat.
            if down && *held && !s.repeat_keys.contains(&(k.vkCode as u16)) {
                return true;
            }
            let key = Key {
                vk: k.vkCode as u16,
                scan: k.scanCode as u16,
                extended: k.flags & LLKHF_EXTENDED != 0,
                down,
            };
            if s.pending.len() >= 256 || unsafe { PostMessageW(s.window, READY, 0, 0) } == 0 {
                s.failed = true;
                return false;
            }
            *held = down;
            s.pending.push_back(key);
            true
        })
    {
        return 1;
    }
    unsafe { CallNextHookEx(null_mut(), code, w, l) }
}
