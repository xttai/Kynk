use rustinput_adb::{Tracker, devices, inspect, parse_list, version};
use std::{path::PathBuf, time::Duration};
#[tokio::test]
#[ignore = "requires real Android platform-tools and local server"]
async fn installed_adb() {
    let exe =
        PathBuf::from(std::env::var_os("ANDROID_HOME").unwrap()).join("platform-tools/adb.exe");
    assert!(version(&exe).await.unwrap().starts_with("1."));
    let list = devices(&exe).await.unwrap();
    let mut tracker = Tracker::open().await.unwrap();
    let data = tokio::time::timeout(Duration::from_secs(4), tracker.next_list())
        .await
        .unwrap()
        .unwrap();
    let live = parse_list(&data).unwrap();
    assert_eq!(
        live, list,
        "device state changed during comparison; rerun with stable devices"
    );
    println!("ADB endpoints: {}", live.len());
    for endpoint in live {
        if endpoint.status == rustinput_device::Status::Online {
            let result = inspect(&exe, endpoint).await;
            assert!(
                result.model.is_some() && result.release.is_some() && result.sdk.is_some(),
                "missing Android properties"
            );
        }
    }
}
