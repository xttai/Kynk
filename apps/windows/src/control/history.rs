use std::{
    collections::VecDeque,
    fs, io,
    path::Path,
    time::{Duration, SystemTime, UNIX_EPOCH},
};

const LIMIT: usize = 50;
const FILE: &str = "input-history.json";
// Temporary beta preference. Older builds reject unknown settings.json fields.
const ENABLED: &str = "input-capture.enabled";

// Only record fixed status messages and timings. Never serialize a device,
// input report, raw ADB error or command line.
#[derive(Clone, Debug, serde::Serialize, serde::Deserialize)]
pub struct SessionSummary {
    pub ended_ms: u64,
    pub duration_ms: u64,
    pub version: String,
    pub wireless: bool,
    pub reason: String,
    pub failure: Option<String>,
    pub peak_ms: Option<f64>,
    pub wifi: Option<String>,
    #[serde(default)]
    pub recovered: u32,
    #[serde(default)]
    pub tablet_gaps: u32,
}

impl SessionSummary {
    pub(super) fn new(
        duration: Duration,
        wireless: bool,
        reason: &'static str,
        failure: Option<&'static str>,
        peak_ms: Option<f64>,
    ) -> Self {
        Self {
            ended_ms: SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .unwrap_or_default()
                .as_millis() as u64,
            duration_ms: duration.as_millis() as u64,
            version: env!("CARGO_PKG_VERSION").into(),
            wireless,
            reason: reason.into(),
            failure: failure.filter(|msg| *msg != reason).map(str::to_owned),
            peak_ms: peak_ms.map(|ms| (ms * 100.0).round() / 100.0),
            wifi: None,
            recovered: 0,
            tablet_gaps: 0,
        }
    }
}

#[derive(Default, Clone, serde::Serialize, serde::Deserialize)]
#[serde(transparent)]
pub struct History(VecDeque<SessionSummary>);

impl History {
    pub(super) fn open(root: &Path) -> Option<Self> {
        let flag = root.join(ENABLED);
        (fs::metadata(&flag).is_ok_and(|m| m.is_file() && m.len() == 1)
            && fs::read(flag).is_ok_and(|bytes| bytes == b"1"))
        .then(|| Self::load(root))
    }

    pub(super) fn set_enabled(root: &Path, enabled: bool) -> io::Result<Option<Self>> {
        let flag = root.join(ENABLED);
        if enabled {
            fs::create_dir_all(root)?;
            let temp = tempfile::NamedTempFile::new_in(root)?;
            io::Write::write_all(&mut temp.as_file(), b"1")?;
            temp.persist(flag).map_err(|error| error.error)?;
            Ok(Some(Self::load(root)))
        } else {
            match fs::remove_file(flag) {
                Err(e) if e.kind() != io::ErrorKind::NotFound => Err(e),
                _ => Ok(None),
            }
        }
    }

    pub(super) fn load(root: &Path) -> Self {
        let path = root.join(FILE);
        if !fs::metadata(&path).is_ok_and(|meta| meta.is_file() && meta.len() <= 128 * 1024) {
            return Self::default();
        }
        let mut history: Self = fs::read(path)
            .ok()
            .and_then(|data| serde_json::from_slice(&data).ok())
            .unwrap_or_default();
        history.0.truncate(LIMIT);
        history
    }

    pub(super) fn latest_ms(&self) -> Option<u64> {
        self.0.front().map(|item| item.ended_ms)
    }

    pub(super) fn push(&mut self, item: SessionSummary) {
        self.0.truncate(LIMIT - 1);
        self.0.push_front(item);
    }

    pub(super) fn save(&self, root: &Path) -> io::Result<()> {
        use io::Write;
        fs::create_dir_all(root)?;
        let mut temp = tempfile::NamedTempFile::new_in(root)?;
        temp.write_all(&serde_json::to_vec_pretty(self)?)?;
        temp.as_file().sync_all()?;
        temp.persist(root.join(FILE)).map_err(|error| error.error)?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn legacy_records_and_recovery_counts_can_share_history() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        fs::write(root.join(FILE), r#"[{"ended_ms":1,"duration_ms":2000,"version":"0.4.1-beta","wireless":true,"reason":"无线输入心跳超时（1500 毫秒）"}]"#).unwrap();
        let mut history = History::load(root);
        let mut latest =
            SessionSummary::new(Duration::from_secs(9), true, "快捷键返回", None, None);
        latest.recovered = 3;
        latest.tablet_gaps = 2;
        history.push(latest);
        history.save(root).unwrap();
        let log = History::load(root);
        assert_eq!((log.0[0].recovered, log.0[0].tablet_gaps), (3, 2));
        assert_eq!((log.0[1].recovered, log.0[1].tablet_gaps), (0, 0));
        assert_eq!(log.0[1].reason, "无线输入心跳超时（1500 毫秒）");
    }

    #[test]
    fn capture_is_opt_in_and_disabling_hides_existing_history() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        assert!(History::open(root).is_none());
        assert!(!root.join(FILE).exists());
        let mut log = History::set_enabled(root, true).unwrap().unwrap();
        assert!(History::open(root).is_some());
        log.push(SessionSummary::new(
            Duration::from_secs(1),
            true,
            "断开",
            None,
            None,
        ));
        log.save(root).unwrap();
        let bytes = fs::read(root.join(FILE)).unwrap();
        assert!(History::set_enabled(root, false).unwrap().is_none());
        assert!(History::open(root).is_none());
        assert_eq!(fs::read(root.join(FILE)).unwrap(), bytes);
        assert_eq!(
            History::set_enabled(root, true).unwrap().unwrap().0.len(),
            1
        );
    }

    #[test]
    fn restart_keeps_disconnects_even_after_normal_returns_and_bounds_history() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        fs::write(root.join("settings.json"), b"unchanged").unwrap();
        let mut history = History::load(root);
        for n in 1..=LIMIT {
            history.push(SessionSummary::new(
                Duration::from_secs(n as u64),
                true,
                "快捷键返回",
                None,
                None,
            ));
        }
        let mut lost = SessionSummary::new(
            Duration::from_secs(9),
            true,
            "设备已断开或切换",
            Some("输入心跳超时（900 毫秒）"),
            Some(268.064),
        );
        lost.wifi = Some("Wi-Fi 省电已临时关闭".into());
        history.push(lost);
        history.save(root).unwrap();
        let mut reloaded = History::load(root);
        reloaded.push(SessionSummary::new(
            Duration::from_secs(2),
            false,
            "快捷键返回",
            None,
            None,
        ));
        reloaded.save(root).unwrap();
        let saved = History::load(root);
        assert_eq!(saved.0.len(), LIMIT);
        assert_eq!(saved.0[0].reason, "快捷键返回");
        assert_eq!(saved.latest_ms(), Some(saved.0[0].ended_ms));
        assert_eq!(
            saved.0[1].failure.as_deref(),
            Some("输入心跳超时（900 毫秒）")
        );
        assert_eq!(saved.0[1].peak_ms, Some(268.06));
        assert!(saved.0[1].ended_ms > 0 && saved.0[1].wifi.is_some());
        assert_eq!(saved.0.back().unwrap().duration_ms, 3000);
        assert_eq!(fs::read(root.join("settings.json")).unwrap(), b"unchanged");
    }

    #[test]
    fn unreadable_history_does_not_prevent_startup() {
        let dir = tempfile::tempdir().unwrap();
        fs::write(dir.path().join(FILE), b"[{").unwrap();
        assert!(History::load(dir.path()).latest_ms().is_none());
    }
}
