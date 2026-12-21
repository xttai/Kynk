//! Foreground-only capture with a session-scoped keyboard hook and raw mouse input.
use crate::{Pressed, foreground::Key, hid::Pointer};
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
        }
    }
}

#[cfg_attr(test, derive(Debug, PartialEq))]
pub enum Event {
    Entered,
    Return,
    Navigation(u8),
    Mouse([u8; 7]),
    Keyboard([u8; 8]),
}

struct IdleTimer {
    limit: Option<Duration>,
    last: Instant,
}

impl IdleTimer {
    fn mouse(&mut self, relative: bool, x: i32, y: i32, flags: u16, now: Instant) {
        if flags != 0 || (relative && (x != 0 || y != 0)) {
            self.last = now;
        }
    }

    fn expired(&self, now: Instant, held: impl FnOnce() -> bool) -> bool {
        self.limit
            .is_some_and(|limit| now.duration_since(self.last) >= limit)
            && !held()
    }
}

// The original HWND stays on its creating thread after the input guard
// releases the keyboard, cursor and foreground window.
pub struct ControlStrip {
    hwnd: HWND,
    previous: HWND,
    origin: POINT,
    entered: bool,
}

impl ControlStrip {
    pub fn open(name: &str, hint: &str) -> Result<Self, &'static str> {
        unsafe {
            let previous = GetForegroundWindow();
            let mut origin = POINT::default();
            if GetCursorPos(&mut origin) == 0 {
                return Err("无法读取光标位置");
            }
            let hwnd = crate::overlay::create(origin, name, hint, false)?;
            Ok(Self {
                hwnd,
                previous,
                origin,
                entered: false,
            })
        }
    }

    pub fn slide_out(self) {
        if self.entered {
            crate::overlay::slide_out(self.hwnd);
        }
    }
}

impl Drop for ControlStrip {
    fn drop(&mut self) {
        // SAFETY: the strip owns this HWND and is not Send.
        unsafe {
            DestroyWindow(self.hwnd);
        }
    }
}

pub fn capture(
    strip: &mut ControlStrip,
    switch: (u32, u16),
    navigation: [(u32, u16); 8],
    idle_limit: Option<Duration>,
    mut active: impl FnMut() -> bool,
    mut send: impl FnMut(Event) -> bool,
) -> Result<(), &'static str> {
    // SAFETY: all Win32 resources are local to this thread. Only read WM_INPUT
    // handles returned by its own message queue, before DefWindowProc cleanup.
    unsafe {
        let ControlStrip {
            hwnd,
            previous,
            origin,
            ..
        } = *strip;
        let mut guard = Guard {
            window: hwnd,
            previous,
            origin,
            clipped: false,
            registered: false,
        };
        // Showing the strip can already have changed focus before cancellation.
        if !active() {
            return Ok(());
        }
        let mut rect = RECT::default();
        GetWindowRect(hwnd, &mut rect);
        let x = (rect.left + rect.right) / 2;
        let y = (rect.top + rect.bottom) / 2;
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
        let repeat_keys = std::array::from_fn(|i| navigation[i + 4].1);
        let keyboard = crate::foreground::Keyboard::attach(hwnd, repeat_keys)?;
        let mut pointer = Pointer::default();
        let mut keys = KeyboardState::new(switch, navigation);
        if !active() || GetForegroundWindow() != hwnd || !send(Event::Entered) {
            return Ok(());
        }
        strip.entered = true;
        let mut last = Instant::now();
        let mut idle = IdleTimer {
            limit: idle_limit,
            last,
        };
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
                        let info = m.Anonymous.Anonymous;
                        idle.mouse(
                            m.usFlags & 1 == 0,
                            m.lLastX,
                            m.lLastY,
                            info.usButtonFlags,
                            Instant::now(),
                        );
                        if info.usButtonFlags != 0
                            && let Some(report) = keys.mouse_modifiers()
                            && !send(Event::Keyboard(report))
                        {
                            return Err("连接中断，控制已释放");
                        }
                        if m.usFlags & 1 == 0 {
                            pointer.motion(m.lLastX, m.lLastY);
                        }
                        if info.usButtonFlags != 0 {
                            flush(&mut pointer, &mut send)?;
                            pointer.buttons(info.usButtonFlags, info.usButtonData as i16);
                            flush(&mut pointer, &mut send)?;
                        }
                    }
                } else if msg.message == crate::foreground::READY && msg.hwnd == hwnd {
                    let Some(k) = keyboard.take()? else { continue };
                    // Include modifier prefixes and local shortcuts even when
                    // they don't produce an Android keyboard report.
                    idle.last = Instant::now();
                    if let Some(event) = keys.key(k) {
                        let failure = match event {
                            Event::Return => {
                                send(event);
                                return Ok(());
                            }
                            Event::Navigation(_) => "安卓快捷键发送失败",
                            _ => "连接中断，控制已释放",
                        };
                        flush(&mut pointer, &mut send)?;
                        if !send(event) {
                            return Err(failure);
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
            // Check after draining input so an event arriving right at the
            // deadline wins. Paint, timers and transport activity don't count.
            if idle.expired(Instant::now(), || pointer.dragging() || keyboard.any_held()) {
                return Ok(());
            }
        }
    }
    Ok(())
}

