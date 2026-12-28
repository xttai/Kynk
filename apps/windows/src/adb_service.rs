use crate::{
    Monitor, audio::AudioState, control::Control, copy_text::CopyState, link::Link,
    restore::Restore,
};
use std::{sync::atomic::Ordering::Acquire, time::Duration};
use tauri::{AppHandle, Manager};
use tokio::time::{sleep, timeout};

fn pause(monitor: &Monitor, link: &Link, restore: &Restore) {
    monitor.suspend(true);
    link.notify.notify_one();
    restore.wake.notify_one();
}

// Only called on the exit worker, never on close-to-tray. Give input, power
// restoration, audio, clipboard, wireless actions and forward removal time to finish.
pub fn shutdown(app: &AppHandle) {
    let monitor = app.state::<Monitor>();
    let link = app.state::<Link>();
    let restore = app.state::<Restore>();
    let control = app.state::<Control>();
    let copy = app.state::<CopyState>();
    let audio = app.state::<AudioState>();
    audio.stop();
    pause(&monitor, &link, &restore);
    let deadline = std::time::Instant::now() + Duration::from_secs(4);
    while std::time::Instant::now() < deadline {
        if !monitor.suspended() {
            pause(&monitor, &link, &restore);
        }
        if monitor.snapshot().mode == "paused"
            && !control.busy()
            && !link.running.load(Acquire)
            && !copy.running()
            && !audio.running()
            && restore.gate.try_lock().is_ok()
        {
            break;
        }
        std::thread::sleep(Duration::from_millis(40));
    }
    if let Err(e) = rustinput_adb::service::shutdown_bundled(&control.root) {
        eprintln!("Kynk: failed to stop bundled ADB: {e}");
    }
}

#[tauri::command]
pub async fn set_adb(app: AppHandle, enabled: bool) -> Result<String, String> {
    let restore = app.state::<Restore>();
    let _guard = restore.gate.lock().await;
    let monitor = app.state::<Monitor>();
    let control = app.state::<Control>();
    let link = app.state::<Link>();
    if control.quitting.load(Acquire) {
        return Err("Kynk 正在退出".into());
    }
    if enabled {
        monitor.suspend(false);
        link.epoch
            .fetch_add(1, std::sync::atomic::Ordering::Release);
        link.notify.notify_one();
        restore.wake.notify_one();
        return Ok("已恢复设备检测".into());
    }
    if control.busy() || app.state::<CopyState>().running() || app.state::<AudioState>().running() {
        return Err("请先停止控制、音频转发和双向复制粘贴".into());
    }
    pause(&monitor, &link, &restore);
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
