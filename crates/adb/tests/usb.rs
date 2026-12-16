//! Hardware gate. An empty list cannot pass this check.
use rustinput_adb::{devices, inspect};
use rustinput_device::{Status, Transport};
#[tokio::test]
#[ignore = "requires an authorized physical USB Android device"]
async fn authorized_usb() {
    let exe = std::path::PathBuf::from(std::env::var_os("ANDROID_HOME").unwrap())
        .join("platform-tools/adb.exe");
    let mut count = 0;
    for d in devices(&exe).await.unwrap() {
        if d.status != Status::Online {
            continue;
        }
        let info = inspect(&exe, d).await;
        if info.transport == Transport::Usb {
            assert!(info.model.is_some() && info.release.is_some() && info.sdk.is_some());
            count += 1;
        }
    }
    assert!(count > 0, "No authorized USB endpoint was identified");
}
