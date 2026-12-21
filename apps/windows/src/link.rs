//! A single prepared transport for the selected device. It never captures input.
use crate::control::Control;
use rustinput_connection::usb::{self, Report, Sender};
use rustinput_core::{Preferences, monitor::Monitor};
use std::{
    sync::{
        Mutex,
        atomic::{AtomicBool, AtomicU64, Ordering::*},
    },
    time::Duration,
};
use tauri::{AppHandle, Manager};
use tokio::{
    sync::{Notify, oneshot},
    time::{sleep, timeout},
};

#[derive(Default)]
pub struct Link {
    ready: Mutex<Option<(String, Sender<Report>)>>,
    pub rtt: Mutex<Option<(String, std::time::Instant, f64)>>,
    pub epoch: AtomicU64,
    pub running: AtomicBool,
    pub notify: Notify,
}
impl Link {
    pub fn sender(&self, key: &str) -> Option<Sender<Report>> {
        self.ready
            .lock()
            .unwrap()
            .as_ref()
            .filter(|(k, tx)| k == key && !tx.is_closed())
            .map(|(_, tx)| tx.clone())
    }
}

#[tauri::command]
pub fn input_options(
    app: AppHandle,
    change: Option<rustinput_core::InputOptions>,
) -> Result<(rustinput_core::InputOptions, bool), String> {
    if change.is_some() && app.state::<Control>().busy() {
        return Err("请先返回电脑".into());
    }
    let prefs = app.state::<Preferences>();
    let before = prefs.input_options(None).map_err(|e| e.to_string())?;
    let options = match change {
        Some(next) => prefs.input_options(Some(next)).map_err(|e| e.to_string())?,
        None => before,
    };
    let link = app.state::<Link>();
    // Editing the idle timeout must not retry a previously failed tunnel.
    if options.quick != before.quick {
        link.epoch.fetch_add(1, Release);
        link.notify.notify_one();
    }
    let prepared = app
        .state::<Monitor>()
        .snapshot()
        .selected
        .is_some_and(|key| link.sender(&key).is_some());
    Ok((options, prepared))
}

pub async fn run(app: AppHandle) {
    let link = app.state::<Link>();
    let monitor = app.state::<Monitor>();
    let control = app.state::<Control>();
    let prefs = app.state::<Preferences>();
    let mut attempted = None;
    loop {
        if control.quitting.load(Acquire) {
            return;
        }
        let snapshot = monitor.snapshot();
        let wanted = || {
            !monitor.suspended()
                && ((control.busy() && !control.cancel.load(Acquire))
                    || prefs.input_options(None).is_ok_and(|p| p.quick))
        };
        let target = snapshot.devices.iter().find(|d| {
            Some(d.key()) == snapshot.selected
                && d.status == rustinput_device::Status::Online
                && matches!(
                    d.transport,
                    rustinput_device::Transport::Usb | rustinput_device::Transport::Wireless
                )
        });
        let Some((key, id)) = target
            .filter(|_| wanted())
            .and_then(|d| Some((d.key(), d.transport_id?)))
        else {
            tokio::select! {_=link.notify.notified()=>{},_=sleep(Duration::from_millis(500))=>{}}
            continue;
        };
        let attempt = (key.clone(), id, link.epoch.load(Acquire));
        if attempted.as_ref() == Some(&attempt) {
            tokio::select! {_=link.notify.notified()=>{},_=sleep(Duration::from_millis(500))=>{}}
            continue;
        }
        attempted = Some(attempt);
        let current = || {
            !control.quitting.load(Acquire)
                && monitor.snapshot().selected.as_ref() == Some(&key)
                && wanted()
        };
        let Ok(adb) = rustinput_adb::locate(&control.root, &control.settings) else {
            sleep(Duration::from_secs(1)).await;
            continue;
        };
        let apk = control.root.join("kynk-server.apk");
        // Buffer short bursts while Android registers the new devices.
        let (tx, rx) = usb::channel(1024);
        link.running.store(true, Release);
        let (ready, rx_ready) = oneshot::channel();
        let session = usb::run_measured(
            &adb,
            id,
            &apk,
            rx,
            move || {
                let _ = ready.send(());
            },
            |elapsed| {
                *link.rtt.lock().unwrap() = Some((
                    key.clone(),
                    std::time::Instant::now(),
                    elapsed.as_secs_f64() * 1000.0,
                ));
            },
        );
        tokio::pin!(session);
        // Always drive the tunnel to completion so its forward and APK are cleaned up.
        let outcome = tokio::select! {
            result=&mut session=>result,
            signal=rx_ready=>{
                if signal.is_ok() && current(){

                    *link.ready.lock().unwrap()=Some((key.clone(),tx.clone()));
                }
                loop{
                    tokio::select!{
                        result=&mut session=>break result,
                        _=sleep(Duration::from_millis(180))=>{},
                        _=link.notify.notified()=>{}
                    }
                    if !current() || tx.is_closed(){
                        *link.ready.lock().unwrap()=None;
                        drop(tx);
                        break session.await;
                    }
                }
            }
        };
        *link.ready.lock().unwrap() = None;
        *link.rtt.lock().unwrap() = None;
        link.running.store(false, Release);
        if outcome.is_err() && current() {
            control.notice("输入通道已断开，已暂停重试。请检查设备后再次切入。".into());
        }
    }
}

pub async fn prepare(app: &AppHandle, key: &str) -> Result<Sender<Report>, String> {
    let link = app.state::<Link>();
    let control = app.state::<Control>();
    let monitor = app.state::<Monitor>();
    if link.sender(key).is_none() {
        link.epoch.fetch_add(1, Release);
    }
    link.notify.notify_one();
    timeout(Duration::from_secs(10), async {
        loop {
            if control.cancel.load(Acquire) || control.quitting.load(Acquire) {
                return Err(String::new());
            }
            if monitor.suspended() || monitor.snapshot().selected.as_deref() != Some(key) {
                return Err("设备已断开或切换".into());
            }
            if let Some(tx) = link.sender(key) {
                let (ack, reply) = oneshot::channel();
                if tx.send(Report::Check(ack)).await.is_ok() && reply.await.is_ok() {
                    return Ok(tx);
                }
            }
            sleep(Duration::from_millis(15)).await;
        }
    })
    .await
    .map_err(|_| "控制连接超时，请检查设备和网络".to_string())?
}
