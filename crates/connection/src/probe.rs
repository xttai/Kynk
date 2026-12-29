use super::usb::*;
use std::{path::PathBuf, time::Duration};

fn test_apk() -> PathBuf {
    std::env::var_os("RI_TEST_APK")
        .map(PathBuf::from)
        .unwrap_or_else(|| {
            PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../target/debug/kynk-server.apk")
        })
}

async fn attach(tx: &Sender<Report>) {
    let (ack, attached) = tokio::sync::oneshot::channel();
    tx.send(Report::Activate(false, ack)).await.unwrap();
    attached.await.unwrap();
}

// Exercise the real ADB forward, framing and Android reader without opening
// UHID, requesting a wakeup, or taking a Wi-Fi power lease.
#[tokio::test]
#[ignore = "explicit idle tablet only; temporary server and heartbeat traffic"]
async fn heartbeat_only() {
    let id = std::env::var("RI_TEST_TRANSPORT").unwrap().parse().unwrap();
    let adb =
        PathBuf::from(std::env::var_os("ANDROID_HOME").unwrap()).join("platform-tools/adb.exe");
    let apk = test_apk();
    let (tx, rx) = channel(1);
    let mut samples = Vec::new();
    let sparse = std::env::var("RI_TEST_SPARSE").ok();
    let result = run_observed(
        &adb,
        id,
        &apk,
        rx,
        sparse.as_deref() == Some("wireless"),
        move || {
            tokio::spawn(async move {
                if let Some(mode) = sparse {
                    // Compare only the heartbeat schedules. No Check traffic.
                    if mode == "wireless" {
                        tx.send(Report::ProbeWirelessTiming).await.unwrap();
                    }
                    tokio::time::sleep(Duration::from_secs(90)).await;
                    let _ = tx.send(Report::Stop).await;
                    return;
                }
                let start = std::time::Instant::now();
                let mut interval = tokio::time::interval(Duration::from_millis(8));
                interval.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);
                while start.elapsed() < Duration::from_secs(90) {
                    interval.tick().await;
                    let (ack, received) = tokio::sync::oneshot::channel();
                    if tx.send(Report::Check(ack)).await.is_err() || received.await.is_err() {
                        return;
                    }
                }
                let _ = tx.send(Report::Stop).await;
            });
        },
        |event| {
            if let Observation::RoundTrip(rtt) = event {
                samples.push(rtt.as_micros());
            }
        },
    )
    .await;
    samples.sort_unstable();
    let n = samples.len();
    if n > 0 {
        println!(
            "heartbeat only, us: n={n} median={} p95={} p99={} max={} over33ms={} over100ms={}",
            samples[n / 2],
            samples[n * 95 / 100],
            samples[n * 99 / 100],
            samples[n - 1],
            samples.iter().filter(|&&t| t > 33_000).count(),
            samples.iter().filter(|&&t| t > 100_000).count()
        );
    }
    result.unwrap();
    assert!(n > 0);
}

// Pause just the heartbeat task. No change to Wi-Fi, adbd, or the tablet's
// other traffic. The server must reject the old acknowledgement and continue.
#[tokio::test]
#[ignore = "explicit idle tablet only; temporary server, no HID or wakeup"]
async fn wireless_recovery_without_input() {
    let id = std::env::var("RI_TEST_TRANSPORT").unwrap().parse().unwrap();
    let adb =
        PathBuf::from(std::env::var_os("ANDROID_HOME").unwrap()).join("platform-tools/adb.exe");
    let apk = test_apk();
    let (tx, rx) = channel(2);
    let (signal, mut events) = channel(64);
    let mut session = std::pin::pin!(run_observed(
        &adb,
        id,
        &apk,
        rx,
        true,
        || tx.try_send(Report::ProbeWirelessTiming).unwrap(),
        |event| signal.try_send(event).unwrap()
    ));
    let mut responses = 0;
    let mut restored = 0;
    let mut stopping = false;
    let deadline = tokio::time::sleep(Duration::from_secs(28));
    tokio::pin!(deadline);
    loop {
        tokio::select! {
            done = &mut session => { done.unwrap(); break; }
            _ = &mut deadline, if !stopping => {
                stopping = true;
                tx.try_send(Report::Stop).unwrap();
            }
            Some(event) = events.recv(), if !stopping => match event {
                Observation::RoundTrip(_) => {
                    responses += 1;
                    if responses == 3 {
                        if let Some(delay) = [1700, 2450, 3600].get(restored) {
                            tokio::time::sleep(Duration::from_millis(*delay)).await;
                        } else {
                            stopping = true;
                            tx.try_send(Report::Stop).unwrap();
                        }
                    }
                }
                Observation::Recovered { tablet_gap: true } => {
                    restored += 1;
                    responses = 0;
                }
                _ => {}
            }
        }
    }
    assert_eq!(restored, 3);
    assert!(responses >= 3);
}