#[test]
fn idle_timeout_counts_only_real_input_and_respects_holds() {
    let start = Instant::now();
    let at = |s| start + Duration::from_secs(s);
    let mut timer = IdleTimer {
        limit: Some(Duration::from_secs(10)),
        last: start,
    };
    timer.mouse(true, 0, 0, 0, at(8));
    timer.mouse(false, 700, 300, 0, at(9));
    assert!(!timer.expired(at(9), || false));
    assert!(timer.expired(at(10), || false));
    timer.mouse(true, -1, 0, 0, at(10));
    assert!(!timer.expired(at(19), || false));
    timer.mouse(true, 0, 0, 1024, at(19));
    assert!(!timer.expired(at(28), || false));
    timer.mouse(true, 0, 0, 1, at(28));
    assert!(!timer.expired(at(70), || true));
    timer.mouse(true, 0, 0, 2, at(70));
    assert!(!timer.expired(at(79), || false));
    timer.last = at(79);
    assert!(!timer.expired(at(88), || false));
    assert!(timer.expired(at(89), || false));
    timer.limit = None;
    assert!(!timer.expired(at(86400), || panic!("disabled timer checked the keyboard")));
}

struct KeyboardState {
    switch: (u32, u16),
    navigation: [(u32, u16); 8],
    routing: [KeyRoute; 256],
    pressed: Pressed,
    mods: u8,
    sent: [u8; 8],
}

impl KeyboardState {
    fn new(switch: (u32, u16), navigation: [(u32, u16); 8]) -> Self {
        Self {
            switch,
            navigation,
            routing: [KeyRoute::Idle; 256],
            pressed: Pressed::default(),
            mods: 0,
            sent: [0; 8],
        }
    }

    fn key(&mut self, k: Key) -> Option<Event> {
        let chord = (modifiers(self.mods), k.vk);
        match route(
            &mut self.routing,
            chord,
            k.down,
            self.switch,
            &self.navigation,
        ) {
            Action::Switch => return Some(Event::Return),
            Action::Navigate(n) => return Some(Event::Navigation(n)),
            Action::Ignore => return None,
            Action::Forward => {}
        }
        let data = self.pressed.key(k.scan, k.extended, k.down)?;
        self.mods = data[0];
        if defer_prefix(&self.sent, &data, self.switch.0) {
            return None;
        }
        self.sent = data;
        Some(Event::Keyboard(data))
    }

    fn mouse_modifiers(&mut self) -> Option<[u8; 8]> {
        if self.sent[0] == self.mods {
            return None;
        }
        self.sent[0] = self.mods;
        Some(self.sent)
    }
}

