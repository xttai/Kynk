//! An optional, foreground-only Android Wi-Fi power lease, independent of input I/O.
use std::{io, path::Path, process::Stdio, time::Duration};
use tokio::{
    io::{AsyncBufRead, AsyncBufReadExt, AsyncWrite, AsyncWriteExt, BufReader, Lines},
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
    let input = child.stdin.take().unwrap();
    let lines = BufReader::new(child.stdout.take().unwrap()).lines();
    lease(input, lines, stop, status).await
}

async fn lease(
    mut input: impl AsyncWrite + Unpin,
    mut lines: Lines<impl AsyncBufRead + Unpin>,
    mut stop: oneshot::Receiver<()>,
    status: impl FnOnce(Power),
) -> io::Result<()> {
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
    // End the lease immediately on return, even if iw has not yet replied.
    // The shell may already have changed the setting, so still await restore.
    let started = tokio::select! {
        biased;
        _ = &mut stop => None,
        line = timeout(Duration::from_secs(3), lines.next_line()) => Some(line??),
    };
    if let Some(line) = started {
        match line.as_deref() {
            Some("unchanged") => {
                status(Power::AlreadyOff);
                return Ok(());
            }
            Some("active") => status(Power::Active),
            _ => return Err(unavailable()),
        }
        loop {
            tokio::select! {
                biased;
                _=&mut stop=>break,
                _=lines.next_line()=>return Err(unavailable()),
                _=sleep(Duration::from_millis(650))=>timeout(Duration::from_secs(1),input.write_all(b"keep\n")).await??,
            }
        }
    }
    input.write_all(b"end\n").await?;
    timeout(Duration::from_secs(3), async {
        let mut reply = lines.next_line().await?;
        if reply.as_deref() == Some("active") {
            reply = lines.next_line().await?;
        }
        match reply.as_deref() {
            Some("restored" | "unchanged") => Ok(()),
            _ => Err(unavailable()),
        }
    })
    .await?
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn stop_before_permission_reply_never_sends_begin() {
        let (end, stop) = oneshot::channel();
        drop(end);
        let mut writes = Vec::new();
        lease(
            &mut writes,
            BufReader::new(&b"ready\n"[..]).lines(),
            stop,
            |_| panic!(),
        )
        .await
        .unwrap();
        assert!(writes.is_empty());
    }

    #[tokio::test]
    async fn normal_return_requires_explicit_restoration() {
        for restored in [true, false] {
            let (end, stop) = oneshot::channel();
            let reply = if restored {
                "ready\nactive\nrestored\n"
            } else {
                "ready\nactive\n"
            };
            let mut writes = Vec::new();
            let result = lease(
                &mut writes,
                BufReader::new(reply.as_bytes()).lines(),
                stop,
                |mode| {
                    assert_eq!(mode, Power::Active);
                    drop(end);
                },
            )
            .await;
            assert_eq!(result.is_ok(), restored);
            assert_eq!(writes, b"begin\nend\n");
        }
    }

    #[tokio::test]
    async fn return_during_activation_ends_before_active_and_checks_restore() {
        for restored in [true, false] {
            let (pc, tablet) = tokio::io::duplex(64);
            let (rx, tx) = tokio::io::split(pc);
            let (reader, mut writer) = tokio::io::split(tablet);
            let (end, stop) = oneshot::channel();
            let shell = async {
                let mut lines = BufReader::new(reader).lines();
                writer.write_all(b"ready\n").await.unwrap();
                assert_eq!(lines.next_line().await.unwrap().unwrap(), "begin");
                drop(end);
                assert_eq!(lines.next_line().await.unwrap().unwrap(), "end");
                writer.write_all(b"active\n").await.unwrap();
                writer
                    .write_all(if restored { b"restored\n" } else { b"failed\n" })
                    .await
                    .unwrap();
            };
            let (result, ()) = tokio::join!(
                lease(tx, BufReader::new(rx).lines(), stop, |_| panic!()),
                shell
            );
            assert_eq!(result.is_ok(), restored);
        }
    }

    #[tokio::test]
    async fn already_off_never_claims_or_restores_power_saving() {
        for reply in ["unchanged\n", "ready\nunchanged\n"] {
            let (_end, stop) = oneshot::channel();
            let mut writes = Vec::new();
            lease(
                &mut writes,
                BufReader::new(reply.as_bytes()).lines(),
                stop,
                |state| {
                    assert_eq!(state, Power::AlreadyOff);
                },
            )
            .await
            .unwrap();
            assert_eq!(
                writes,
                if reply.starts_with("ready") {
                    "begin\n"
                } else {
                    ""
                }
                .as_bytes()
            );
        }
    }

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
