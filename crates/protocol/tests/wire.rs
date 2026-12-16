use rustinput_protocol::*;
#[test]
fn shared_vector() {
    let mut frame = heartbeat(Kind::Ping, 1, 2).unwrap();
    let hex = frame.iter().map(|v| format!("{v:02x}")).collect::<String>();
    assert_eq!(hex, include_str!("../../../tests/vectors/ping.hex").trim());
    assert_eq!(parse(&frame, 1, 2), Ok(Kind::Ping));
    assert_eq!(parse(&frame, 2, 2), Err(Error::Session));
    assert_eq!(parse(&frame, 1, 3), Err(Error::Sequence));
    for end in 0..HEADER {
        assert_eq!(parse(&frame[..end], 1, 2), Err(Error::Length));
    }
    frame[30] ^= 1;
    assert_eq!(parse(&frame, 1, 2), Err(Error::Checksum));
}
#[test]
fn invalid_identity() {
    assert_eq!(heartbeat(Kind::Ping, 0, 1), Err(Error::Session));
    assert_eq!(heartbeat(Kind::Pong, 1, 0), Err(Error::Sequence));
}