#[tokio::test]
#[ignore = "explicit idle device only; temporarily attaches HID without waking or sending input"]
async fn idle_attach_release() {
    let id = std::env::var("RI_TEST_TRANSPORT").unwrap().parse().unwrap();
    let adb =
        PathBuf::from(std::env::var_os("ANDROID_HOME").unwrap()).join("platform-tools/adb.exe");
    let apk = test_apk();
    let path = adb.clone();
    let (tx, rx) = channel(8);
    let (done, result) = tokio::sync::oneshot::channel();
    run(&adb, id, &apk, rx, move || {
        tokio::spawn(async move {
            let names = [
                "Kynk Mouse",
                "Kynk Keyboard",
                "Kynk Navigation",
                "Kynk Wake",
            ];
            let inspect = || async {
                let output = tokio::process::Command::new(&path)
                    .args([
                        "-t",
                        &id.to_string(),
                        "shell",
                        "dumpsys input | grep -E 'Kynk |Input Reader State'",
                    ])
                    .output()
                    .await
                    .unwrap();
                assert!(output.status.success());
                let text = String::from_utf8_lossy(&output.stdout);
                assert!(text.contains("Input Reader State"));
                names.map(|name| text.contains(name))
            };
            // Let a periodic heartbeat and an explicit preflight both run.
            tokio::time::sleep(Duration::from_millis(800)).await;
            let (ack, checked) = tokio::sync::oneshot::channel();
            tx.send(Report::Check(ack)).await.unwrap();
            checked.await.unwrap();
            assert_eq!(inspect().await, [false; 4]);
            println!("idle: no Kynk devices");
            let start = std::time::Instant::now();
            attach(&tx).await;
            let elapsed = start.elapsed();
            let devices = inspect().await;
            assert!(devices[0] && devices[1]);
            println!("active: {devices:?}, attach ack {elapsed:?}");
            tx.send(Report::Release).await.unwrap();
            tokio::time::sleep(Duration::from_millis(350)).await;
            assert_eq!(inspect().await, [false; 4]);
            tokio::time::sleep(Duration::from_millis(850)).await;
            assert_eq!(inspect().await, [false; 4]);
            println!("released: no Kynk devices at 350 ms or after another heartbeat");
            tx.send(Report::Stop).await.unwrap();
            done.send(()).unwrap();
        });
    })
    .await
    .unwrap();
    result.await.unwrap();
}

