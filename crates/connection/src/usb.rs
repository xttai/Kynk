use rustinput_protocol::{Kind, header, parse};
use std::{io, path::Path, time::Duration};
use tokio::{
    io::{AsyncReadExt, AsyncWriteExt},
    net::TcpStream,
    sync::mpsc::Receiver,
    time::{interval, timeout},
};

pub enum Report {
    Activate(bool, tokio::sync::oneshot::Sender<()>),
    Wake,
    Release,
    Mouse([u8; 7]),
    Keyboard([u8; 8]),
    Navigation([u8; 1]),
    Stop,
}
pub use tokio::sync::mpsc::{Sender, channel};

struct Stream {
    socket: TcpStream,
    id: u64,
    seq: u64,
}
impl Stream {
    async fn send(&mut self, kind: u8, data: &[u8]) -> io::Result<()> {
        self.seq += 1;
        let mut frame = [0; 40];
        frame[..32].copy_from_slice(
            &header(kind, self.id, self.seq, data).map_err(|_| io::ErrorKind::InvalidData)?,
        );
        frame[32..32 + data.len()].copy_from_slice(data);
        self.socket.write_all(&frame[..32 + data.len()]).await
    }
    async fn ping(&mut self) -> io::Result<()> {
        self.send(1, &[]).await?;
        let mut reply = [0; 32];
        self.socket.read_exact(&mut reply).await?;
        if parse(&reply, self.id, self.seq) != Ok(Kind::Pong) {
            return Err(io::ErrorKind::InvalidData.into());
        }
        Ok(())
    }
}

pub async fn run(
    exe: &Path,
    transport: u64,
    apk: &Path,
    mut queue: Receiver<Report>,
    ready: impl FnOnce(),
) -> io::Result<()> {
    let mut random = [0; 16];
    getrandom::fill(&mut random).map_err(|_| io::Error::other("随机数生成失败"))?;
    let token = random
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect::<String>();
    let id = u64::from_be_bytes(random[..8].try_into().unwrap());
    let auth = token.clone();
    rustinput_adb::tunnel::with_server(exe,transport,apk,&token,move |port| async move {
        let socket=TcpStream::connect((std::net::Ipv4Addr::LOCALHOST,port)).await?;
        socket.set_nodelay(true)?;
        let mut stream=Stream{socket,id,seq:0};
        stream.socket.write_all(auth.as_bytes()).await?;
        timeout(Duration::from_secs(3),stream.ping()).await??;
        tokio::time::sleep(Duration::from_millis(450)).await;
        ready();
        let mut tick=interval(Duration::from_millis(650));
        tick.tick().await;
        tick.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);
        loop{
            let msg=tokio::select!{ _=tick.tick()=>{timeout(Duration::from_millis(900),stream.ping()).await??;continue;},r=queue.recv()=>r};
            if let Some(Report::Activate(wake,ack))=msg {
                if !ack.is_closed(){
                    if wake {timeout(Duration::from_millis(300),stream.send(7,&[])).await??;}
                    timeout(Duration::from_millis(900),stream.ping()).await??;
                    let _=ack.send(());
                }
                continue;
            }
            let (kind,buf):(u8,&[u8])=match &msg{
                Some(Report::Mouse(b))=>(3,b),
                Some(Report::Keyboard(b))=>(4,b),
                Some(Report::Navigation(b))=>(6,b),
                Some(Report::Wake)=>(7,&[]),
                Some(Report::Release)=>(8,&[]),
                Some(Report::Stop)|None=>(5,&[]),
                Some(Report::Activate(..))=>unreachable!()
            };
            timeout(Duration::from_millis(300),stream.send(kind,buf)).await??;
            if kind==5{return Ok(());}
        }
    }).await
}
