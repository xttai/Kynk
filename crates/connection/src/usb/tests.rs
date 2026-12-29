use super::*;
use rustinput_protocol::heartbeat;
use tokio::net::TcpListener;

async fn active_wireless() -> (TcpStream, Sender<Report>, Receiver<Observation>) {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let socket = TcpStream::connect(listener.local_addr().unwrap())
        .await
        .unwrap();
    let (mut peer, _) = listener.accept().await.unwrap();
    peer.set_nodelay(true).unwrap();
    let (tx, rx) = channel(8);
    let (events, observed) = channel(16);
    tokio::spawn(pump(
        Stream {
            socket,
            id: 7,
            seq: 0,
        },
        rx,
        true,
        move |event| {
            let _ = events.try_send(event);
        },
    ));
    let (ack, activated) = tokio::sync::oneshot::channel();
    tx.send(Report::Activate(false, ack)).await.unwrap();
    expect_control(&mut peer, 1, 9).await;
    expect_control(&mut peer, 2, 1).await;
    peer.write_all(&heartbeat(Kind::Pong, 7, 2).unwrap())
        .await
        .unwrap();
    activated.await.unwrap();
    (peer, tx, observed)
}

async fn wireless_probe(peer: &mut TcpStream, seq: u64) -> u64 {
    let mut frame = [0; 40];
    timeout(Duration::from_secs(1), peer.read_exact(&mut frame))
        .await
        .unwrap()
        .unwrap();
    assert_eq!(
        &frame[..32],
        &header(WIRELESS_PING, 7, seq, &frame[32..]).unwrap()
    );
    u64::from_be_bytes(frame[32..].try_into().unwrap())
}

// Drain the queued probes, requiring a new round trip with the first
// post-stall acknowledgement before resuming. No input may precede it.
async fn recover(
    peer: &mut TcpStream,
    observed: &mut Receiver<Observation>,
    first: u64,
    tablet_gap: bool,
) -> u64 {
    for seq in first..first + 28 {
        let ack = wireless_probe(peer, seq).await;
        let kind = if tablet_gap && ack == 0 {
            Kind::Resync
        } else {
            Kind::Pong
        };
        peer.write_all(&heartbeat(kind, 7, seq).unwrap())
            .await
            .unwrap();
        assert!(matches!(
            observed.recv().await,
            Some(Observation::RoundTrip(_))
        ));
        if ack > 0 {
            assert!(ack < seq);
            assert_eq!(
                observed.recv().await,
                Some(Observation::Recovered { tablet_gap })
            );
            return seq + 1;
        }
    }
    panic!("No fresh probe");
}

#[tokio::test]
async fn quiet_wireless_recovers_after_fragmented_reply_beyond_old_deadline() {
    let (mut peer, tx, mut observed) = active_wireless().await;
    assert_eq!(wireless_probe(&mut peer, 3).await, 0);
    let first = heartbeat(Kind::Pong, 7, 3).unwrap();
    peer.write_all(&first[..9]).await.unwrap();
    tokio::time::sleep(Duration::from_millis(2250)).await;
    assert!(!tx.is_closed());
    assert_eq!(observed.try_recv(), Ok(Observation::Recovering));
    peer.write_all(&first[9..]).await.unwrap();
    assert!(matches!(
        observed.recv().await,
        Some(Observation::RoundTrip(_))
    ));
    let seq = recover(&mut peer, &mut observed, 4, false).await;
    tx.send(Report::Release).await.unwrap();
    expect_control(&mut peer, seq, 8).await;
    tx.send(Report::Stop).await.unwrap();
}

#[tokio::test]
async fn moving_mouse_waits_for_recovery_without_replaying_stale_motion() {
    let (mut peer, tx, mut observed) = active_wireless().await;
    wireless_probe(&mut peer, 3).await;
    let motion = [0, 6, 0, 3, 0, 0, 0];
    tx.send(Report::Mouse(motion)).await.unwrap();
    let mut mouse = [0; 39];
    peer.read_exact(&mut mouse).await.unwrap();
    assert_eq!(&mouse[..32], &header(3, 7, 4, &motion).unwrap());
    tokio::time::sleep(Duration::from_millis(1050)).await;
    assert_eq!(observed.try_recv(), Ok(Observation::Recovering));
    for _ in 0..20 {
        tx.send(Report::Mouse(motion)).await.unwrap();
    }
    peer.write_all(&heartbeat(Kind::Resync, 7, 3).unwrap())
        .await
        .unwrap();
    assert!(matches!(
        observed.recv().await,
        Some(Observation::RoundTrip(_))
    ));
    let seq = recover(&mut peer, &mut observed, 5, true).await;
    tx.send(Report::Mouse(motion)).await.unwrap();
    peer.read_exact(&mut mouse).await.unwrap();
    assert_eq!(&mouse[..32], &header(3, 7, seq, &motion).unwrap());
    assert_eq!(mouse[32..], motion);
    tx.send(Report::Stop).await.unwrap();
}

