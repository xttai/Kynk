#![cfg(windows)]
use rustinput_clipboard::{desktop::*, wire::connect};
use std::{path::PathBuf, ptr::null_mut};
use windows_sys::{Win32::UI::WindowsAndMessaging::*, w};

#[tokio::test]
#[ignore = "overwrites both clipboards on an explicitly selected real device"]
async fn text_roundtrip() {
    let id = std::env::var("RI_COPY_TRANSPORT").unwrap().parse().unwrap();
    let adb =
        PathBuf::from(std::env::var_os("ANDROID_HOME").unwrap()).join("platform-tools/adb.exe");
    let apk = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../target/debug/kynk-server.apk");
    let owner = unsafe {
        CreateWindowExW(
            0,
            w!("STATIC"),
            w!("Kynk copy test"),
            0,
            0,
            0,
            0,
            0,
            HWND_MESSAGE,
            null_mut(),
            null_mut(),
            null_mut(),
        )
    } as isize;
    assert_ne!(owner, 0);
    let result = connect(&adb, id, &apk, |mut link| async {
        let result = connect(&adb, id, &apk, |mut peer| async {
            let mut seq = sequence();
            let first = "Kynk 电脑 → Android 🌏";
            let second = "Kynk 手机 → Windows ✓";
            if write(owner, seq, first)?.is_none() {
                return Err(std::io::Error::other("clipboard changed"));
            }
            sync_once(owner, &mut seq, &mut link, || true).await?;
            if peer.exchange("").await?.as_deref() != Some(first) {
                return Err(std::io::Error::other("Android receive failed"));
            }
            tokio::time::sleep(std::time::Duration::from_millis(400)).await;
            peer.exchange(second).await?;
            sync_once(owner, &mut seq, &mut link, || true).await?;
            if sequence() != seq || read(owner)?.1.as_deref() != Some(second) {
                return Err(std::io::Error::other("Windows receive failed"));
            }
            sync_once(owner, &mut seq, &mut link, || true).await?;
            if peer.exchange("").await?.is_some() {
                return Err(std::io::Error::other("echo"));
            }
            peer.close().await;
            Ok(())
        })
        .await;
        link.close().await;
        result
    })
    .await;
    unsafe {
        DestroyWindow(owner as _);
    }
    result.unwrap();
}
