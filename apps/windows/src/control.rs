use rustinput_config::{Chord, Shortcuts};
use rustinput_connection::usb::Report;
use rustinput_core::monitor::Monitor;
use rustinput_device::{Status, Transport};
use rustinput_input::capture::{CaptureEnd, ControlStrip, Event, capture};
use std::{
    path::PathBuf,
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, Ordering},
    },
    time::{Duration, Instant},
};
use windows_sys::Win32::UI::WindowsAndMessaging::GetForegroundWindow;
mod history;
use history::{History, SessionSummary};

#[derive(Clone, Copy)]
enum Trigger {
    Hotkey(Instant, Chord),
    Dashboard,
    Tray,
}

#[derive(Default)]
pub struct SwitchGate {
    running: bool,
    returned: Option<Instant>,
    last_request: Option<&'static str>,
    history: Option<History>,
}

impl SwitchGate {
    pub fn load(root: &std::path::Path) -> Self {
        Self {
            history: History::open(root),
            ..Self::default()
        }
    }

    fn start(&mut self, trigger: Trigger, cancel: &AtomicBool) -> bool {
        // A queued hotkey may arrive after the hook, focus loss or Stop
        // already ended the same session. Use the time the key was pressed.
        if let (Trigger::Hotkey(pressed, _), Some(returned)) = (trigger, self.returned)
            && pressed.saturating_duration_since(returned) < Duration::from_millis(300)
        {
            return false;
        }
        if self.running {
            if matches!(trigger, Trigger::Hotkey(..)) {
                cancel.store(true, Ordering::Release);
            }
            return false;
        }
        cancel.store(false, Ordering::Release);
        self.last_request = Some(match trigger {
            Trigger::Hotkey(..) => "全局快捷键",
            Trigger::Dashboard => "键鼠转发",
            Trigger::Tray => "托盘菜单",
        });
        self.running = true;
        true
    }

    fn finish(&mut self) {
        self.returned = Some(Instant::now());
        self.running = false;
    }
}

pub struct Control {
    pub wifi_state: Mutex<Option<&'static str>>,
    pub switch: Mutex<SwitchGate>,
    pub root: PathBuf,
    pub settings: PathBuf,
    pub quitting: AtomicBool,
    pub message: Mutex<Option<String>>,
    pub cancel: Arc<AtomicBool>,
}

use rustinput_core::Preferences;
use tauri::{AppHandle, Manager};
impl Control {
    pub fn save_shortcuts(&self, prefs: &Preferences, keys: Shortcuts) -> Result<(), String> {
        let gate = self.switch.lock().unwrap();
        if gate.running {
            return Err("请先返回电脑再修改快捷键".into());
        }
        prefs.save_shortcuts(keys)
    }

    pub fn busy(&self) -> bool {
        self.switch.lock().unwrap().running
    }
    pub fn stop(&self) {
        let gate = self.switch.lock().unwrap();
        if gate.running {
            self.cancel.store(true, Ordering::Release);
        }
    }
    pub fn notice(&self, e: String) {
        *self.message.lock().unwrap() = Some(e);
    }

    async fn record(&self, entry: SessionSummary) -> bool {
        let history = {
            let mut gate = self.switch.lock().unwrap();
            let Some(log) = gate.history.as_mut() else {
                return true;
            };
            log.push(entry);
            log.clone()
        };
        // Capture has already returned to the PC. Serialize off the input
        // and async worker threads before allowing another session to start.
        let root = self.settings.clone();
        matches!(
            tauri::async_runtime::spawn_blocking(move || history.save(&root)).await,
            Ok(Ok(()))
        )
    }
}

#[tauri::command]
pub fn capture_log(
    control: tauri::State<Control>,
    change: Option<bool>,
) -> Result<bool, &'static str> {
    let mut gate = control.switch.lock().unwrap();
    if let Some(enabled) = change
        && enabled != gate.history.is_some()
    {
        if gate.running {
            return Err("请先返回电脑");
        }
        gate.history =
            History::set_enabled(&control.settings, enabled).map_err(|_| "无法保存日志开关")?;
    }
    Ok(gate.history.is_some())
}

#[tauri::command]
pub fn input_history(control: tauri::State<Control>) -> History {
    control
        .switch
        .lock()
        .unwrap()
        .history
        .clone()
        .unwrap_or_default()
}