#[tokio::test]
async fn silent_wireless_keeps_probing_but_cannot_extend_its_deadline() {
    let (mut peer, tx, mut observed) = active_wireless().await;
    wireless_probe(&mut peer, 3).await;
    let started = Instant::now();
    timeout(Duration::from_millis(5550), tx.closed())
        .await
        .unwrap();
    assert!(started.elapsed() >= Duration::from_millis(4850));
    assert_eq!(observed.try_recv(), Ok(Observation::Recovering));
    assert_eq!(observed.try_recv(), Ok(Observation::WirelessRecoveryFailed));
    let mut more = Vec::new();
    peer.read_to_end(&mut more).await.unwrap();
    assert!(more.len() <= (MAX_PROBES - 1) * 40 && more.len() >= 15 * 40);
    assert_eq!(more.len() % 40, 0);
    for (i, probe) in more.as_chunks::<40>().0.iter().enumerate() {
        assert_eq!(
            probe[..32],
            header(WIRELESS_PING, 7, 4 + i as u64, &[0; 8]).unwrap()
        );
    }
}

#[tokio::test]
async fn never_replay_click_or_held_keys_from_a_pause() {
    let (mut peer, tx, mut observed) = active_wireless().await;
    tokio::time::sleep(Duration::from_millis(1280)).await;
    assert_eq!(observed.try_recv(), Ok(Observation::Recovering));
    let interrupted = || {
        [
            Report::Mouse([1, 0, 0, 0, 0, 0, 0]),
            Report::Keyboard([0, 0, 7, 0, 0, 0, 0, 0]),
            Report::Navigation([4]),
        ]
    };
    for item in interrupted() {
        tx.send(item).await.unwrap();
    }
    tokio::time::sleep(Duration::from_millis(30)).await;
    let seq = recover(&mut peer, &mut observed, 3, true).await;
    for item in interrupted() {
        tx.send(item).await.unwrap();
    }
    tx.send(Report::Mouse([0; 7])).await.unwrap();
    tx.send(Report::Keyboard([0; 8])).await.unwrap();
    tx.send(Report::Navigation([1])).await.unwrap();
    let mut frame = [0; 33];
    peer.read_exact(&mut frame).await.unwrap();
    assert_eq!(&frame[..32], &header(6, 7, seq, &[1]).unwrap());
    tx.send(Report::Stop).await.unwrap();
}

#[tokio::test]
async fn manual_return_interrupts_recovery_without_a_reply() {
    let (mut peer, tx, _observed) = active_wireless().await;
    tokio::time::sleep(Duration::from_millis(1580)).await;
    assert!(!tx.is_closed());
    tx.send(Report::Release).await.unwrap();
    tx.send(Report::Stop).await.unwrap();
    timeout(Duration::from_millis(350), tx.closed())
        .await
        .unwrap();
    let mut frames = Vec::new();
    peer.read_to_end(&mut frames).await.unwrap();
    let n = frames.len();
    let seq = 3 + ((n - 64) / 40) as u64;
    assert_eq!(frames[n - 64..n - 32], header(8, 7, seq, &[]).unwrap());
    assert_eq!(frames[n - 32..], header(5, 7, seq + 1, &[]).unwrap());
}

