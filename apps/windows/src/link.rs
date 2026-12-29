//! A single prepared transport for the selected device. It never captures input.
use crate::control::Control;
use rustinput_connection::usb::{self, Observation, Report, Sender};
use rustinput_core::{Preferences, monitor::Monitor};
use std::{
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, AtomicU64, Ordering::*},
    },
    time::Duration,
};
use tauri::{AppHandle, Manager};
use tokio::{
    sync::{Notify, oneshot},
    time::{sleep, timeout},
};

const DISCONNECTED: &str = "输入通道已断开，已暂停重试。请检查设备后再次切入。";

#[derive(Default)]
pub struct Metrics {
    pub recent: Option<(String, std::time::Instant, f64)>,
    pub peak_ms: Option<f64>,
    pub failure: Option<&'static str>,
    pub recovered: u32,
    pub tablet_gaps: u32,
    pub recovering: Arc<AtomicBool>,
}

impl Metrics {
    fn record(&mut self, key: &str, event: Observation) {
        self.failure = Some(match event {
            Observation::RoundTrip(elapsed) => {
                let ms = elapsed.as_secs_f64() * 1000.0;
                if let Some(peak) = self.peak_ms.as_mut() {
                    *peak = peak.max(ms);
                }
                self.recent = Some((key.to_owned(), std::time::Instant::now(), ms));
                return;
            }
            Observation::HeartbeatTimeout => "输入心跳超时（900 毫秒）",
            Observation::WirelessRecoveryFailed => "无线输入通道 5 秒内未恢复，已返回电脑",
            Observation::Recovering => {
                self.recovering.store(true, Release);
                return;
            }
            Observation::Recovered { tablet_gap } => {
                self.recovering.store(false, Release);
                if self.peak_ms.is_some() {
                    self.recovered += 1;
                    self.tablet_gaps += u32::from(tablet_gap);
                }
                return;
            }
            Observation::ActivationTimeout => "安卓键鼠接入超时（1200 毫秒）",
            Observation::WriteTimeout => "输入通道写入超时（300 毫秒）",
            Observation::InvalidReply => "安卓输入服务回复异常",
            Observation::Closed => "ADB 输入通道中断",
        });
    }
}

#[derive(Default)]
pub struct Link {
    ready: Mutex<Option<(String, Sender<Report>)>>,
    pub metrics: Mutex<Metrics>,
    pub epoch: AtomicU64,
    failed_epoch: AtomicU64,
    changed: Notify,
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

