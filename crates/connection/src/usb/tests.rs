use super::*;
use rustinput_protocol::heartbeat;
use tokio::net::TcpListener;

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
    let mut ping = [0; 32];
    timeout(Duration::from_secs(2), peer.read_exact(&mut ping))
        .await
        .unwrap()
        .unwrap();
    assert_eq!(parse(&ping, 7, 1), Ok(Kind::Ping));
    let pong = heartbeat(Kind::Pong, 7, 1).unwrap();
    peer.write_all(&pong[..9]).await.unwrap();
    tokio::time::sleep(Duration::from_millis(10)).await;
    for report in [
        Report::Mouse([0, 1, 0, 0, 0, 0, 0]),
        Report::Mouse([0, 2, 0, 0, 0, 0, 0]),
        Report::Keyboard([0; 8]),
        Report::Release,
    ] {
        tx.try_send(report).unwrap();
    }
    let mut expected = vec![];
    for (seq, kind, data) in [
        (2, 3, &[0, 3, 0, 0, 0, 0, 0][..]),
        (3, 4, &[0; 8][..]),
        (4, 8, &[][..]),
    ] {
        expected.extend(header(kind, 7, seq, data).unwrap());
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