#[tokio::test]
async fn held_keys_and_drag_are_released_once_then_recover_on_the_same_stream() {
    let (mut peer, tx, mut observed) = active_wireless().await;
    let keys = [1, 0, 7, 0, 0, 0, 0, 0];
    let drag = [1, 8, 0, 0, 0, 0, 0];
    tx.send(Report::Keyboard(keys)).await.unwrap();
    tx.send(Report::Mouse(drag)).await.unwrap();
    expect_report(&mut peer, 3, 4, &keys).await;
    expect_report(&mut peer, 4, 3, &drag).await;
    let mut seq = 5;
    // Withhold every reply. The tablet can still receive input in this case.
    loop {
        let mut h = [0; 32];
        timeout(Duration::from_secs(2), peer.read_exact(&mut h))
            .await
            .unwrap()
            .unwrap();
        if h[6] != WIRELESS_PING {
            assert_eq!(h, header(3, 7, seq, &[0; 7]).unwrap());
            let mut neutral = [1; 7];
            peer.read_exact(&mut neutral).await.unwrap();
            assert_eq!(neutral, [0; 7]);
            break;
        }
        assert_eq!(h, header(WIRELESS_PING, 7, seq, &[0; 8]).unwrap());
        assert_eq!(peer.read_u64().await.unwrap(), 0);
        seq += 1;
    }
    assert!(seq >= 8);
    expect_report(&mut peer, seq + 1, 4, &[0; 8]).await;
    assert_eq!(observed.recv().await, Some(Observation::Recovering));
    tokio::time::sleep(Duration::from_millis(1180)).await;
    assert!(!tx.is_closed());
    for ping in 5..seq {
        peer.write_all(&heartbeat(Kind::Pong, 7, ping).unwrap())
            .await
            .unwrap();
        assert!(matches!(
            observed.recv().await,
            Some(Observation::RoundTrip(_))
        ));
    }
    let fresh = recover(&mut peer, &mut observed, seq + 2, false).await;
    // A repeated key and further motion while the mouse is still held must
    // not replay the interrupted gesture. A new press after release works.
    tx.send(Report::Keyboard(keys)).await.unwrap();
    tx.send(Report::Mouse(drag)).await.unwrap();
    tx.send(Report::Keyboard([0; 8])).await.unwrap();
    tx.send(Report::Mouse([0; 7])).await.unwrap();
    tx.send(Report::Keyboard(keys)).await.unwrap();
    tx.send(Report::Mouse(drag)).await.unwrap();
    expect_report(&mut peer, fresh, 4, &keys).await;
    expect_report(&mut peer, fresh + 1, 3, &drag).await;
    tx.send(Report::Stop).await.unwrap();
}

#[tokio::test]
async fn tablet_gap_can_interrupt_a_key_before_the_local_timer() {
    let (mut peer, tx, mut observed) = active_wireless().await;
    let keys = [0, 0, 7, 0, 0, 0, 0, 0];
    wireless_probe(&mut peer, 3).await;
    tx.send(Report::Keyboard(keys)).await.unwrap();
    expect_report(&mut peer, 4, 4, &keys).await;
    peer.write_all(&heartbeat(Kind::Resync, 7, 3).unwrap())
        .await
        .unwrap();
    assert!(matches!(
        observed.recv().await,
        Some(Observation::RoundTrip(_))
    ));
    assert_eq!(observed.recv().await, Some(Observation::Recovering));
    expect_report(&mut peer, 5, 4, &[0; 8]).await;
    let seq = recover(&mut peer, &mut observed, 6, true).await;
    tx.send(Report::Keyboard([0; 8])).await.unwrap();
    tx.send(Report::Keyboard(keys)).await.unwrap();
    expect_report(&mut peer, seq, 4, &keys).await;
    tx.send(Report::Stop).await.unwrap();
}

#[tokio::test]
async fn completed_but_unacknowledged_click_does_not_disconnect_or_repeat() {
    let (mut peer, tx, mut observed) = active_wireless().await;
    wireless_probe(&mut peer, 3).await;
    for (seq, buttons) in [(4, 1), (5, 0)] {
        let mouse = [buttons, 0, 0, 0, 0, 0, 0];
        tx.send(Report::Mouse(mouse)).await.unwrap();
        expect_report(&mut peer, seq, 3, &mouse).await;
    }
    tx.send(Report::Navigation([6])).await.unwrap();
    expect_report(&mut peer, 6, 6, &[6]).await;
    assert_eq!(
        timeout(Duration::from_millis(1400), observed.recv())
            .await
            .unwrap(),
        Some(Observation::Recovering)
    );
    peer.write_all(&heartbeat(Kind::Pong, 7, 3).unwrap())
        .await
        .unwrap();
    assert!(matches!(
        observed.recv().await,
        Some(Observation::RoundTrip(_))
    ));
    let seq = recover(&mut peer, &mut observed, 7, false).await;
    tx.send(Report::Release).await.unwrap();
    expect_control(&mut peer, seq, 8).await;
    tx.send(Report::Stop).await.unwrap();
}

