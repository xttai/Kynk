use crate::control::Control;
use rustinput_clipboard::{desktop, wire};
use rustinput_core::monitor::Monitor;
use rustinput_device::Status;
use std::{
    sync::atomic::{AtomicU8, Ordering::*},
    time::Duration,
};
use tauri::{AppHandle, Manager};

// Only an explicit user action may bind a session to a transport.
const OFF: u8 = 0;
const STARTING: u8 = 1;
const ACTIVE: u8 = 2;
const STOPPING: u8 = 3;
#[derive(Default)]
pub struct CopyState(AtomicU8);
impl CopyState {
    pub fn status(&self) -> u8 {
        self.0.load(Acquire)
    }
    pub fn running(&self) -> bool {
        self.status() != OFF
    }
}

#[tauri::command]
pub fn copy_text(app: AppHandle, change: Option<bool>, key: Option<String>) -> Result<u8, String> {
    let state = app.state::<CopyState>();
    match change {
        None => {}
        Some(false) => {
            let _ = state
                .0
                .try_update(AcqRel, Acquire, |s| (s != OFF).then_some(STOPPING));
        }
        Some(true) => {
            if app.state::<Monitor>().suspended() {
                return Err("请先启动 ADB".into());
            }
            let key = key.ok_or("请先选择设备")?;
            let monitor = app.state::<Monitor>();
            let id = monitor
                .snapshot()
                .devices
                .into_iter()
                .find(|d| d.key() == key && d.status == Status::Online)
                .and_then(|d| d.transport_id)
                .ok_or("设备已离线")?;
            let control = app.state::<Control>();
            let adb = rustinput_adb::locate(&control.root, &control.settings)
                .map_err(|e| e.to_string())?;
            let apk = control.root.join("kynk-server.apk");
            let owner = crate::tray::owner().ok_or("通知区域尚未准备好")?;
            if state.running() {
                return Err("请等待复制通道关闭".into());
            }
            monitor.select(Some(key.clone()))?;
            state
                .0
                .compare_exchange(OFF, STARTING, AcqRel, Acquire)
                .map_err(|_| "复制通道忙")?;
            let handle = app.clone();
            tauri::async_runtime::spawn(async move {
                let state = handle.state::<CopyState>();
                let control = handle.state::<Control>();
                let monitor = handle.state::<Monitor>();
                let enabled = || {
                    state.0.load(Acquire) == ACTIVE
                        && !control.quitting.load(Acquire)
                        && monitor.is_selected(&key)
                };
                let result = wire::connect(&adb, id, &apk, |mut link| async {
                    let mut seq = desktop::sequence();
                    let _ = state.0.compare_exchange(STARTING, ACTIVE, AcqRel, Acquire);
                    while enabled() {
                        desktop::sync_once(owner, &mut seq, &mut link, enabled).await?;
                        tokio::time::sleep(Duration::from_millis(300)).await;
                    }
                    link.close().await;
                    Ok(())
                })
                .await;
                if result.is_err() && state.0.load(Acquire) != STOPPING {
                    control
                        .notice("复制粘贴同步已停止，请检查设备连接、解锁状态及系统支持。".into());
                }
                state.0.store(OFF, Release);
            });
        }
    }
    Ok(state.status())
}
