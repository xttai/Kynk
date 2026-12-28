use super::*;
use rustinput_protocol::heartbeat;
use tokio::net::TcpListener;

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
    for partial in [false, true] {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let socket = TcpStream::connect(listener.local_addr().unwrap())
            .await
            .unwrap();
        let (mut peer, _) = listener.accept().await.unwrap();
        let (tx, rx) = channel(4);
        let task = tokio::spawn(pump(
            Stream {
                socket,
                id: 7,
                seq: 0,
            },
            rx,
            |_| {},
        ));
        let (ack, attached) = tokio::sync::oneshot::channel();
        tx.send(Report::Activate(true, ack)).await.unwrap();
        tx.send(Report::Keyboard([1; 8])).await.unwrap();
        tx.send(Report::Release).await.unwrap();
        expect_control(&mut peer, 1, 9).await;
        expect_control(&mut peer, 2, 1).await;
        if partial {
            peer.write_all(&heartbeat(Kind::Pong, 7, 2).unwrap()[..13])
                .await
                .unwrap();
            peer.shutdown().await.unwrap();
        } else {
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
    tokio::time::sleep(Duration::from_millis(10)).await;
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
    assert!(
        timeout(Duration::from_secs(1), rtt.recv())
            .await
            .unwrap()
            .is_some()
    );
    tx.send(Report::Stop).await.unwrap();
    task.await.unwrap().unwrap();
}