async fn expect_report(peer: &mut TcpStream, seq: u64, kind: u8, data: &[u8]) {
    let mut frame = vec![0; 32 + data.len()];
    timeout(Duration::from_secs(2), peer.read_exact(&mut frame))
        .await
        .unwrap()
        .unwrap();
    assert_eq!(&frame[..32], &header(kind, 7, seq, data).unwrap());
    assert_eq!(&frame[32..], data);
}

#[tokio::test]
async fn second_wireless_pong_cannot_acknowledge_the_first() {
    let (mut peer, tx, mut observed) = active_wireless().await;
    wireless_probe(&mut peer, 3).await;
    wireless_probe(&mut peer, 4).await;
    peer.write_all(&heartbeat(Kind::Pong, 7, 4).unwrap())
        .await
        .unwrap();
    timeout(Duration::from_secs(1), tx.closed()).await.unwrap();
    assert_eq!(observed.try_recv(), Ok(Observation::InvalidReply));
}

#[tokio::test]
async fn quick_switch_checks_follow_both_pending_replies() {
    let (mut peer, tx, _observed) = active_wireless().await;
    wireless_probe(&mut peer, 3).await;
    wireless_probe(&mut peer, 4).await;
    tx.send(Report::Release).await.unwrap();
    expect_control(&mut peer, 5, 8).await;
    let (ack, checked) = tokio::sync::oneshot::channel();
    tx.send(Report::Check(ack)).await.unwrap();
    peer.write_all(&heartbeat(Kind::Pong, 7, 3).unwrap())
        .await
        .unwrap();
    assert!(
        timeout(Duration::from_millis(50), peer.read_u8())
            .await
            .is_err()
    );
    peer.write_all(&heartbeat(Kind::Pong, 7, 4).unwrap())
        .await
        .unwrap();
    expect_control(&mut peer, 6, 1).await;
    peer.write_all(&heartbeat(Kind::Pong, 7, 6).unwrap())
        .await
        .unwrap();
    timeout(Duration::from_secs(1), checked)
        .await
        .unwrap()
        .unwrap();
    tx.send(Report::Stop).await.unwrap();
}

#[tokio::test]
async fn return_during_quiet_stall_does_not_wait_for_either_reply() {
    let (mut peer, tx, _observed) = active_wireless().await;
    wireless_probe(&mut peer, 3).await;
    wireless_probe(&mut peer, 4).await;
    tx.send(Report::Release).await.unwrap();
    tx.send(Report::Stop).await.unwrap();
    timeout(Duration::from_millis(400), async {
        expect_control(&mut peer, 5, 8).await;
        expect_control(&mut peer, 6, 5).await;
    })
    .await
    .unwrap();
}

async fn expect_control(peer: &mut TcpStream, seq: u64, kind: u8) {
    let mut frame = [0; 32];
    timeout(Duration::from_secs(2), peer.read_exact(&mut frame))
        .await
        .unwrap()
        .unwrap();
    assert_eq!(frame, header(kind, 7, seq, &[]).unwrap());
}

#[tokio::test]
async fn failed_attach_revokes_ack_and_closes_queued_input() {
    for expected in [
        Observation::InvalidReply,
        Observation::Closed,
        Observation::ActivationTimeout,
    ] {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let socket = TcpStream::connect(listener.local_addr().unwrap())
            .await
            .unwrap();
        let (mut peer, _) = listener.accept().await.unwrap();
        let (tx, rx) = channel(4);
        let (events, mut observed) = channel(1);
        let task = tokio::spawn(pump(
            Stream {
                socket,
                id: 7,
                seq: 0,
            },
            rx,
            false,
            move |event| events.try_send(event).unwrap(),
        ));
        let (ack, attached) = tokio::sync::oneshot::channel();
        tx.send(Report::Activate(true, ack)).await.unwrap();
        tx.send(Report::Keyboard([1; 8])).await.unwrap();
        tx.send(Report::Release).await.unwrap();
        expect_control(&mut peer, 1, 9).await;
        expect_control(&mut peer, 2, 1).await;
        if expected == Observation::Closed {
            peer.write_all(&heartbeat(Kind::Pong, 7, 2).unwrap()[..13])
                .await
                .unwrap();
            peer.shutdown().await.unwrap();
        } else if expected == Observation::InvalidReply {
            // A reply left over from an older session is not an activation.
            peer.write_all(&heartbeat(Kind::Pong, 8, 2).unwrap())
                .await
                .unwrap();
        }
        assert!(
            timeout(Duration::from_secs(2), task)
                .await
                .unwrap()
                .unwrap()
                .is_err()
        );
        assert!(attached.await.is_err());
        assert_eq!(observed.try_recv(), Ok(expected));
        assert!(tx.is_closed());
        let mut extra = Vec::new();
        peer.read_to_end(&mut extra).await.unwrap();
        assert!(extra.is_empty(), "wake or input escaped a failed attach");
    }
}

