use crate::{Monitor, control::Control, copy_text::CopyState, link::Link, restore::Restore};
use std::{sync::atomic::Ordering::Acquire, time::Duration};
use tauri::{AppHandle, Manager};
use tokio::time::{sleep, timeout};

#[tauri::command]
pub async fn set_adb(app: AppHandle, enabled: bool) -> Result<String, String> {
    let restore = app.state::<Restore>();
    let _guard = restore.gate.lock().await;
    let monitor = app.state::<Monitor>();
    let control = app.state::<Control>();
    let link = app.state::<Link>();
    if enabled {
        monitor.suspend(false);
        link.epoch
            .fetch_add(1, std::sync::atomic::Ordering::Release);
        restore.wake.notify_one();
        return Ok("已恢复设备检测".into());
    }
    if control.busy() || app.state::<CopyState>().running() {
        return Err("请先停止控制和双向复制粘贴".into());
    }
    monitor.suspend(true);
    link.notify.notify_one();
    restore.wake.notify_one();
    timeout(Duration::from_secs(12), async {
        while monitor.snapshot().mode != "paused" || link.running.load(Acquire) {
            sleep(Duration::from_millis(60)).await;
        }
    })
    .await
    .map_err(|_| "通道仍在关闭，请恢复检测后重试")?;
    let root = control.root.clone();
    let stopped =
        tauri::async_runtime::spawn_blocking(move || rustinput_adb::service::stop_bundled(&root))
            .await
            .map_err(|_| "停止 ADB 失败")?
            .map_err(|e| format!("已暂停检测，无法确认 ADB 已停止：{e}"))?;
    Ok(if stopped {
        "已停止内置 ADB"
    } else {
        "已暂停检测，其他程序的 ADB 保持运行"
    }
    .into())
}