pub type ControlStatus = (
    bool,
    Option<String>,
    Option<(String, f64)>,
    Option<&'static str>,
    Option<&'static str>,
    Option<u64>,
);

pub fn control_status(
    control: tauri::State<Control>,
    link: tauri::State<crate::link::Link>,
) -> ControlStatus {
    let rtt = link
        .metrics
        .lock()
        .unwrap()
        .recent
        .as_ref()
        .filter(|(_, at, _)| at.elapsed().as_millis() < 1500)
        .map(|(key, _, ms)| (key.clone(), *ms));
    let (busy, source, last) = {
        let gate = control.switch.lock().unwrap();
        (
            gate.running,
            gate.last_request,
            gate.history.as_ref().and_then(History::latest_ms),
        )
    };
    (
        busy,
        control.message.lock().unwrap().take(),
        rtt,
        *control.wifi_state.lock().unwrap(),
        source,
        last,
    )
}
#[tauri::command]
pub fn stop_control(control: tauri::State<Control>) {
    control.stop();
}
#[tauri::command]
pub fn start_control(app: AppHandle, key: String) {
    launch(app, Some(key), Trigger::Dashboard);
}

pub fn toggle(app: AppHandle, chord: Chord, pressed: Instant) {
    launch(app, None, Trigger::Hotkey(pressed, chord));
}

pub fn from_tray(app: AppHandle) {
    launch(app, None, Trigger::Tray);
}

fn launch(app: AppHandle, requested: Option<String>, trigger: Trigger) {
    if app.state::<Monitor>().suspended() {
        return;
    }
    let control = app.state::<Control>();
    {
        let mut gate = control.switch.lock().unwrap();
        // A registration can still have queued messages during a change.
        if let Trigger::Hotkey(_, chord) = trigger
            && app.state::<Preferences>().shortcuts().global_switch() != Some(chord)
        {
            return;
        }
        if control.quitting.load(Ordering::Acquire) || !gate.start(trigger, &control.cancel) {
            return;
        }
    }
    // A tray menu temporarily owns the foreground until it closes.
    let origin =
        (!matches!(trigger, Trigger::Tray)).then(|| unsafe { GetForegroundWindow() } as usize);
    tauri::async_runtime::spawn(async move {
        let result = session(&app, requested, origin).await;
        let state = app.state::<Control>();
        if let Err(e) = result
            && !e.is_empty()
        {
            state.notice(e);
        }
        *state.wifi_state.lock().unwrap() = None;
        state.switch.lock().unwrap().finish();
        app.state::<crate::link::Link>().notify.notify_one();
    });
}

