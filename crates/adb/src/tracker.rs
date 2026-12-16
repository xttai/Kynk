//! Local ADB smart socket. One complete list per frame, including empty lists.
use std::{io, time::Duration};
use tokio::{
    io::{AsyncReadExt, AsyncWriteExt},
    net::TcpStream,
    time::timeout,
};

pub struct Tracker(TcpStream);
impl Tracker {
    pub async fn open() -> io::Result<Self> {
        timeout(Duration::from_secs(2), async {
            let mut socket = TcpStream::connect((std::net::Ipv4Addr::LOCALHOST, 5037)).await?;
            socket.write_all(b"0014host:track-devices-l").await?;
            let mut status = [0; 4];
            socket.read_exact(&mut status).await?;
            if &status != b"OKAY" {
                return Err(io::Error::new(io::ErrorKind::Unsupported, "设备跟踪不可用"));
            }
            Ok(Self(socket))
        })
        .await?
    }
    pub async fn next_list(&mut self) -> io::Result<String> {
        let mut prefix = [0; 4];
        self.0.read_exact(&mut prefix[..1]).await?;
        timeout(Duration::from_secs(3), async {
            self.0.read_exact(&mut prefix[1..]).await?;
            let mut buf = vec![0; length(prefix)?];
            self.0.read_exact(&mut buf).await?;
            String::from_utf8(buf).map_err(|_| io::ErrorKind::InvalidData.into())
        })
        .await?
    }
}
fn length(prefix: [u8; 4]) -> io::Result<usize> {
    if !prefix.iter().all(u8::is_ascii_hexdigit) {
        return Err(io::ErrorKind::InvalidData.into());
    }
    usize::from_str_radix(std::str::from_utf8(&prefix).unwrap(), 16)
        .map_err(|_| io::ErrorKind::InvalidData.into())
}
#[test]
fn framing() {
    assert_eq!(length(*b"0000").unwrap(), 0);
    assert_eq!(length(*b"ffff").unwrap(), 65535);
    assert!(length(*b"+001").is_err());
}