#[tokio::test]
#[ignore = "explicit idle tablet only, repeatedly attaches UHID and sends neutral reports"]
async fn neutral_session_stress() {
    use std::time::Instant;
    let id = std::env::var("RI_TEST_TRANSPORT").unwrap().parse().unwrap();
    let adb =
        PathBuf::from(std::env::var_os("ANDROID_HOME").unwrap()).join("platform-tools/adb.exe");
    let apk = test_apk();
    let mut cold = Vec::new();
    let mut warm = Vec::new();
    let mut rtt = Vec::new();
    let mut drain = Vec::new();
    // Short mode compares cold starts. Soak mode keeps one process and
    // tunnel alive across active bursts and several idle heartbeats.
    let (channels, cycles, bursts, pause_ms) = if std::env::var_os("RI_TEST_SOAK").is_some() {
        (1, 30, 32, 2500)
    } else {
        (5, 8, 4, 140)
    };
    let start = Instant::now();
    for _ in 0..channels {
        let (tx, rx) = channel(64);
        let (ready, connected) = tokio::sync::oneshot::channel();
        let begin = Instant::now();
        let session = run_measured(
            &adb,
            id,
            &apk,
            rx,
            move || {
                let _ = ready.send(begin.elapsed().as_micros());
            },
            |t| rtt.push(t.as_micros()),
        );
        // A disconnect also closes the queue and pending acknowledgements.
        // Let the session finish cleaning up its tunnel before failing the test.
        let send = async {
            cold.push(connected.await.ok()?);
            for _ in 0..cycles {
                let now = Instant::now();
                let (ack, attached) = tokio::sync::oneshot::channel();
                tx.send(Report::Activate(false, ack)).await.ok()?;
                attached.await.ok()?;
                warm.push(now.elapsed().as_micros());
                // Alternate so no two mouse reports can be coalesced.
                for _ in 0..bursts {
                    for _ in 0..64 {
                        tx.send(Report::Mouse([0; 7])).await.ok()?;
                        tx.send(Report::Keyboard([0; 8])).await.ok()?;
                    }
                    tokio::time::sleep(Duration::from_millis(45)).await;
                }
                let now = Instant::now();
                tx.send(Report::Release).await.ok()?;
                // The following pong confirms all reports and release were processed.
                let (ack, checked) = tokio::sync::oneshot::channel();
                tx.send(Report::Check(ack)).await.ok()?;
                checked.await.ok()?;
                drain.push(now.elapsed().as_micros());
                tokio::time::sleep(Duration::from_millis(pause_ms)).await;
            }
            tx.send(Report::Stop).await.ok()
        };
        let (result, sent) = tokio::join!(session, send);
        result.unwrap();
        sent.expect("neutral input session closed early");
    }
    assert_eq!(warm.len(), channels * cycles);
    assert_eq!(drain.len(), channels * cycles);
    assert!(!rtt.is_empty());
    println!(
        "elapsed {:?}, neutral reports {}",
        start.elapsed(),
        warm.len() * bursts * 128
    );
    for (name, mut samples) in [
        ("ready", cold),
        ("attach", warm),
        ("release+check", drain),
        ("rtt", rtt),
    ] {
        samples.sort_unstable();
        let n = samples.len();
        println!(
            "{name} us: n={n} median={} p95={} max={}",
            samples[n / 2],
            samples[(n * 95).div_ceil(100) - 1],
            samples[n - 1]
        );
    }
}

#[tokio::test]
#[ignore = "explicit real transport, wakes the screen without unlocking"]
async fn warm_switch() {
    let id = std::env::var("RI_TEST_TRANSPORT").unwrap().parse().unwrap();
    let adb =
        PathBuf::from(std::env::var_os("ANDROID_HOME").unwrap()).join("platform-tools/adb.exe");
    let apk = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../target/debug/kynk-server.apk");
    let (tx, rx) = channel(8);
    let (done, result) = tokio::sync::oneshot::channel();
    let start = std::time::Instant::now();
    run(&adb, id, &apk, rx, move || {
        println!("cold ready {:?}", start.elapsed());
        tokio::spawn(async move {
            for i in 0..5 {
                let (ack, ok) = tokio::sync::oneshot::channel();
                let start = std::time::Instant::now();
                tx.send(Report::Activate(i == 0, ack)).await.unwrap();
                ok.await.unwrap();
                println!("warm ack {:?}", start.elapsed());
                tx.send(Report::Release).await.unwrap();
                tokio::time::sleep(Duration::from_millis(210)).await;
            }
            tx.send(Report::Stop).await.unwrap();
            done.send(()).unwrap();
        });
    })
    .await
    .unwrap();
    result.await.unwrap();
}