#[tokio::test]
async fn silent_peer_cannot_keep_a_preflight_open() {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let socket = TcpStream::connect(listener.local_addr().unwrap())
        .await
        .unwrap();
    let (mut peer, _) = listener.accept().await.unwrap();
    let (tx, rx) = channel(2);
    let task = tokio::spawn(pump(
        Stream {
            socket,
            id: 7,
            seq: 0,
        },
        rx,
        false,
        |_| {},
    ));
    let (ack, checked) = tokio::sync::oneshot::channel();
    tx.send(Report::Check(ack)).await.unwrap();
    expect_control(&mut peer, 1, 1).await;
    let err = timeout(Duration::from_secs(3), task)
        .await
        .unwrap()
        .unwrap()
        .unwrap_err();
    assert_eq!(err.kind(), io::ErrorKind::TimedOut);
    assert!(checked.await.is_err());
    assert!(tx.is_closed());
}

#[tokio::test]
async fn idle_checks_and_cancelled_activations_do_not_wake_or_replay_input() {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let socket = TcpStream::connect(listener.local_addr().unwrap())
        .await
        .unwrap();
    let (mut peer, _) = listener.accept().await.unwrap();
    let (tx, rx) = channel(16);
    let task = tokio::spawn(pump(
        Stream {
            socket,
            id: 7,
            seq: 0,
        },
        rx,
        false,
        |_| {},
    ));
    let (ack, checked) = tokio::sync::oneshot::channel();
    tx.send(Report::Check(ack)).await.unwrap();
    expect_control(&mut peer, 1, 1).await;
    peer.write_all(&heartbeat(Kind::Pong, 7, 1).unwrap())
        .await
        .unwrap();
    checked.await.unwrap();
    let (ack, cancelled) = tokio::sync::oneshot::channel();
    drop(cancelled);
    tx.send(Report::Activate(true, ack)).await.unwrap();
    tx.send(Report::Mouse([1; 7])).await.unwrap();
    tx.send(Report::Release).await.unwrap();
    let (ack, cancelled) = tokio::sync::oneshot::channel();
    tx.send(Report::Activate(true, ack)).await.unwrap();
    expect_control(&mut peer, 2, 9).await;
    expect_control(&mut peer, 3, 1).await;
    drop(cancelled);
    tx.send(Report::Keyboard([1; 8])).await.unwrap();
    tx.send(Report::Release).await.unwrap();
    peer.write_all(&heartbeat(Kind::Pong, 7, 3).unwrap())
        .await
        .unwrap();
    expect_control(&mut peer, 4, 8).await;
    tx.send(Report::Stop).await.unwrap();
    expect_control(&mut peer, 5, 5).await;
    task.await.unwrap().unwrap();
}

#[test]
fn merge_only_compatible_motion() {
    let mut a = [1, 252, 255, 4, 0, 0, 0];
    assert!(merge_motion(&mut a, &[1, 254, 255, 8, 0, 0, 0]));
    assert_eq!(a, [1, 250, 255, 12, 0, 0, 0]);
    for b in [
        [0, 0, 0, 0, 0, 0, 0],
        [1, 1, 0, 0, 0, 0, 0],
        [1, 0, 0, 0, 0, 1, 0],
        [1, 255, 255, 255, 127, 0, 0],
    ] {
        let before = a;
        assert!(!merge_motion(&mut a, &b));
        assert_eq!(a, before);
    }
}