async fn session(
    app: &AppHandle,
    requested: Option<String>,
    origin: Option<usize>,
) -> Result<(), String> {
    let monitor = app.state::<Monitor>();
    let control = app.state::<Control>();
    let snapshot = monitor.snapshot();
    let candidates: Vec<_> = snapshot
        .devices
        .iter()
        .filter(|d| {
            d.status == Status::Online
                && matches!(d.transport, Transport::Usb | Transport::Wireless)
                && d.transport_id.is_some()
        })
        .collect();
    let key = requested
        .or(snapshot.selected)
        .or_else(|| {
            if candidates.len() == 1 {
                Some(candidates[0].key())
            } else {
                None
            }
        })
        .ok_or("请先在设备管理中选择一台已授权的设备")?;
    let target = candidates
        .into_iter()
        .find(|d| d.key() == key)
        .ok_or("目标设备已离线，请重新选择")?;

    let name = format!(
        "{} {}",
        target.manufacturer.as_deref().unwrap_or(""),
        target.model.as_deref().unwrap_or("Android")
    )
    .trim()
    .to_owned();
    monitor.select(Some(key.clone()))?;
    let wireless = target.transport == Transport::Wireless;
    let logging = control.switch.lock().unwrap().history.is_some();
    let preparing = logging.then(Instant::now);
    let tx = match crate::link::prepare(app, &key, logging).await {
        Ok(tx) => tx,
        Err(error) if error.is_empty() => return Err(error),
        Err(error) => {
            let Some(preparing) = preparing else {
                return Err(error);
            };
            let reason = match error.as_str() {
                "控制连接超时，请检查设备和网络" => "控制连接超时，请检查设备和网络",
                "设备已断开或切换" => "设备已断开或切换",
                _ => "输入通道建立失败",
            };
            let summary = SessionSummary::new(preparing.elapsed(), wireless, reason, None, None);
            if !control.record(summary).await {
                return Err("控制记录无法保存，本次仅在内存中保留".into());
            }
            return Err(error);
        }
    };
    let started = logging.then(Instant::now);
    let cancel = control.cancel.clone();
    let capture_monitor = monitor.inner().clone();
    let options = app
        .state::<Preferences>()
        .input_options(None)
        .map_err(|e| e.to_string())?;
    let wake = options.wake;
    let idle_limit = options
        .idle_return
        .then(|| Duration::from_secs(options.idle_seconds.into()));
    let (entered, entry) = tokio::sync::oneshot::channel();
    let (end, stop) = tokio::sync::oneshot::channel();
    let mut entered = Some(entered);
    let power = if options.root_wifi && wireless {
        let id = target.transport_id.unwrap();
        let handle = app.clone();
        Some(tauri::async_runtime::spawn(async move {
            if entry.await.is_err() {
                return;
            }
            let control = handle.state::<Control>();
            let Ok(adb) = rustinput_adb::locate(&control.root, &control.settings) else {
                return;
            };
            *control.wifi_state.lock().unwrap() = Some("正在检查 Root 权限");
            if rustinput_adb::power::hold(&adb, id, stop, |mode| {
                *control.wifi_state.lock().unwrap() = Some(match mode {
                    rustinput_adb::power::Power::Active => "Wi-Fi 省电已临时关闭",
                    rustinput_adb::power::Power::AlreadyOff => "Wi-Fi 省电原本已关闭",
                });
            })
            .await
            .is_err()
            {
                *control.wifi_state.lock().unwrap() = Some("无线低延迟模式不可用");
                control.notice(
                    "无线低延迟模式不可用或已中断，请检查 Root 授权和 Wi-Fi 省电状态。".into(),
                );
            }
        }))
    } else {
        None
    };
    let keys = app.state::<Preferences>().shortcuts();
    // The captured session always needs its local return chord.
    let hint = crate::hotkeys::label(keys.device);
    let outbound = tx.clone();
    let (done, finished) = tokio::sync::oneshot::channel();
    let capture_key = key.clone();
    let recovering = app
        .state::<crate::link::Link>()
        .metrics
        .lock()
        .unwrap()
        .recovering
        .clone();
    tauri::async_runtime::spawn_blocking(move || {
        let monitor = capture_monitor;
        let key = capture_key;
        if origin.is_some_and(|window| {
            window == 0 || window != unsafe { GetForegroundWindow() } as usize
        }) {
            let _ = done.send(Err("切换期间前台窗口已改变，已取消控制"));
            return;
        }
        if cancel.load(Ordering::Acquire)
            || outbound.is_closed()
            || monitor.suspended()
            || !monitor.is_selected(&key)
        {
            let _ = done.send(Ok(CaptureEnd::Inactive));
            return;
        }
        let mut strip = match ControlStrip::open(&name, &hint) {
            Ok(strip) => strip,
            Err(error) => {
                let _ = done.send(Err(error));
                return;
            }
        };
        let tx = outbound;
        let mut check = Instant::now();
        let mut active = !monitor.suspended() && monitor.is_selected(&key);
        // Dropping the receiver on any exit revokes an in-flight activation.
        let (ack, mut attached) = tokio::sync::oneshot::channel();
        let mut activation = Some(Report::Activate(wake, ack));
        let outcome = capture(
            &mut strip,
            (keys.device.mods, keys.device.vk),
            keys.android().map(|c| (c.mods, c.vk)),
            idle_limit,
            &recovering,
            || {
                if check.elapsed().as_millis() >= 100 {
                    active = monitor.is_selected(&key);
                    check = Instant::now();
                }
                if !active
                    || monitor.suspended()
                    || tx.is_closed()
                    || cancel.load(Ordering::Acquire)
                {
                    return false;
                }
                // Only start the optional power worker after Android has
                // acknowledged the foreground session.
                if entered.is_some()
                    && attached.try_recv().is_ok()
                    && let Some(signal) = entered.take()
                {
                    let _ = signal.send(());
                }
                true
            },
            |event| {
                if cancel.load(Ordering::Acquire) {
                    return false;
                }
                tx.try_send(match event {
                    Event::Entered => {
                        let Some(activate) = activation.take() else {
                            return false;
                        };
                        if monitor.suspended() || !monitor.is_selected(&key) {
                            return false;
                        }
                        activate
                    }
                    Event::Return => return true,
                    Event::Navigation(n) => Report::Navigation([n]),
                    Event::Mouse(bytes) => Report::Mouse(bytes),
                    Event::Keyboard(bytes) => Report::Keyboard(bytes),
                })
                .is_ok()
            },
        );
        // Local control has already returned. Cancel any pending activation
        // and let the transport release immediately while this HWND slides out.
        drop(attached);
        drop(entered);
        drop(end);
        drop(tx);
        let _ = done.send(outcome);
        strip.slide_out();
    });
    let result = finished.await.unwrap_or(Err("输入线程已停止"));
    let (failure, peak_ms, recovered, tablet_gaps) = {
        let link = app.state::<crate::link::Link>();
        let mut metrics = link.metrics.lock().unwrap();
        (
            metrics.failure,
            metrics.peak_ms.take(),
            metrics.recovered,
            metrics.tablet_gaps,
        )
    };
    let summary = started.map(|start| {
        let reason = match result {
            Ok(CaptureEnd::Shortcut) => "快捷键返回",
            Ok(CaptureEnd::Idle) => "达到空闲时长",
            Ok(CaptureEnd::FocusLost) => "控制窗口失去焦点",
            _ if control.cancel.load(Ordering::Acquire) => "已停止控制",
            _ if monitor.suspended() || !monitor.is_selected(&key) => "设备已断开或切换",
            _ if tx.is_closed() => failure.unwrap_or("设备连接已断开"),
            Err(message) => message,
            Ok(CaptureEnd::Inactive) => "已停止控制",
        };
        let mut entry = SessionSummary::new(start.elapsed(), wireless, reason, failure, peak_ms);
        entry.recovered = recovered;
        entry.tablet_gaps = tablet_gaps;
        entry
    });
    // FIFO release follows all accepted reports, even on focus loss or queue saturation.
    let released = tx.send(Report::Release).await;
    if let Some(worker) = power {
        let _ = worker.await;
    }
    if let Some(mut summary) = summary {
        let wifi = match *control.wifi_state.lock().unwrap() {
            Some("正在检查 Root 权限") => Some("未确认 Wi-Fi 省电状态"),
            state => state,
        };
        summary.wifi = wifi.map(str::to_owned);
        if !control.record(summary).await {
            return Err("控制记录无法保存，本次仅在内存中保留".into());
        }
    }
    if released.is_err() {
        return Err(failure.unwrap_or("设备连接已断开").into());
    }
    result.map(|_| ()).map_err(str::to_owned)
}

