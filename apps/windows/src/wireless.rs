use crate::control::Control;
use rustinput_adb::wireless;
use rustinput_core::monitor::Monitor;
use rustinput_device::Transport;
use tauri::{Manager, State};

#[tauri::command]
pub async fn wireless_services(
    app: tauri::AppHandle,
    control: State<'_, Control>,
) -> Result<Vec<(String, String)>, String> {
    let restore = app.state::<crate::restore::Restore>();
    let _guard = restore.gate.lock().await;
    if app.state::<Monitor>().suspended() {
        return Err("请先启动 ADB".into());
    }
    let adb = rustinput_adb::locate(&control.root, &control.settings).map_err(|e| e.to_string())?;
    wireless::discover(&adb).await.map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn wireless_action(
    app: tauri::AppHandle,
    control: State<'_, Control>,
    monitor: State<'_, Monitor>,
    operation: String,
    address: String,
    code: Option<String>,
) -> Result<(), String> {
    if control.busy() {
        return Err("请先停止控制".into());
    }
    let adb = rustinput_adb::locate(&control.root, &control.settings).map_err(|e| e.to_string())?;
    let restore = app.state::<crate::restore::Restore>();
    let _guard = restore.gate.lock().await;
    if monitor.suspended() {
        return Err("请先启动 ADB".into());
    }
    match operation.as_str() {
        "pair" => wireless::pair(&adb, &address, code.as_deref().unwrap_or("")).await,
        "connect" => wireless::connect(&adb, &address).await,
        "disconnect" => {
            if !monitor
                .snapshot()
                .devices
                .iter()
                .any(|d| d.transport == Transport::Wireless && d.serial == address)
            {
                return Err("无线端点已变化，请刷新".into());
            }
            wireless::disconnect(&adb, &address).await
        }
        _ => return Err("不支持的操作".into()),
    }
    .map_err(|e| e.to_string())?;
    monitor.refresh();
    if operation == "connect" {
        let list = rustinput_adb::devices(&adb)
            .await
            .map_err(|e| e.to_string())?;
        let services = wireless::services(&adb).await.unwrap_or_default();
        let d = list
            .iter()
            .find(|d| d.serial == address && d.status == rustinput_device::Status::Online)
            .or_else(|| {
                list.iter().find(|d| {
                    d.status == rustinput_device::Status::Online
                        && services.iter().any(|s| {
                            s.address == address
                                && s.kind == "connect"
                                && d.serial
                                    .starts_with(&format!("{}._adb-tls-connect.", s.instance))
                        })
                })
            });
        if let Some(d) = d {
            for _ in 0..25 {
                if monitor.select(Some(d.key())).is_ok() {
                    crate::restore::remember(&app, d)
                        .await
                        .map_err(|e| e.to_string())?;
                    restore.reset(false);
                    return Ok(());
                }
                tokio::time::sleep(std::time::Duration::from_millis(120)).await;
            }
        }
        return Err("连接请求已发送，请在设备管理中选择已授权的设备以记住它".into());
    }
    if operation == "disconnect"
        && app
            .state::<rustinput_core::Preferences>()
            .last_wireless()
            .is_some_and(|t| {
                t.address == address
                    || t.instance
                        .is_some_and(|s| address.starts_with(&format!("{s}.")))
            })
    {
        restore.reset(true);
    }
    Ok(())
}
