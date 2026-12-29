use rustinput_adb as adb;
use rustinput_device::{Endpoint, Status};
use serde::Serialize;
use std::{
    io,
    path::PathBuf,
    sync::{Arc, Mutex},
    time::Duration,
};
use tokio::{
    sync::{Notify, watch},
    task::JoinSet,
    time::{sleep, timeout},
};

#[derive(Default, Clone, Serialize)]
pub struct Snapshot {
    pub version: Option<String>,
    pub driver_issues: Vec<String>,
    pub mode: &'static str,
    pub error: Option<String>,
    pub devices: Vec<Endpoint>,
    pub selected: Option<String>,
    pub disconnected: usize,
    pub last_change: Option<String>,
}
#[derive(Clone, Default)]
pub struct Monitor {
    state: Arc<Mutex<Snapshot>>,
    refresh: Arc<Notify>,
    suspended: Arc<std::sync::atomic::AtomicBool>,
    changed: Arc<Notify>,
    selection: watch::Sender<()>,
}
impl Monitor {
    // Each worker has its own cursor. Changes during an async setup or
    // between checking the snapshot and awaiting will still wake it.
    pub fn watch_selection(&self) -> watch::Receiver<()> {
        self.selection.subscribe()
    }
    pub fn snapshot(&self) -> Snapshot {
        self.state.lock().unwrap().clone()
    }
    // Control, clipboard and link checks only need the current key.
    pub fn is_selected(&self, key: &str) -> bool {
        self.state.lock().unwrap().selected.as_deref() == Some(key)
    }
    pub fn refresh(&self) {
        self.refresh.notify_one();
    }
    pub fn select(&self, key: Option<String>) -> Result<(), String> {
        self.select_checked(key, false)
    }
    pub fn select_if_idle(&self, key: String) -> Result<(), String> {
        self.select_checked(Some(key), true)
    }
    fn select_checked(&self, key: Option<String>, idle: bool) -> Result<(), String> {
        let mut s = self.state.lock().unwrap();
        if idle && s.selected.is_some() {
            return Ok(());
        }
        if let Some(k) = &key
            && !s
                .devices
                .iter()
                .any(|d| d.key() == *k && d.status == Status::Online)
        {
            return Err("设备状态已变化，请重新选择".into());
        }
        if s.selected != key {
            s.selected = key;
            self.selection.send_replace(());
        }
        Ok(())
    }
    async fn refresh_drivers(&self) {
        #[cfg(windows)]
        {
            let issues = tokio::task::spawn_blocking(adb::windows::driver_issues).await;
            self.state.lock().unwrap().driver_issues = match issues {
                Ok(Ok(items)) => items,
                _ => vec!["Windows 驱动状态读取失败".into()],
            };
        }
    }
    pub fn suspended(&self) -> bool {
        self.suspended.load(std::sync::atomic::Ordering::Acquire)
    }
    pub fn suspend(&self, value: bool) {
        self.suspended
            .store(value, std::sync::atomic::Ordering::Release);
        self.changed.notify_one();
        self.selection.send_replace(());
    }
    pub async fn run(self, root: PathBuf, settings: PathBuf) {
        loop {
            if self.suspended() {
                let mut state = self.state.lock().unwrap();
                *state = Snapshot {
                    mode: "paused",
                    disconnected: state.disconnected,
                    ..Default::default()
                };
                self.selection.send_replace(());
            } else {
                tokio::select! {
                    _=self.changed.notified()=>continue,
                    _=self.monitor(&root,&settings)=>return,
                }
            }
            self.changed.notified().await;
        }
    }
    async fn monitor(&self, root: &std::path::Path, settings: &std::path::Path) {
        loop {
            self.refresh_drivers().await;
            let result = async {
                let exe = adb::locate(root, settings)?;
                let version = adb::version(&exe).await?;
                self.state.lock().unwrap().version = Some(version);
                let list = adb::devices(&exe).await?;
                self.session(exe, list).await
            }
            .await;
            let delay = if let Err(error) = result {
                let mut state = self.state.lock().unwrap();
                if state.error.as_deref() != Some(&error.to_string()) {
                    tracing::warn!(%error,"ADB unavailable");
                }
                state.mode = "error";
                state.error = Some(error.to_string());
                state.devices.clear();
                if state.selected.take().is_some() {
                    self.selection.send_replace(());
                }
                state.version = None;
                state.last_change = None;
                5
            } else {
                0
            };
            if delay > 0 {
                tokio::select! {_=sleep(Duration::from_secs(delay))=>(),_=self.refresh.notified()=>()}
            }
        }
    }
    fn replace(&self, devices: Vec<Endpoint>, mode: &'static str) {
        let mut s = self.state.lock().unwrap();
        let removed = s
            .devices
            .iter()
            .filter(|old| !devices.iter().any(|d| d.key() == old.key()))
            .count();
        let added = devices.len() + removed - s.devices.len();
        if removed + added > 0 {
            s.disconnected += removed;
            s.last_change = Some(format!("新增 {added} · 断开 {removed}"));
            tracing::info!(added, removed, "ADB endpoints changed");
        }
        if s.selected.is_some()
            && !devices
                .iter()
                .any(|d| d.status == Status::Online && Some(d.key()) == s.selected)
        {
            s.selected = None;
            self.selection.send_replace(());
        }
        if s.mode != mode {
            tracing::info!(mode, count = devices.len(), "ADB monitor ready");
        }
        s.mode = mode;
        s.error = None;
        s.devices = devices;
    }
    async fn session(&self, exe: PathBuf, initial: Vec<Endpoint>) -> io::Result<()> {
        let mut tracker = adb::Tracker::open().await.ok();
        let mut next = initial;
        if let Some(stream) = tracker.as_mut() {
            match timeout(Duration::from_secs(3), stream.next_list()).await {
                Ok(Ok(data)) => next = adb::parse_list(&data)?,
                _ => tracker = None,
            }
        }
        let mut retries = 0;
        loop {
            let mut pending = JoinSet::new();
            for endpoint in next.iter().filter(|d| d.status == Status::Online) {
                let device = endpoint.clone();
                let path = exe.clone();
                pending.spawn(async move { adb::inspect(&path, device).await });
            }
            self.replace(
                next,
                if tracker.is_some() {
                    "tracking"
                } else {
                    "polling"
                },
            );
            // Keep partial reads alive while property requests complete.
            let update = async {
                if let Some(stream) = tracker.as_mut() {
                    match stream.next_list().await {
                        Ok(list) => return adb::parse_list(&list).map(Some),
                        _ => return Err(io::Error::other("ADB 跟踪流已中断，正在重新连接")),
                    }
                }
                sleep(Duration::from_secs(3)).await;
                retries += 1;
                if retries >= 5 {
                    return Ok(None);
                }
                adb::devices(&exe).await.map(Some)
            };
            tokio::pin!(update);
            next = loop {
                tokio::select! {
                    _=self.refresh.notified()=>return Ok(()),
                    list=&mut update=>match list?{Some(devices)=>break devices,None=>return Ok(())},
                    Some(result)=pending.join_next(),if !pending.is_empty()=>{
                        if let Ok(device)=result{
                            let mut s=self.state.lock().unwrap();
                            if let Some(slot)=s.devices.iter_mut().find(|d|d.key()==device.key()){
                                *slot=device;
                            }
                        }
                    }
                }
            };
            self.refresh_drivers().await;
        }
    }
}
#[test]
fn stale_selection_is_rejected() {
    let m = Monitor::default();
    assert!(m.select(Some(String::new())).is_err());
    assert!(m.snapshot().selected.is_none());
}

#[test]
fn selection_is_invalidated_when_a_transport_disappears() {
    let monitor = Monitor::default();
    let mut link = monitor.watch_selection();
    let mut restore = monitor.watch_selection();
    let devices = adb::parse_list("fixture device transport_id:1\n").unwrap();
    let key = devices[0].key();
    monitor.replace(devices, "tracking");
    monitor.select(Some(key.clone())).unwrap();
    assert!(link.has_changed().unwrap() && restore.has_changed().unwrap());
    link.mark_unchanged();
    monitor.select(Some(key.clone())).unwrap();
    assert!(!link.has_changed().unwrap());
    restore.mark_unchanged();
    assert!(monitor.is_selected(&key));
    monitor.replace(
        adb::parse_list("fixture device transport_id:2\n").unwrap(),
        "tracking",
    );
    assert!(!monitor.is_selected(&key));
    assert!(monitor.snapshot().selected.is_none());
    assert!(link.has_changed().unwrap() && restore.has_changed().unwrap());
    link.mark_unchanged();
    monitor.suspend(true);
    assert!(link.has_changed().unwrap());
}
