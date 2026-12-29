use crate::control::Control;
use rustinput_adb::wireless::{self, Service};
use rustinput_config::WirelessTarget;
use rustinput_core::{Preferences, monitor::Monitor};
use rustinput_device::{Endpoint, Status, Transport};
use std::{
    io,
    path::Path,
    sync::{
        Mutex,
        atomic::{AtomicBool, Ordering::*},
    },
    time::Duration,
};
use tauri::{AppHandle, Manager};
use tokio::sync::Notify;

#[derive(Default)]
pub struct Restore {
    pub paused: AtomicBool,
    pub wake: Notify,
    pub gate: tokio::sync::Mutex<()>,
    status: Mutex<String>,
}
impl Restore {
    pub fn reset(&self, pause: bool) {
        self.paused.store(pause, Release);
        self.wake.notify_one();
    }
}

pub fn restore_status(
    state: tauri::State<Restore>,
    prefs: tauri::State<Preferences>,
) -> (String, String, String) {
    let (name, addr) = prefs
        .last_wireless()
        .map(|t| (t.model, t.address))
        .unwrap_or_default();
    (name, addr, state.status.lock().unwrap().clone())
}

fn alias(serial: &str) -> Option<&str> {
    serial.split_once("._adb-tls-connect._tcp").map(|(s, _)| s)
}
fn online(d: &Endpoint) -> bool {
    d.transport == Transport::Wireless && d.status == Status::Online && d.transport_id.is_some()
}
async fn describe(adb: &Path, d: &Endpoint, services: &[Service]) -> io::Result<WirelessTarget> {
    let (serial, guid) =
        wireless::identity(adb, d.transport_id.ok_or(io::ErrorKind::NotFound)?).await?;
    let name = alias(&d.serial);
    let service = services.iter().find(|s| {
        s.kind != "pair"
            && (s.address == d.serial || (s.kind == "connect" && Some(s.instance.as_str()) == name))
    });
    let tls = name.is_some()
        || service
            .map(|s| s.kind == "connect")
            .unwrap_or_else(|| !d.serial.ends_with(":5555"));
    let instance = service
        .map(|s| s.instance.clone())
        .or_else(|| name.map(str::to_owned))
        .or(if tls { guid } else { None });
    Ok(WirelessTarget {
        serial,
        model: d.model.clone().unwrap_or_else(|| "Android".into()),
        address: service
            .map(|s| s.address.clone())
            .unwrap_or_else(|| d.serial.clone()),
        instance,
        tls,
    })
}

pub async fn remember(app: &AppHandle, d: &Endpoint) -> io::Result<()> {
    if !online(d) {
        return Ok(());
    }
    let control = app.state::<Control>();
    let adb = rustinput_adb::locate(&control.root, &control.settings)?;
    let services = wireless::services(&adb).await.unwrap_or_default();
    let target = describe(&adb, d, &services).await?;
    if app.state::<Monitor>().is_selected(&d.key()) {
        app.state::<Preferences>().remember(target)?;
    }
    Ok(())
}

