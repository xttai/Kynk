use rustinput_protocol::*;
use std::io::{Read, Write};
use std::net::{TcpListener, TcpStream};
use std::time::Duration;

#[test]
fn fragmented_tcp_heartbeat() {
    let listener = TcpListener::bind(("127.0.0.1", 0)).unwrap();
    let mut client = TcpStream::connect(listener.local_addr().unwrap()).unwrap();
    let (mut server, _) = listener.accept().unwrap();
    for peer in [&client, &server] {
        peer.set_read_timeout(Some(Duration::from_secs(2))).unwrap();
    }
    let frame = heartbeat(Kind::Ping, 3, 1).unwrap();
    client.write_all(&frame[..5]).unwrap();
    client.write_all(&frame[5..]).unwrap();
    let mut buf = [0; HEADER];
    server.read_exact(&mut buf).unwrap();
    assert_eq!(parse(&buf, 3, 1), Ok(Kind::Ping));
    server
        .write_all(&heartbeat(Kind::Pong, 3, 1).unwrap())
        .unwrap();
    client.read_exact(&mut buf).unwrap();
    assert_eq!(parse(&buf, 3, 1), Ok(Kind::Pong));
}