#[tokio::test]
#[ignore = "sends HOME, APP_SWITCH and BACK to an explicitly selected real device"]
async fn navigation_session() {
    let id: u64 = std::env::var("RI_TEST_TRANSPORT").unwrap().parse().unwrap();
    let adb =
        PathBuf::from(std::env::var_os("ANDROID_HOME").unwrap()).join("platform-tools/adb.exe");
    let apk = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../target/debug/kynk-server.apk");
    let path = adb.clone();
    let (tx, rx) = channel(8);
    let (finish, done) = tokio::sync::oneshot::channel();
    run(&adb, id, &apk, rx, move || {
        tokio::spawn(async move {
            attach(&tx).await;
            for action in [2, 3, 1] {
                tx.send(Report::Navigation([action])).await.unwrap();
                tokio::time::sleep(Duration::from_millis(1200)).await;
                let out = tokio::process::Command::new(&path)
                    .args(["-t", &id.to_string(), "shell", "dumpsys", "window"])
                    .output()
                    .await
                    .unwrap();
                assert!(out.status.success());
                let data = String::from_utf8_lossy(&out.stdout);
                assert!(data.contains("mCurrentFocus="));
                for line in data
                    .lines()
                    .filter(|l| l.contains("mCurrentFocus=") || l.contains("mFocusedApp="))
                {
                    println!("action {action} {line}");
                }
                if std::env::var_os("RI_CHECK_RECENTS").is_some() {
                    let view = tokio::process::Command::new(&path)
                        .args([
                            "-t",
                            &id.to_string(),
                            "exec-out",
                            "uiautomator",
                            "dump",
                            "/dev/tty",
                        ])
                        .output()
                        .await
                        .unwrap();
                    let xml = String::from_utf8_lossy(&view.stdout);
                    let ids = xml
                        .split("resource-id=\"")
                        .skip(1)
                        .filter_map(|s| s.split('"').next())
                        .filter(|s| s.starts_with("com.miui.home:id/"))
                        .collect::<std::collections::BTreeSet<_>>();
                    let expected = if action == 3 {
                        "com.miui.home:id/clearAnimView"
                    } else {
                        "com.miui.home:id/workspace"
                    };
                    assert!(
                        ids.contains(expected),
                        "action {action} expected {expected}"
                    );
                    println!("action {action} verified {expected}");
                }
            }
            tx.send(Report::Stop).await.unwrap();
            finish.send(()).unwrap();
        });
    })
    .await
    .unwrap();
    done.await.unwrap();
}
#[tokio::test]
#[ignore = "real USB mouse round trip; set RI_TEST_TRANSPORT explicitly"]
async fn probe() {
    let id = std::env::var("RI_TEST_TRANSPORT").unwrap().parse().unwrap();
    let adb =
        PathBuf::from(std::env::var_os("ANDROID_HOME").unwrap()).join("platform-tools/adb.exe");
    let apk = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../target/debug/kynk-server.apk");
    let (tx, rx) = channel(8);
    let path = adb.clone();
    let (result, observed) = tokio::sync::oneshot::channel();
    run(&adb, id, &apk, rx, move || {
        tokio::spawn(async move {
            attach(&tx).await;
            let data = tokio::process::Command::new(path)
                .args(["-t", &id.to_string(), "shell", "dumpsys", "input"])
                .output()
                .await
                .unwrap();
            for line in String::from_utf8_lossy(&data.stdout)
                .lines()
                .filter(|l| l.contains("Kynk"))
            {
                println!("{line}");
            }
            let text = String::from_utf8_lossy(&data.stdout);
            let found = text.contains("Kynk Mouse") && text.contains("Kynk Keyboard");
            result.send(found).unwrap();
            if !found {
                return;
            }
            for dx in [12i16, -12] {
                let [a, b] = dx.to_le_bytes();
                tx.send(Report::Mouse([0, a, b, 0, 0, 0, 0])).await.unwrap();
                tokio::time::sleep(Duration::from_millis(450)).await;
            }
            tx.send(Report::Stop).await.unwrap();
        });
    })
    .await
    .unwrap();
    assert!(observed.await.unwrap());
}