async fn attempt(app: &AppHandle, last: &WirelessTarget) -> io::Result<()> {
    let control = app.state::<Control>();
    let monitor = app.state::<Monitor>();
    let prefs = app.state::<Preferences>();
    let state = app.state::<Restore>();
    let adb = rustinput_adb::locate(&control.root, &control.settings)?;
    let services = wireless::services(&adb).await.unwrap_or_default();
    let found = services
        .iter()
        .find(|s| s.matches(&last.serial, last.instance.as_deref(), last.tls));
    let addr = found.map_or(last.address.as_str(), |s| s.address.as_str());
    let wanted = |d: &Endpoint| {
        online(d)
            && (d.serial == addr
                || d.serial == last.address
                || alias(&d.serial).is_some_and(|n| {
                    Some(n) == last.instance.as_deref() || found.is_some_and(|s| s.instance == n)
                }))
    };
    let allowed = || {
        !state.paused.load(Acquire)
            && prefs.reconnect(None).unwrap_or(false)
            && !control.quitting.load(Acquire)
            && !control.busy()
            && monitor.snapshot().selected.is_none()
            && prefs.last_wireless().as_ref() == Some(last)
    };
    let mut list = rustinput_adb::devices(&adb).await?;
    if !list.iter().any(wanted) {
        if !allowed() {
            return Ok(());
        }
        wireless::connect(&adb, addr).await?;
        monitor.refresh();
        list = rustinput_adb::devices(&adb).await?;
    }
    let d = list
        .iter()
        .find(|d| wanted(d) && d.serial == addr)
        .or_else(|| list.iter().find(|d| wanted(d)))
        .ok_or_else(|| io::Error::other("等待设备授权或上线"))?;
    let mut verified = describe(&adb, d, &services).await?;
    if verified.serial != last.serial {
        return Err(io::Error::other("地址对应的设备已改变，未选择该设备"));
    }
    if !allowed() {
        return Ok(());
    }
    if found.is_none() {
        verified.instance = last.instance.clone();
        verified.tls = last.tls;
    }
    if alias(&verified.address).is_some() {
        verified.address = last.address.clone();
    }
    prefs.remember(verified)?;
    monitor.select_if_idle(d.key()).map_err(io::Error::other)
}

fn delay(failures: u32) -> u64 {
    (2u64 << failures.min(4)).min(30)
}

pub async fn run(app: AppHandle) {
    let state = app.state::<Restore>();
    let prefs = app.state::<Preferences>();
    let monitor = app.state::<Monitor>();
    let mut failures = 0;
    let mut seen = None;
    let mut selection = monitor.watch_selection();
    loop {
        let snapshot = monitor.snapshot();
        let selected = snapshot
            .selected
            .as_ref()
            .and_then(|key| snapshot.devices.iter().find(|d| d.key() == *key));
        let mut retry = None;
        let status = if monitor.suspended() {
            seen = None;
            "ADB 已暂停".into()
        } else if let Some(d) = selected {
            failures = 0;
            if online(d) && seen.as_ref() != snapshot.selected.as_ref() {
                let _guard = state.gate.lock().await;
                if !monitor.suspended()
                    && monitor.snapshot().selected == snapshot.selected
                    && !state.paused.load(Acquire)
                    && let Err(e) = remember(&app, d).await
                {
                    app.state::<Control>()
                        .notice(format!("无法记忆无线设备：{e}"));
                }
            }
            seen = snapshot.selected;
            if online(d) {
                "无线设备已连接"
            } else {
                "使用当前选择的设备"
            }
            .to_owned()
        } else if !prefs.reconnect(None).unwrap_or(false) {
            "自动重连已关闭".into()
        } else if state.paused.load(Acquire) {
            "已手动断开，本次运行暂停重连".into()
        } else if let Some(last) = prefs.last_wireless() {
            seen = None;
            *state.status.lock().unwrap() = "正在查找上次的无线设备…".into();
            let _guard = state.gate.lock().await;
            if monitor.suspended() {
                continue;
            }
            match attempt(&app, &last).await {
                Ok(()) => {
                    failures = 0;
                    retry = Some(1);
                    "正在确认连接".into()
                }
                Err(e) => {
                    let wait = delay(failures);
                    retry = Some(wait);
                    failures = failures.saturating_add(1);
                    format!("{e}，{wait} 秒后重试")
                }
            }
        } else {
            "首次连接或选择无线设备后自动记住".into()
        };
        *state.status.lock().unwrap() = status;
        tokio::select! {
            _=state.wake.notified()=>{failures=0;seen=None;},
            _=selection.changed()=>{},
            _=tokio::time::sleep(Duration::from_secs(retry.unwrap_or_default())),if retry.is_some()=>{}
        }
    }
}
#[test]
fn retries_are_bounded() {
    assert_eq!([0, 1, 2, 3, 4, 99].map(delay), [2, 4, 8, 16, 30, 30]);
}