#[test]
fn stop_or_queued_hotkey_cannot_reenter_a_finished_session() {
    let cancel = AtomicBool::new(false);
    let mut gate = SwitchGate::default();
    let first = Instant::now();
    let hotkey = |at| Trigger::Hotkey(at, Shortcuts::default().device);
    assert!(gate.last_request.is_none());
    assert!(gate.start(hotkey(first), &cancel));
    assert!(!gate.start(Trigger::Dashboard, &cancel));
    assert!(!cancel.load(Ordering::Acquire));
    assert!(!gate.start(hotkey(Instant::now()), &cancel));
    assert!(cancel.load(Ordering::Acquire));
    gate.finish();
    let returned = gate.returned.unwrap();
    assert!(!gate.start(hotkey(first), &cancel));
    assert!(!gate.start(hotkey(returned + Duration::from_millis(210)), &cancel));
    assert_eq!(gate.last_request, Some("全局快捷键"));
    assert!(gate.start(hotkey(returned + Duration::from_millis(310)), &cancel));
    assert!(!cancel.load(Ordering::Acquire));
    gate.finish();
    assert!(gate.start(Trigger::Dashboard, &cancel));
    assert_eq!(gate.last_request, Some("键鼠转发"));
    gate.finish();
    assert!(gate.start(Trigger::Tray, &cancel));
    assert_eq!(gate.last_request, Some("托盘菜单"));
}
