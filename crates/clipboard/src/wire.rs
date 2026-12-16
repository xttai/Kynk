use std::{io, path::Path, time::Duration};
use tokio::{
    io::{AsyncReadExt, AsyncWriteExt},
    net::TcpStream,
    time::timeout,
};

pub struct Link(TcpStream);
pub async fn connect<F, Fut>(exe: &Path, id: u64, apk: &Path, work: F) -> io::Result<()>
where
    F: FnOnce(Link) -> Fut,
    Fut: std::future::Future<Output = io::Result<()>>,
{
    let mut random = [0; 16];
    getrandom::fill(&mut random).map_err(|_| io::Error::other("无法建立复制通道"))?;
    let token = random
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect::<String>();
    let auth = token.clone();
    rustinput_adb::tunnel::with_server(exe, id, apk, &token, |port| async move {
        let socket = timeout(Duration::from_secs(4), async {
            let mut socket = TcpStream::connect((std::net::Ipv4Addr::LOCALHOST, port)).await?;
            socket.set_nodelay(true)?;
            socket.write_all(auth.as_bytes()).await?;
            socket.write_all(b"C\x01").await?;
            if socket.read_u8().await? != 1 {
                return Err(io::ErrorKind::InvalidData.into());
            }
            Ok::<_, io::Error>(socket)
        })
        .await??;
        work(Link(socket)).await
    })
    .await
}
impl Link {
    pub async fn exchange(&mut self, out: &str) -> io::Result<Option<String>> {
        if out.len() > super::LIMIT || out.contains('\0') {
            return Err(io::ErrorKind::InvalidInput.into());
        }
        timeout(Duration::from_secs(3), async {
            self.0.write_u32(out.len() as u32).await?;
            self.0.write_all(out.as_bytes()).await?;
            let n = self.0.read_u32().await? as usize;
            if n == 0 {
                return Ok(None);
            }
            if n > super::LIMIT || !out.is_empty() {
                return Err(io::ErrorKind::InvalidData.into());
            }
            let mut data = vec![0; n];
            self.0.read_exact(&mut data).await?;
            decode(data).map(Some)
        })
        .await?
    }
    pub async fn close(mut self) {
        let _ = timeout(Duration::from_millis(300), self.0.write_i32(-1)).await;
    }
}
fn decode(data: Vec<u8>) -> io::Result<String> {
    String::from_utf8(data)
        .ok()
        .filter(|s| !s.contains('\0') && !s.is_empty() && s.len() <= super::LIMIT)
        .ok_or_else(|| io::ErrorKind::InvalidData.into())
}
#[test]
fn unicode_and_malformed() {
    assert_eq!(
        decode("你好🌍\r\n".as_bytes().to_vec()).unwrap(),
        "你好🌍\r\n"
    );
    for bad in [vec![0], vec![255], vec![], vec![65; super::LIMIT + 1]] {
        assert!(decode(bad).is_err());
    }
}