fn defer_prefix(sent: &[u8; 8], next: &[u8; 8], switch: u32) -> bool {
    // Android times Meta holds from key-down. Forward both edges immediately,
    // even if Win is a shortcut modifier. Only defer other switch prefixes.
    let mods = modifiers(next[0]);
    sent == &[0; 8] && next[1..] == [0; 7] && mods & 8 == 0 && mods & !switch == 0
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
    Adjust(u8, Instant),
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
    navigation: &[(u32, u16)],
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
            KeyRoute::Consumed | KeyRoute::Adjust(..) => Action::Ignore,
            _ => Action::Forward,
        };
    }
    if let KeyRoute::Adjust(id, last) = slot {
        // A changed modifier must never turn an auto-repeat into a different action.
        if navigation[usize::from(*id) - 1] != chord {
            *slot = KeyRoute::Consumed;
        } else if last.elapsed() >= Duration::from_millis(100) {
            *last = Instant::now();
            return Action::Navigate(*id);
        }
        return Action::Ignore;
    }
    if *slot != KeyRoute::Idle {
        return Action::Ignore;
    }
    *slot = KeyRoute::Consumed;
    if chord == switch {
        return Action::Switch;
    }
    if let Some(i) = navigation.iter().position(|&c| c == chord) {
        let id = i as u8 + 1;
        if (5..=8).contains(&id) {
            *slot = KeyRoute::Adjust(id, Instant::now());
        }
        return Action::Navigate(id);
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
fn alt_tab_releases() {
    let mut keys = Pressed::default();
    keys.key(0x38, false, true);
    assert_eq!(keys.key(0x0f, false, true), Some([4, 0, 43, 0, 0, 0, 0, 0]));
    assert_eq!(keys.key(0x0f, false, false), Some([4, 0, 0, 0, 0, 0, 0, 0]));
    assert_eq!(keys.key(0x38, false, false), Some([0; 8]));
}

#[cfg(test)]
mod win_tests {
    use super::*;
    use Event::{Keyboard, Navigation, Return};

    const NAV: [(u32, u16); 8] = [
        (0, 114),
        (0, 113),
        (0, 112),
        (0, 115),
        (0, 116),
        (0, 117),
        (0, 118),
        (0, 119),
    ];
    const SWITCH: (u32, u16) = (3, 83);
    const LEFT: Key = down(91, 0x5b, true);
    const RIGHT: Key = down(92, 0x5c, true);
    const D: Key = down(68, 0x20, false);
    const E: Key = down(69, 0x12, false);

    const fn down(vk: u16, scan: u16, extended: bool) -> Key {
        Key {
            vk,
            scan,
            extended,
            down: true,
        }
    }

    fn up(key: Key) -> Key {
        Key { down: false, ..key }
    }

    fn replay(state: &mut KeyboardState, keys: &[Key]) -> Vec<Event> {
        keys.iter().filter_map(|&key| state.key(key)).collect()
    }

    fn meta(mask: u8) -> Event {
        Keyboard([mask, 0, 0, 0, 0, 0, 0, 0])
    }

    fn allow_repeat(state: &mut KeyboardState, key: Key) {
        let KeyRoute::Adjust(_, last) = &mut state.routing[key.vk as usize] else {
            panic!("Expected a held adjustment key");
        };
        *last -= Duration::from_millis(120);
    }

    #[test]
    fn quick_settings_and_adjustments_consume_the_function_keys() {
        let mut state = KeyboardState::new(SWITCH, NAV);
        for id in 4..=8u8 {
            let key = down(111 + u16::from(id), 0x3a + u16::from(id), false);
            assert_eq!(state.key(key), Some(Navigation(id)));
            assert_eq!(state.key(key), None);
            if id >= 5 {
                allow_repeat(&mut state, key);
                assert_eq!(state.key(key), Some(Navigation(id)));
            }
            assert_eq!(state.key(up(key)), None);
            assert_eq!(replay(&mut state, &[key, up(key)]), [Navigation(id)]);
        }
    }

    #[test]
    fn adjustment_respects_custom_modifiers_and_does_not_leak_after_release() {
        let mut nav = NAV;
        nav[4] = (2, 117);
        let ctrl = down(162, 0x1d, false);
        let f5 = down(116, 0x3f, false);
        let f6 = down(117, 0x40, false);
        let mut state = KeyboardState::new(SWITCH, nav);
        assert_eq!(
            replay(&mut state, &[f5, up(f5)]),
            [Keyboard([0, 0, 62, 0, 0, 0, 0, 0]), Keyboard([0; 8])]
        );
        assert_eq!(replay(&mut state, &[ctrl, f6, up(ctrl)]), [Navigation(5)]);
        allow_repeat(&mut state, f6);
        assert_eq!(
            replay(&mut state, &[f6, up(f6), f6, up(f6)]),
            [Navigation(6)]
        );
    }

    #[test]
    fn standalone_win_follows_physical_edges_without_waiting_for_key_up() {
        let mut state = KeyboardState::new(SWITCH, NAV);
        for (win, mask) in [(LEFT, 0x08), (RIGHT, 0x80), (LEFT, 0x08)] {
            assert_eq!(state.key(win), Some(meta(mask)));
            assert_eq!(state.key(win), None);
            assert_eq!(state.key(up(win)), Some(meta(0)));
            assert_eq!(state.key(up(win)), None);
        }
    }

    #[test]
    fn win_d_consumes_d_and_navigates_once_in_either_release_order() {
        let mut state = KeyboardState::new(SWITCH, NAV);
        for (win, mask) in [(LEFT, 0x08), (RIGHT, 0x80)] {
            for release in [[up(D), up(win)], [up(win), up(D)]] {
                assert_eq!(
                    replay(&mut state, &[win, D, D, release[0], release[1]]),
                    [meta(mask), Navigation(2), meta(0)]
                );
            }
        }
    }

    #[test]
    fn custom_shortcuts_keep_priority_and_win_state_is_session_local() {
        let mut nav = NAV;
        nav[0] = (8, E.vk);
        let mut state = KeyboardState::new((8, D.vk), nav);
        assert_eq!(
            replay(&mut state, &[LEFT, E, up(E), up(LEFT)]),
            [meta(8), Navigation(1), meta(0)]
        );
        assert_eq!(replay(&mut state, &[RIGHT, D]), [meta(128), Return]);
        let mut next = KeyboardState::new(SWITCH, NAV);
        assert_eq!(next.key(up(RIGHT)), None);
        assert_eq!(next.key(LEFT), Some(meta(8)));
        let mut reconnected = KeyboardState::new(SWITCH, NAV);
        assert_eq!(reconnected.key(up(LEFT)), None);
    }

    #[test]
    fn physical_combo_and_mouse_use_win_without_an_extra_tap() {
        let mut state = KeyboardState::new(SWITCH, NAV);
        assert_eq!(
            replay(&mut state, &[LEFT, E, up(E), up(LEFT)]),
            [
                meta(8),
                Keyboard([8, 0, 8, 0, 0, 0, 0, 0]),
                meta(8),
                meta(0)
            ]
        );
        assert_eq!(state.key(LEFT), Some(meta(8)));
        assert_eq!(state.mouse_modifiers(), None);
        assert_eq!(state.key(up(LEFT)), Some(meta(0)));
    }

    #[test]
    fn left_and_right_win_hold_independently() {
        let mut state = KeyboardState::new(SWITCH, NAV);
        assert_eq!(
            replay(&mut state, &[LEFT, RIGHT, up(LEFT), up(RIGHT)]),
            [meta(8), meta(0x88), meta(0x80), meta(0)]
        );
    }

    #[test]
    fn other_deferred_modifiers_never_generate_a_tap() {
        let ctrl = down(162, 0x1d, false);
        let alt = down(164, 0x38, false);
        let s = down(83, 0x1f, false);
        let mut state = KeyboardState::new(SWITCH, NAV);
        assert!(replay(&mut state, &[ctrl, alt, up(alt), up(ctrl)]).is_empty());
        assert_eq!(replay(&mut state, &[ctrl, alt, s]), [Return]);
    }
}