    // Only one foreground control request can be pending. A failed start
    // must unblock that request without poisoning the next manual retry.
    async fn wait_ready(
        &self,
        key: &str,
        epoch: u64,
        check: impl Fn() -> Result<(), String>,
    ) -> Result<Sender<Report>, String> {
        loop {
            check()?;
            if let Some(tx) = self.sender(key) {
                return Ok(tx);
            }
            if self.failed_epoch.load(Acquire) == epoch {
                return Err(DISCONNECTED.into());
            }
            tokio::select! {
                _ = self.changed.notified() => {},
                // Also observe cancellation and selection changes without a link event.
                _ = sleep(Duration::from_millis(60)) => {},
            }
        }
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
    let mut selection = monitor.watch_selection();
    loop {
        if control.quitting.load(Acquire) {
            return;
        }
        let wanted = || {
            !monitor.suspended()
                && ((control.busy() && !control.cancel.load(Acquire))
                    || prefs.input_options(None).is_ok_and(|p| p.quick))
        };
        // Start, enabling quick switch, resuming ADB and quit all signal this
        // worker. In normal idle mode there is no reason to poll the device list.
        if !wanted() {
            link.notify.notified().await;
            continue;
        }
        let snapshot = monitor.snapshot();
        let target = snapshot.devices.iter().find(|d| {
            Some(d.key()) == snapshot.selected
                && d.status == rustinput_device::Status::Online
                && matches!(
                    d.transport,
                    rustinput_device::Transport::Usb | rustinput_device::Transport::Wireless
                )
        });
        let Some((key, id, wireless)) = target.and_then(|d| {
            Some((
                d.key(),
                d.transport_id?,
                d.transport == rustinput_device::Transport::Wireless,
            ))
        }) else {
            // Selecting the same online device again is a fresh request.
            attempted = None;
            tokio::select! {_=link.notify.notified()=>{},_=selection.changed()=>{}}
            continue;
        };
        let epoch = link.epoch.load(Acquire);
        let attempt = (key.clone(), id, epoch);
        if attempted.as_ref() == Some(&attempt) {
            tokio::select! {_=link.notify.notified()=>{},_=selection.changed()=>{}}
            continue;
        }
        attempted = Some(attempt);
        let current = || !control.quitting.load(Acquire) && monitor.is_selected(&key) && wanted();
        let Ok(adb) = rustinput_adb::locate(&control.root, &control.settings) else {
            link.failed_epoch.store(epoch, Release);
            link.changed.notify_one();
            continue;
        };
        if !current() {
            continue;
        }
        let apk = control.root.join("kynk-server.apk");
        // Buffer short bursts while Android registers the new devices.
        let (tx, rx) = usb::channel(1024);
        link.running.store(true, Release);
        let (ready, rx_ready) = oneshot::channel();
        *link.metrics.lock().unwrap() = Metrics::default();
        let session = usb::run_observed(
            &adb,
            id,
            &apk,
            rx,
            wireless,
            move || {
                let _ = ready.send(());
            },
            |event| link.metrics.lock().unwrap().record(&key, event),
        );
        tokio::pin!(session);
        // Always drive the tunnel to completion so its forward and APK are cleaned up.
        let outcome = tokio::select! {
            result=&mut session=>result,
            signal=rx_ready=>{
                if signal.is_ok() && current(){
                    *link.ready.lock().unwrap()=Some((key.clone(),tx.clone()));
                    link.changed.notify_one();
                }
                loop{
                    tokio::select!{
                        result=&mut session=>break result,
                        _=selection.changed()=>{},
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
        link.metrics.lock().unwrap().recent = None;
        link.running.store(false, Release);
        if outcome.is_err() && current() && link.epoch.load(Acquire) == epoch {
            link.failed_epoch.store(epoch, Release);
            link.changed.notify_one();
            let cause = link.metrics.lock().unwrap().failure.unwrap_or(DISCONNECTED);
            control.notice(cause.into());
        }
    }
}

pub async fn prepare(app: &AppHandle, key: &str, logging: bool) -> Result<Sender<Report>, String> {
    let link = app.state::<Link>();
    let control = app.state::<Control>();
    let monitor = app.state::<Monitor>();
    timeout(Duration::from_secs(10), async {
        let check = || {
            if control.cancel.load(Acquire) || control.quitting.load(Acquire) {
                return Err(String::new());
            }
            if monitor.suspended() || !monitor.is_selected(key) {
                return Err("设备已断开或切换".into());
            }
            Ok(())
        };
        check()?;
        let tx = match link.sender(key) {
            Some(tx) => tx,
            None => {
                let epoch = link.epoch.fetch_add(1, AcqRel).wrapping_add(1);
                link.notify.notify_one();
                link.wait_ready(key, epoch, check).await?
            }
        };
        let (ack, reply) = oneshot::channel();
        tx.send(Report::Check(ack))
            .await
            .map_err(|_| DISCONNECTED)?;
        reply.await.map_err(|_| DISCONNECTED)?;
        check()?;
        // A prepared channel may have spent hours idle since its last use.
        let mut metrics = link.metrics.lock().unwrap();
        metrics.recovering.store(false, Release);
        metrics.recovered = 0;
        metrics.tablet_gaps = 0;
        metrics.peak_ms = logging.then(|| metrics.recent.as_ref().map_or(0.0, |(_, _, ms)| *ms));
        Ok(tx)
    })
    .await
    .map_err(|_| "控制连接超时，请检查设备和网络".to_string())?
}

#[test]
fn heartbeat_peak_survives_recovery_and_failure() {
    let mut metrics = Metrics::default();
    metrics.record("test", Observation::RoundTrip(Duration::from_millis(500)));
    assert!(metrics.peak_ms.is_none());
    metrics.record("test", Observation::Recovered { tablet_gap: true });
    assert_eq!((metrics.recovered, metrics.tablet_gaps), (0, 0));
    metrics.peak_ms = Some(0.0);
    for tablet_gap in [true, false] {
        metrics.record("test", Observation::Recovering);
        assert!(metrics.recovering.load(Acquire));
        metrics.record("test", Observation::Recovered { tablet_gap });
        assert!(!metrics.recovering.load(Acquire));
    }
    assert_eq!((metrics.recovered, metrics.tablet_gaps), (2, 1));
    for ms in [2, 268, 4] {
        metrics.record("test", Observation::RoundTrip(Duration::from_millis(ms)));
    }
    assert_eq!(metrics.recent.as_ref().unwrap().2, 4.0);
    metrics.record("test", Observation::HeartbeatTimeout);
    assert_eq!(metrics.peak_ms, Some(268.0));
    assert_eq!(metrics.failure, Some("输入心跳超时（900 毫秒）"));
}

#[tokio::test]
async fn failed_attempt_unblocks_waiter_and_allows_a_fresh_retry() {
    let link = Link::default();
    let fail = async {
        tokio::task::yield_now().await;
        link.failed_epoch.store(1, Release);
        link.changed.notify_one();
    };
    let (result, ()) = tokio::join!(link.wait_ready("target", 1, || Ok(())), fail);
    assert_eq!(result.unwrap_err(), DISCONNECTED);
    let (tx, _rx) = usb::channel(2);
    let connect = async {
        tokio::task::yield_now().await;
        *link.ready.lock().unwrap() = Some(("target".into(), tx));
        link.changed.notify_one();
    };
    let (result, ()) = tokio::join!(link.wait_ready("target", 2, || Ok(())), connect);
    assert!(result.is_ok());
    assert!(
        link.wait_ready("target", 2, || Err("cancelled".into()))
            .await
            .is_err()
    );
}
