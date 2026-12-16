use rustinput_core::monitor::Monitor;
use std::{path::PathBuf, time::Duration};
use tokio::time::{sleep, timeout};

#[tokio::test]
#[ignore = "reads real ADB and Windows PnP"]
async fn monitor_recovers_after_path_correction() {
    let dir = tempfile::tempdir().unwrap();
    let config = dir.path().join("adb-path.txt");
    std::fs::write(&config, "").unwrap();
    let monitor = Monitor::default();
    let task = tokio::spawn(monitor.clone().run(dir.path().into(), dir.path().into()));
    timeout(Duration::from_secs(10), async {
        while monitor.snapshot().mode != "error" {
            sleep(Duration::from_millis(50)).await;
        }
    })
    .await
    .unwrap();
    assert!(monitor.snapshot().error.unwrap().contains("adb-path.txt"));
    let exe =
        PathBuf::from(std::env::var_os("ANDROID_HOME").unwrap()).join("platform-tools/adb.exe");
    std::fs::write(config, exe.to_str().unwrap()).unwrap();
    monitor.refresh();
    timeout(Duration::from_secs(25), async {
        while monitor.snapshot().mode != "tracking" {
            sleep(Duration::from_millis(50)).await;
        }
    })
    .await
    .unwrap();
    let s = monitor.snapshot();
    assert!(s.error.is_none());
    assert_eq!(
        s.devices.len(),
        rustinput_adb::devices(&exe).await.unwrap().len()
    );
    println!(
        "monitor={}, endpoints={}, issues={:?}",
        s.mode,
        s.devices.len(),
        s.driver_issues
    );
    for device in s
        .devices
        .iter()
        .filter(|d| d.status == rustinput_device::Status::Online)
    {
        monitor.select(Some(device.key())).unwrap();
        assert_eq!(monitor.snapshot().selected, Some(device.key()));
        monitor.select(None).unwrap();
        assert!(monitor.snapshot().selected.is_none());
    }
    task.abort();
}
