use rustinput_connection::usb::Report;
use rustinput_core::monitor::Monitor;
use rustinput_device::{Status, Transport};
use rustinput_input::capture::{Event, capture};
use std::{
    path::PathBuf,
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, Ordering},
    },
};

pub struct Control {
    pub wifi_state: Mutex<Option<&'static str>>,
    pub last_return: Mutex<Option<std::time::Instant>>,
    pub root: PathBuf,
    pub settings: PathBuf,
    pub quitting: AtomicBool,
    pub message: Mutex<Option<String>>,
    pub running: AtomicBool,
    pub cancel: Arc<AtomicBool>,
}

use rustinput_core::Preferences;
use tauri::{AppHandle, Manager};
impl Control {
    pub fn busy(&self) -> bool {
        self.running.load(Ordering::Acquire)
    }
    pub fn stop(&self) {
        self.cancel.store(true, Ordering::Release);
    }
    pub fn notice(&self, e: String) {
        *self.message.lock().unwrap() = Some(e);
    }
}

#[tauri::command]
pub fn control_status(
    control: tauri::State<Control>,
    link: tauri::State<crate::link::Link>,
) -> (
    bool,
    Option<String>,
    Option<(String, f64)>,
    Option<&'static str>,
) {
    let rtt = link
        .rtt
        .lock()
        .unwrap()
        .as_ref()
        .filter(|(_, at, _)| at.elapsed().as_millis() < 1500)
        .map(|(key, _, ms)| (key.clone(), *ms));
    (
        control.busy(),
        control.message.lock().unwrap().take(),
        rtt,
        *control.wifi_state.lock().unwrap(),
    )
}
#[tauri::command]
pub fn stop_control(control: tauri::State<Control>) {
    control.stop();
}
#[tauri::command]
pub fn start_control(app: AppHandle, key: String) {
    launch(app, Some(key));
}

pub fn toggle(app: AppHandle) {
    let state = app.state::<Control>();
    if state
        .last_return
        .lock()
        .unwrap()
        .is_some_and(|t| t.elapsed() < std::time::Duration::from_millis(90))
    {
        return;
    }
    if state.busy() {
        *state.last_return.lock().unwrap() = Some(std::time::Instant::now());
        state.stop();
    } else {
        launch(app, None);
    }
}

pub fn launch(app: AppHandle, requested: Option<String>) {
    if app.state::<Monitor>().suspended() {
        return;
    }
    let control = app.state::<Control>();
    if control.quitting.load(Ordering::Acquire) || control.running.swap(true, Ordering::AcqRel) {
        return;
    }
    control.cancel.store(false, Ordering::Release);
    tauri::async_runtime::spawn(async move {
        let result = session(&app, requested).await;
        let state = app.state::<Control>();
        if let Err(e) = result
            && !e.is_empty()
        {
            state.notice(e);
        }
        *state.wifi_state.lock().unwrap() = None;
        state.running.store(false, Ordering::Release);
        app.state::<crate::link::Link>().notify.notify_one();
    });
}

async fn session(app: &AppHandle, requested: Option<String>) -> Result<(), String> {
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
    let tx = crate::link::activate(app, &key).await?;
    let cancel = control.cancel.clone();
    let monitor = monitor.inner().clone();
    let options = app
        .state::<Preferences>()
        .input_options(None)
        .map_err(|e| e.to_string())?;
    let wake = options.wake;
    let (entered, entry) = tokio::sync::oneshot::channel();
    let (end, stop) = tokio::sync::oneshot::channel();
    let mut entered = Some(entered);
    let power = if options.root_wifi && target.transport == Transport::Wireless {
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
    let hint = crate::hotkeys::label(keys.device);
    let handle = app.clone();
    let outbound = tx.clone();
    let result = tauri::async_runtime::spawn_blocking(move || {
        let tx = outbound;
        let mut check = std::time::Instant::now();
        let mut active = true;
        let live = tx.clone();
        capture(
            &name,
            (keys.device.mods, keys.device.vk),
            [keys.back, keys.home, keys.recent].map(|c| (c.mods, c.vk)),
            &hint,
            move || {
                if check.elapsed().as_millis() >= 100 {
                    active = monitor.snapshot().selected.as_ref() == Some(&key);
                    check = std::time::Instant::now();
                }
                active && !live.is_closed() && !cancel.load(Ordering::Acquire)
            },
            |event| {
                if matches!(&event, Event::Entered)
                    && !handle.state::<Control>().cancel.load(Ordering::Acquire)
                {
                    if let Some(signal) = entered.take() {
                        let _ = signal.send(());
                    }
                }
                tx.try_send(match event {
                    Event::Entered
                        if wake && !handle.state::<Control>().cancel.load(Ordering::Acquire) =>
                    {
                        Report::Wake
                    }
                    Event::Entered => return true,
                    Event::Return => {
                        *handle.state::<Control>().last_return.lock().unwrap() =
                            Some(std::time::Instant::now());
                        return true;
                    }
                    Event::Navigation(n) => Report::Navigation([n]),
                    Event::Mouse(bytes) => Report::Mouse(bytes),
                    Event::Keyboard(bytes) => Report::Keyboard(bytes),
                })
                .is_ok()
            },
        )
    })
    .await;
    // FIFO release follows all accepted reports, even on focus loss or queue saturation.
    drop(end);
    let released = tx.send(Report::Release).await;
    if let Some(worker) = power {
        let _ = worker.await;
    }
    if released.is_err() {
        return Err("设备连接已断开".into());
    }
    result
        .map_err(|_| "输入线程已停止".to_string())?
        .map_err(str::to_owned)
}
