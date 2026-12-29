//! Management channel bootstrap. USB input stream v1.
pub const MAJOR: u8 = 1;
pub const HEADER: usize = 32;
// Dedicated wireless input mode (I,2). Payload is the last received reply sequence.
pub const WIRELESS_PING: u8 = 10;

#[derive(Debug, PartialEq, Eq)]
pub enum Error {
    Header,
    Length,
    Checksum,
    Session,
    Sequence,
    Kind,
}

#[derive(Debug, PartialEq, Eq, Clone, Copy)]
#[repr(u8)]
pub enum Kind {
    Ping = 1,
    Pong = 2,
    Resync = 11,
}

pub fn heartbeat(kind: Kind, session: u64, seq: u64) -> Result<[u8; HEADER], Error> {
    header(kind as u8, session, seq, &[])
}

pub fn header(kind: u8, session: u64, seq: u64, data: &[u8]) -> Result<[u8; HEADER], Error> {
    if !matches!(
        (kind, data.len()),
        (1 | 2 | 5 | 7 | 8 | 9 | 11, 0) | (3, 7) | (4 | WIRELESS_PING, 8) | (6, 1)
    ) {
        return Err(Error::Length);
    }
    if session == 0 {
        return Err(Error::Session);
    }
    if seq == 0 {
        return Err(Error::Sequence);
    }
    // Back, Home, Recents, Quick Settings, Volume -/+, Brightness -/+, Volume Mute.
    if kind == 6 && !(1..=9).contains(&data[0]) {
        return Err(Error::Kind);
    }
    let mut bytes = [0; HEADER];
    bytes[..4].copy_from_slice(b"RINP");
    bytes[4] = MAJOR;
    bytes[6] = kind;
    bytes[8..16].copy_from_slice(&session.to_be_bytes());
    bytes[16..24].copy_from_slice(&seq.to_be_bytes());
    bytes[24..28].copy_from_slice(&(data.len() as u32).to_be_bytes());
    let crc = crc32c::crc32c_append(crc32c::crc32c(&bytes[..28]), data);
    bytes[28..].copy_from_slice(&crc.to_be_bytes());
    Ok(bytes)
}

pub fn parse(bytes: &[u8], session: u64, seq: u64) -> Result<Kind, Error> {
    if bytes.len() != HEADER || bytes[24..28] != [0; 4] {
        return Err(Error::Length);
    }
    if &bytes[..4] != b"RINP" || bytes[4] != MAJOR || bytes[5] != 0 || bytes[7] != 0 {
        return Err(Error::Header);
    }
    if bytes[28..] != crc32c::crc32c(&bytes[..28]).to_be_bytes() {
        return Err(Error::Checksum);
    }
    if session == 0 || bytes[8..16] != session.to_be_bytes() {
        return Err(Error::Session);
    }
    if seq == 0 || bytes[16..24] != seq.to_be_bytes() {
        return Err(Error::Sequence);
    }
    match bytes[6] {
        1 => Ok(Kind::Ping),
        2 => Ok(Kind::Pong),
        11 => Ok(Kind::Resync),
        _ => Err(Error::Kind),
    }
}
#[test]
fn wake_release_and_attach_have_no_payload() {
    for kind in [7, 8, 9] {
        assert!(header(kind, 1, 1, &[]).is_ok());
        assert_eq!(header(kind, 1, 1, &[1]), Err(Error::Length));
    }
}
#[test]
fn navigation_payload() {
    for n in 1..=9 {
        assert!(header(6, 1, 1, &[n]).is_ok());
    }
    for bad in [&[][..], &[0], &[10], &[255], &[1, 2]] {
        assert!(header(6, 1, 1, bad).is_err());
    }
}