#[tokio::test]
async fn fragmented_pong_never_blocks_input() {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let socket = TcpStream::connect(listener.local_addr().unwrap())
        .await
        .unwrap();
    let (mut peer, _) = listener.accept().await.unwrap();
    let (tx, rx) = channel(16);
    let (samples, mut rtt) = channel(1);
    let task = tokio::spawn(pump(
        Stream {
            socket,
            id: 7,
            seq: 0,
        },
        rx,
        false,
        move |time| samples.try_send(time).unwrap(),
    ));
    let (ack, activated) = tokio::sync::oneshot::channel();
    tx.send(Report::Activate(true, ack)).await.unwrap();
    expect_control(&mut peer, 1, 9).await;
    expect_control(&mut peer, 2, 1).await;
    peer.write_all(&heartbeat(Kind::Pong, 7, 2).unwrap())
        .await
        .unwrap();
    activated.await.unwrap();
    expect_control(&mut peer, 3, 7).await;
    let mut ping = [0; 32];
    timeout(Duration::from_secs(2), peer.read_exact(&mut ping))
        .await
        .unwrap()
        .unwrap();
    assert_eq!(parse(&ping, 7, 4), Ok(Kind::Ping));
    let pong = heartbeat(Kind::Pong, 7, 4).unwrap();
    peer.write_all(&pong[..9]).await.unwrap();
    // A temporary stall in the return path must not block mouse input.
    tokio::time::sleep(Duration::from_millis(270)).await;
    for report in [
        Report::Mouse([0, 1, 0, 0, 0, 0, 0]),
        Report::Mouse([0, 2, 0, 0, 0, 0, 0]),
        Report::Keyboard([0; 8]),
        Report::Navigation([4]),
        Report::Navigation([5]),
        Report::Navigation([6]),
        Report::Navigation([7]),
        Report::Navigation([8]),
        Report::Navigation([9]),
        Report::Navigation([2]),
        Report::Release,
    ] {
        tx.try_send(report).unwrap();
    }
    let mut expected = vec![];
    for (seq, kind, data) in [
        (2, 3, &[0, 3, 0, 0, 0, 0, 0][..]),
        (3, 4, &[0; 8][..]),
        (4, 6, &[4][..]),
        (5, 6, &[5][..]),
        (6, 6, &[6][..]),
        (7, 6, &[7][..]),
        (8, 6, &[8][..]),
        (9, 6, &[9][..]),
        (10, 6, &[2][..]),
        (11, 8, &[][..]),
    ] {
        expected.extend(header(kind, 7, seq + 3, data).unwrap());
        expected.extend(data);
    }
    let mut got = vec![0; expected.len()];
    timeout(Duration::from_millis(400), peer.read_exact(&mut got))
        .await
        .unwrap()
        .unwrap();
    assert_eq!(got, expected);
    peer.write_all(&pong[9..]).await.unwrap();
    assert!(matches!(
        timeout(Duration::from_secs(1), rtt.recv())
            .await
            .unwrap(),
        Some(Observation::RoundTrip(elapsed)) if elapsed >= Duration::from_millis(270)
    ));
    tx.send(Report::Stop).await.unwrap();
    task.await.unwrap().unwrap();
}

#[tokio::test]
async fn active_stall_reports_the_reason_before_capture_is_released() {
    for silent in [true, false] {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let socket = TcpStream::connect(listener.local_addr().unwrap())
            .await
            .unwrap();
        let (mut peer, _) = listener.accept().await.unwrap();
        let (tx, rx) = channel(8);
        let (events, mut received) = channel(2);
        let capture = tx.clone();
        let task = tokio::spawn(pump(
            Stream {
                socket,
                id: 7,
                seq: 0,
            },
            rx,
            false,
            move |event| {
                assert!(!capture.is_closed());
                events.try_send(event).unwrap();
            },
        ));
        let (ack, activated) = tokio::sync::oneshot::channel();
        tx.send(Report::Activate(false, ack)).await.unwrap();
        expect_control(&mut peer, 1, 9).await;
        expect_control(&mut peer, 2, 1).await;
        peer.write_all(&heartbeat(Kind::Pong, 7, 2).unwrap())
            .await
            .unwrap();
        activated.await.unwrap();
        expect_control(&mut peer, 3, 1).await;
        peer.write_all(&heartbeat(Kind::Pong, 7, 3).unwrap()[..10])
            .await
            .unwrap();
        if !silent {
            peer.shutdown().await.unwrap();
        }
        timeout(Duration::from_secs(2), tx.closed()).await.unwrap();
        let expected = if silent {
            Observation::HeartbeatTimeout
        } else {
            Observation::Closed
        };
        assert_eq!(received.try_recv(), Ok(expected));
        assert!(task.await.unwrap().is_err());
    }
}