#[tokio::test]
#[ignore = "explicit wireless endpoint and hardware serial required; no input reports"]
async fn wireless_session() {
    use rustinput_adb::{devices, wireless};
    let adb =
        PathBuf::from(std::env::var_os("ANDROID_HOME").unwrap()).join("platform-tools/adb.exe");
    let addr = std::env::var("RI_WIRELESS").unwrap();
    let serial = std::env::var("RI_SERIAL").unwrap();
    println!(
        "mDNS endpoints: {}",
        wireless::discover(&adb).await.unwrap().len()
    );
    let existed = devices(&adb)
        .await
        .unwrap()
        .iter()
        .any(|d| d.serial == addr);
    wireless::connect(&adb, &addr).await.unwrap();
    let mut found = None;
    for _ in 0..20 {
        if let Some(d) = devices(&adb)
            .await
            .unwrap()
            .into_iter()
            .find(|d| d.serial == addr && d.status == rustinput_device::Status::Online)
        {
            found = d.transport_id;
            break;
        }
        tokio::time::sleep(Duration::from_millis(300)).await;
    }
    let id = found.expect("No authorized wireless transport");
    let out = tokio::process::Command::new(&adb)
        .args(["-t", &id.to_string(), "shell", "getprop", "ro.serialno"])
        .output()
        .await
        .unwrap();
    assert!(
        String::from_utf8_lossy(&out.stdout)
            .trim()
            .eq_ignore_ascii_case(&serial)
    );
    let apk = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../target/debug/kynk-server.apk");
    let (tx, rx) = channel(8);
    let path = adb.clone();
    let (result, observed) = tokio::sync::oneshot::channel();
    let session = run(&adb, id, &apk, rx, move || {
        tokio::spawn(async move {
            attach(&tx).await;
            let data = tokio::process::Command::new(path)
                .args(["-t", &id.to_string(), "shell", "dumpsys", "input"])
                .output()
                .await
                .unwrap();
            let text = String::from_utf8_lossy(&data.stdout);
            result
                .send(text.contains("Kynk Mouse") && text.contains("Kynk Keyboard"))
                .unwrap();
            tokio::time::sleep(Duration::from_millis(850)).await;
            tx.send(Report::Stop).await.unwrap();
        });
    })
    .await;
    if !existed {
        wireless::disconnect(&adb, &addr).await.unwrap();
    }
    session.unwrap();
    assert!(observed.await.unwrap());
}

// Measure sender backpressure, not the tablet's display or end-to-end motion delay.
#[tokio::test]
#[ignore = "physical tablet: moves pointer back and forth for 15 seconds"]
async fn wireless_motion() {
    let id = std::env::var("RI_TEST_TRANSPORT").unwrap().parse().unwrap();
    let adb =
        PathBuf::from(std::env::var_os("ANDROID_HOME").unwrap()).join("platform-tools/adb.exe");
    let apk = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../target/debug/kynk-server.apk");
    let (tx, rx) = channel(1);
    let (done, result) = tokio::sync::oneshot::channel();
    let mut latency = Vec::new();
    run_measured(
        &adb,
        id,
        &apk,
        rx,
        move || {
            tokio::spawn(async move {
                attach(&tx).await;
                let mut samples = vec![];
                let mut tick = tokio::time::interval(Duration::from_millis(4));
                tick.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);
                let begin = std::time::Instant::now();
                while begin.elapsed() < Duration::from_secs(15) || samples.len() % 32 != 0 {
                    tick.tick().await;
                    let dx: i16 = if samples.len() % 32 < 16 { 1 } else { -1 };
                    let [a, b] = dx.to_le_bytes();
                    let now = std::time::Instant::now();
                    tx.send(Report::Mouse([0, a, b, 0, 0, 0, 0])).await.unwrap();
                    drop(tx.reserve().await.unwrap());
                    samples.push(now.elapsed().as_micros());
                }
                tx.send(Report::Stop).await.unwrap();
                done.send(samples).unwrap();
            });
        },
        |rtt| latency.push(rtt.as_micros()),
    )
    .await
    .unwrap();
    assert!(!latency.is_empty());
    latency.sort_unstable();
    println!(
        "heartbeat RTT us: n={} median={} max={}",
        latency.len(),
        latency[latency.len() / 2],
        latency.last().unwrap()
    );
    let mut v = result.await.unwrap();
    v.sort_unstable();
    println!(
        "sender dequeue us: n={} p95={} max={} over4ms={}",
        v.len(),
        v[v.len() * 95 / 100],
        v.last().unwrap(),
        v.iter().filter(|x| **x > 4000).count()
    );
}
