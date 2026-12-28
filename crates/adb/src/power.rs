//! An optional, foreground-only Android Wi-Fi power lease, independent of input I/O.
use std::{io, path::Path, process::Stdio, time::Duration};
use tokio::{
    io::{AsyncBufReadExt, AsyncWriteExt, BufReader},
    process::Command,
    sync::oneshot,
    time::{sleep, timeout},
};

const SCRIPT: &str = include_str!("wifi_power.sh");

fn command(adb: &Path, id: u64) -> Command {
    // Only compile-time constants enter the shell command. The transport ID is an adb argument.
    assert!(!SCRIPT.contains(char::from(39)));
    let mut cmd = Command::new(adb);
    #[cfg(windows)]
    cmd.creation_flags(0x08000000);
    for name in [
        "ADB_SERVER_SOCKET",
        "ANDROID_ADB_SERVER_ADDRESS",
        "ANDROID_ADB_SERVER_PORT",
        "ANDROID_SERIAL",
    ] {
        cmd.env_remove(name);
    }
    cmd.args([
        "-t",
        &id.to_string(),
        "shell",
        "-T",
        &format!("su -c '{}'", SCRIPT.replace('\r', "")),
    ])
    .stdin(Stdio::piped())
    .stdout(Stdio::piped())
    .stderr(Stdio::null())
    .kill_on_drop(true);
    cmd
}

#[derive(Debug, PartialEq)]
pub enum Power {
    Active,
    AlreadyOff,
}

pub async fn hold(
    adb: &Path,
    id: u64,
    mut stop: oneshot::Receiver<()>,
    status: impl FnOnce(Power),
) -> io::Result<()> {
    if stop.try_recv() != Err(oneshot::error::TryRecvError::Empty) {
        return Ok(());
    }
    let mut child = super::spawn(&mut command(adb, id))?;
    let mut input = child.stdin.take().unwrap();
    let mut lines = BufReader::new(child.stdout.take().unwrap()).lines();
    let unavailable = || io::Error::other("Root or Wi-Fi power control unavailable");
    let first = tokio::select! {
        biased;
        _=&mut stop=>return Ok(()),
        line=timeout(Duration::from_secs(15),lines.next_line())=>line??,
    };
    match first.as_deref() {
        Some("unchanged") => {
            status(Power::AlreadyOff);
            return Ok(());
        }
        Some("ready") => {}
        _ => return Err(unavailable()),
    }
    if stop.try_recv() != Err(oneshot::error::TryRecvError::Empty) {
        return Ok(());
    }
    input.write_all(b"begin\n").await?;
    if timeout(Duration::from_secs(3), lines.next_line())
        .await??
        .as_deref()
        != Some("active")
    {
        return Err(unavailable());
    }
    status(Power::Active);
    loop {
        tokio::select! {
            biased;
            _=&mut stop=>break,
            _=lines.next_line()=>return Err(unavailable()),
            _=sleep(Duration::from_millis(650))=>timeout(Duration::from_secs(1),input.write_all(b"keep\n")).await??,
        }
    }
    input.write_all(b"end\n").await?;
    if timeout(Duration::from_secs(3), lines.next_line())
        .await??
        .as_deref()
        != Some("restored")
    {
        return Err(unavailable());
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn cancelled_before_entry_never_starts_adb() {
        let (end, stop) = oneshot::channel();
        drop(end);
        hold(Path::new("does-not-exist"), 1, stop, |_| panic!())
            .await
            .unwrap();
    }

    #[tokio::test]
    #[ignore = "real authorized wireless device; temporarily changes Wi-Fi power save"]
    async fn power_roundtrip() {
        let adb = std::env::var("KYNK_TEST_ADB").unwrap();
        let id: u64 = std::env::var("KYNK_TEST_ID").unwrap().parse().unwrap();
        let (tx, rx) = oneshot::channel();
        let (ready, state) = oneshot::channel();
        let test = async {
            let mode = state.await.unwrap();
            println!("mode={mode:?}");
            sleep(Duration::from_millis(2200)).await;
            let _ = tx.send(());
        };
        let (out, ()) = tokio::join!(
            hold(Path::new(&adb), id, rx, |m| {
                let _ = ready.send(m);
            }),
            test
        );
        out.unwrap();
    }

    #[tokio::test]
    #[ignore = "authorized tablet, requires initial power save on"]
    async fn power_disconnect() {
        let adb = std::env::var("KYNK_TEST_ADB").unwrap();
        let id: u64 = std::env::var("KYNK_TEST_ID").unwrap().parse().unwrap();
        let check = || async {
            let out = Command::new(&adb)
                .args([
                    "-t",
                    &id.to_string(),
                    "shell",
                    "su -c 'iw dev wlan0 get power_save'",
                ])
                .output()
                .await
                .unwrap();
            String::from_utf8(out.stdout).unwrap().trim().to_owned()
        };
        for kill in [false, true] {
            assert_eq!(check().await, "Power save: on");
            let mut child = command(Path::new(&adb), id).spawn().unwrap();
            let mut lines = BufReader::new(child.stdout.take().unwrap()).lines();
            assert_eq!(lines.next_line().await.unwrap().as_deref(), Some("ready"));
            child
                .stdin
                .as_mut()
                .unwrap()
                .write_all(b"begin\n")
                .await
                .unwrap();
            assert_eq!(lines.next_line().await.unwrap().as_deref(), Some("active"));
            assert_eq!(check().await, "Power save: off");
            if kill {
                child.kill().await.unwrap();
            }
            sleep(Duration::from_secs(4)).await;
            assert_eq!(check().await, "Power save: on");
            println!(
                "restored after {}",
                if kill {
                    "adb client killed"
                } else {
                    "missing heartbeat"
                }
            );
        }
    }
}
