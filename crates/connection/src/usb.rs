use rustinput_protocol::{Kind, header, parse};
use std::{io, path::Path, time::Duration};
use tokio::{
    io::{AsyncReadExt, AsyncWriteExt},
    net::TcpStream,
    sync::mpsc::Receiver,
    time::{interval, timeout},
};

pub enum Report {
    Check(tokio::sync::oneshot::Sender<()>),
    Activate(bool, tokio::sync::oneshot::Sender<()>),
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
    queue: Receiver<Report>,
    ready: impl FnOnce(),
) -> io::Result<()> {
    run_measured(exe, transport, apk, queue, ready, |_| {}).await
}
pub async fn run_measured(
    exe: &Path,
    transport: u64,
    apk: &Path,
    queue: Receiver<Report>,
    ready: impl FnOnce(),
    observe: impl FnMut(Duration),
) -> io::Result<()> {
    let mut random = [0; 16];
    getrandom::fill(&mut random).map_err(|_| io::Error::other("随机数生成失败"))?;
    let token = random
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect::<String>();
    let id = u64::from_be_bytes(random[..8].try_into().unwrap());
    let auth = token.clone();
    rustinput_adb::tunnel::with_server(exe, transport, apk, &token, move |port| async move {
        let socket = TcpStream::connect((std::net::Ipv4Addr::LOCALHOST, port)).await?;
        socket.set_nodelay(true)?;
        let mut stream = Stream { socket, id, seq: 0 };
        stream.socket.write_all(auth.as_bytes()).await?;
        // An older server creates devices as soon as it sees 'R' (RINP).
        // Select the explicit-activation mode before sending any frame.
        stream.socket.write_all(b"I\x01").await?;
        timeout(Duration::from_secs(3), stream.ping()).await??;
        ready();
        pump(stream, queue, observe).await
    })
    .await
}

// Keep exactly one heartbeat outstanding. A partial reply must survive a queue wakeup.
async fn pump(
    mut stream: Stream,
    mut queue: Receiver<Report>,
    mut observe: impl FnMut(Duration),
) -> io::Result<()> {
    use tokio::time::{Instant, MissedTickBehavior, timeout_at};
    let mut tick = interval(Duration::from_millis(650));
    tick.tick().await;
    tick.set_missed_tick_behavior(MissedTickBehavior::Skip);
    let mut pending = None;
    let mut reply = [0; 32];
    let mut used = 0;
    let mut next = None;
    let mut active = false;
    loop {
        let deadline = pending.map_or_else(Instant::now, |(_, start): (u64, Instant)| {
            start + Duration::from_millis(900)
        });
        let mut msg = tokio::select! {
            biased;
            read=timeout_at(deadline,stream.socket.read(&mut reply[used..])), if pending.is_some()=>{
                let n=read??;
                if n==0{return Err(io::ErrorKind::UnexpectedEof.into())}
                used+=n;
                if used==reply.len(){
                    let (seq,start)=pending.take().unwrap();
                    if parse(&reply,stream.id,seq)!=Ok(Kind::Pong){return Err(io::ErrorKind::InvalidData.into())}
                    observe(start.elapsed());
                    used=0;
                }
                continue;
            },
            _=tick.tick(), if pending.is_none() && next.is_none()=>{
                let start=Instant::now();
                timeout(Duration::from_millis(300),stream.send(1,&[])).await??;
                pending=Some((stream.seq,start));
                continue;
            },
            _=std::future::ready(()), if next.is_some() && !(pending.is_some() && matches!(next,Some(Report::Activate(..) | Report::Check(_))))=>next.take(),
            item=queue.recv(), if next.is_none()=>item
        };
        if pending.is_some() && matches!(msg, Some(Report::Activate(..) | Report::Check(_))) {
            next = msg;
            continue;
        }
        if let Some(Report::Check(ack)) = msg {
            if !ack.is_closed() {
                let start = Instant::now();
                timeout(Duration::from_millis(900), stream.ping()).await??;
                observe(start.elapsed());
                let _ = ack.send(());
            }
            continue;
        }
        if let Some(Report::Activate(wake, ack)) = msg {
            if ack.is_closed() {
                continue;
            }
            timeout(Duration::from_millis(300), stream.send(9, &[])).await??;
            // The following pong also confirms Android has opened the devices.
            // Do not count device registration time as network latency.
            timeout(Duration::from_millis(1200), stream.ping()).await??;
            if ack.send(()).is_err() {
                // Focus was lost during registration. Discard queued reports
                // and never wake the device for a cancelled session.
                timeout(Duration::from_millis(300), stream.send(8, &[])).await??;
                continue;
            }
            active = true;
            if wake {
                timeout(Duration::from_millis(300), stream.send(7, &[])).await??;
            }
            continue;
        }
        if !active && !matches!(msg, None | Some(Report::Stop)) {
            continue;
        }
        if let Some(Report::Mouse(ref mut data)) = msg {
            // Never delay an event to form a batch. Only drain an existing backlog.
            for _ in 0..31 {
                let Ok(item) = queue.try_recv() else { break };
                if let Report::Mouse(other) = &item
                    && merge_motion(data, other)
                {
                    continue;
                }
                next = Some(item);
                break;
            }
        }
        let (kind, buf): (u8, &[u8]) = match &msg {
            Some(Report::Mouse(b)) => (3, b),
            Some(Report::Keyboard(b)) => (4, b),
            Some(Report::Navigation(b)) => (6, b),
            Some(Report::Release) => {
                active = false;
                (8, &[])
            }
            Some(Report::Stop) | None => (5, &[]),
            Some(Report::Activate(..) | Report::Check(_)) => unreachable!(),
        };
        timeout(Duration::from_millis(300), stream.send(kind, buf)).await??;
        if kind == 5 {
            return Ok(());
        }
    }
}

fn merge_motion(a: &mut [u8; 7], b: &[u8; 7]) -> bool {
    if a[0] != b[0] || a[5..] != [0, 0] || b[5..] != [0, 0] {
        return false;
    }
    let mut merged = *a;
    for i in [1, 3] {
        let x = i16::from_le_bytes([a[i], a[i + 1]]);
        let y = i16::from_le_bytes([b[i], b[i + 1]]);
        if (x < 0 && y > 0) || (x > 0 && y < 0) {
            return false;
        }
        let Some(sum) = x.checked_add(y) else {
            return false;
        };
        merged[i..i + 2].copy_from_slice(&sum.to_le_bytes());
    }
    *a = merged;
    true
}

#[cfg(test)]
mod tests;
