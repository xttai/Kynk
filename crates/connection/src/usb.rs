use rustinput_protocol::{Kind, WIRELESS_PING, header, parse};
use std::{collections::VecDeque, io, path::Path, time::Duration};
use tokio::{
    io::{AsyncReadExt, AsyncWriteExt},
    net::TcpStream,
    sync::mpsc::Receiver,
    time::{Instant, Interval, MissedTickBehavior, interval_at, timeout},
};

pub enum Report {
    #[cfg(test)]
    ProbeWirelessTiming,
    Check(tokio::sync::oneshot::Sender<()>),
    Activate(bool, tokio::sync::oneshot::Sender<()>),
    Release,
    Mouse([u8; 7]),
    Keyboard([u8; 8]),
    Navigation([u8; 1]),
    Stop,
}
pub use tokio::sync::mpsc::{Sender, channel};

const WRITE_TIMEOUT: Duration = Duration::from_millis(300);
const HEARTBEAT_TIMEOUT: Duration = Duration::from_millis(900);
const STANDARD_PERIOD: Duration = Duration::from_millis(650);
const WIRELESS_PERIOD: Duration = Duration::from_millis(200);
// The wireless service allows six seconds only with all HID controls up.
const RECOVERY_LIMIT: Duration = Duration::from_secs(5);
const MAX_PROBES: usize = 28;
const ACTIVATION_TIMEOUT: Duration = Duration::from_millis(1200);

#[derive(Debug, PartialEq, Eq)]
pub enum Observation {
    RoundTrip(Duration),
    HeartbeatTimeout,
    WirelessRecoveryFailed,
    Recovering,
    Recovered { tablet_gap: bool },
    ActivationTimeout,
    WriteTimeout,
    InvalidReply,
    Closed,
}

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
    mut observe: impl FnMut(Duration),
) -> io::Result<()> {
    run_observed(exe, transport, apk, queue, false, ready, |event| {
        if let Observation::RoundTrip(elapsed) = event {
            observe(elapsed);
        }
    })
    .await
}

pub async fn run_observed(
    exe: &Path,
    transport: u64,
    apk: &Path,
    queue: Receiver<Report>,
    wireless: bool,
    ready: impl FnOnce(),
    observe: impl FnMut(Observation),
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
        stream
            .socket
            .write_all(&[b'I', if wireless { 2 } else { 1 }])
            .await?;
        timeout(Duration::from_secs(3), stream.ping()).await??;
        ready();
        pump(stream, queue, wireless, observe).await
    })
    .await
}

async fn pump(
    stream: Stream,
    mut queue: Receiver<Report>,
    wireless: bool,
    mut observe: impl FnMut(Observation),
) -> io::Result<()> {
    // Publish the cause before dropping the receiver. The capture thread
    // returns as soon as the queue closes, well before ADB finishes cleanup.
    let mut failure = None;
    let result = forward(stream, &mut queue, wireless, &mut observe, &mut failure).await;
    if let Err(error) = &result {
        observe(match error.kind() {
            io::ErrorKind::TimedOut => failure.unwrap_or(Observation::Closed),
            io::ErrorKind::InvalidData => Observation::InvalidReply,
            _ => Observation::Closed,
        });
    }
    result
}

fn heartbeat_timer(period: Duration) -> Interval {
    let mut timer = interval_at(Instant::now() + period, period);
    timer.set_missed_tick_behavior(MissedTickBehavior::Skip);
    timer
}

// Logical HID state sent on this stream. Never resume a pre-stall gesture.
#[derive(Default)]
struct InputState {
    keys: bool,
    buttons: bool,
}

impl InputState {
    // A stalled reply path can leave the Android reader running normally.
    // Neutralize held controls before sending any probe that can resume input.
    async fn release_held(
        &mut self,
        stream: &mut Stream,
        discard: &mut Discard,
        failure: &mut Option<Observation>,
    ) -> io::Result<()> {
        if self.buttons {
            discard.buttons = true;
            send_report(stream, 3, &[0; 7], failure).await?;
        }
        if self.keys {
            discard.keys = true;
            send_report(stream, 4, &[0; 8], failure).await?;
        }
        *self = Self::default();
        Ok(())
    }
}

// Suppress complete gestures which began while disconnected, including
// full-state keyboard/mouse reports that still contain a held control.
#[derive(Default)]
struct Discard {
    keys: bool,
    buttons: bool,
    queued: usize,
}

impl Discard {
    fn skip(&mut self, msg: &Option<Report>, paused: bool) -> bool {
        let discard = paused || self.queued != 0;
        self.queued = self.queued.saturating_sub(1);
        match msg {
            Some(Report::Mouse(b)) if discard || self.buttons => self.buttons = b[0] != 0,
            Some(Report::Keyboard(b)) if discard || self.keys => self.keys = *b != [0; 8],
            Some(Report::Navigation(_)) if discard || self.keys => {}
            _ => return false,
        }
        true
    }
}

struct Recovery {
    start: Instant,
    // Require a probe issued after the first delayed reply was received.
    through: Option<u64>,
    tablet_gap: bool,
}

impl Recovery {
    fn new(start: Instant) -> Self {
        Self {
            start,
            through: None,
            tablet_gap: false,
        }
    }
}

// Keep probing through a wireless stall. Neither a queued reply nor a
// partial read extends the deadline. Only a new round trip resumes input.
async fn forward(
    mut stream: Stream,
    queue: &mut Receiver<Report>,
    wireless: bool,
    mut observe: impl FnMut(Observation),
    failure: &mut Option<Observation>,
) -> io::Result<()> {
    use tokio::time::sleep_until;
    let mut tick = heartbeat_timer(STANDARD_PERIOD);
    let mut pending = VecDeque::<(u64, Instant)>::with_capacity(2);
    let mut input = InputState::default();
    let mut discard = Discard::default();
    let mut recovery: Option<Recovery> = None;
    let mut draining = None;
    let mut last_ack = 0u64;
    let mut reply = [0; 32];
    let mut used = 0;
    let mut next = None;
    let mut active = false;
    let mut wireless_timing = false;
    loop {
        let oldest = pending.front().copied();
        let deadline = recovery
            .as_ref()
            .map(|wait| wait.start + RECOVERY_LIMIT)
            .or_else(|| oldest.map(|(_, start)| draining.unwrap_or(start) + HEARTBEAT_TIMEOUT));
        let mut msg = tokio::select! {
            biased;
            _=sleep_until(deadline.unwrap_or_else(Instant::now)), if deadline.is_some()=>{
                if recovery.is_some() {
                    *failure = Some(Observation::WirelessRecoveryFailed);
                } else if let Some((_, start)) = oldest && wireless_timing {
                    recovery = Some(Recovery::new(start));
                    observe(Observation::Recovering);
                    input.release_held(&mut stream, &mut discard, failure).await?;
                    continue;
                } else {
                    *failure = Some(Observation::HeartbeatTimeout);
                }
                return Err(io::ErrorKind::TimedOut.into());
            }
            read=stream.socket.read(&mut reply[used..]), if !pending.is_empty()=>{
                let n=read?;
                if n==0{return Err(io::ErrorKind::UnexpectedEof.into())}
                used+=n;
                if used==reply.len(){
                    let (seq,start)=pending.pop_front().unwrap();
                    if pending.is_empty() { draining = None; }
                    let tablet_gap = match parse(&reply,stream.id,seq) {
                        Ok(Kind::Pong) => false,
                        Ok(Kind::Resync) if wireless => true,
                        _ => return Err(io::ErrorKind::InvalidData.into()),
                    };
                    let rtt = start.elapsed();
                    observe(Observation::RoundTrip(rtt));
                    if wireless_timing {
                        last_ack = seq;
                        if tablet_gap && recovery.is_none() {
                            recovery = Some(Recovery::new(start));
                            observe(Observation::Recovering);
                            input.release_held(&mut stream, &mut discard, failure).await?;
                        }
                        if let Some(wait) = &mut recovery {
                            wait.tablet_gap |= tablet_gap;
                            if let Some(through) = wait.through {
                                if seq > through && !tablet_gap && rtt < HEARTBEAT_TIMEOUT {
                                    observe(Observation::Recovered { tablet_gap: wait.tablet_gap });
                                    discard.queued = queue.len() + usize::from(next.is_some());
                                    recovery = None;
                                }
                            } else {
                                wait.through = Some(stream.seq);
                                tick.reset_immediately();
                            }
                        }
                    }
                    used=0;
                }
                continue;
            },
            _=tick.tick(), if next.is_none() && (pending.is_empty() || (wireless_timing && pending.len()<MAX_PROBES))=>{
                let start=Instant::now();
                if wireless_timing {
                    send_report(&mut stream,WIRELESS_PING,&last_ack.to_be_bytes(),failure).await?;
                } else {
                    send_report(&mut stream,1,&[],failure).await?;
                }
                pending.push_back((stream.seq,start));
                continue;
            },
            _=std::future::ready(()), if next.is_some() && (pending.is_empty() || !matches!(next,Some(Report::Activate(..) | Report::Check(_))))=>next.take(),
            item=queue.recv(), if next.is_none()=>item
        };
        if !pending.is_empty() && matches!(msg, Some(Report::Activate(..) | Report::Check(_))) {
            next = msg;
            continue;
        }
        if let Some(Report::Check(ack)) = msg {
            if !ack.is_closed() {
                let start = Instant::now();
                timeout(HEARTBEAT_TIMEOUT, stream.ping())
                    .await
                    .inspect_err(|_| *failure = Some(Observation::HeartbeatTimeout))??;
                observe(Observation::RoundTrip(start.elapsed()));
                let _ = ack.send(());
            }
            continue;
        }
        if let Some(Report::Activate(wake, ack)) = msg {
            if ack.is_closed() {
                continue;
            }
            send_report(&mut stream, 9, &[], failure).await?;
            // The following pong also confirms Android has opened the devices.
            // Do not count device registration time as network latency.
            timeout(ACTIVATION_TIMEOUT, stream.ping())
                .await
                .inspect_err(|_| *failure = Some(Observation::ActivationTimeout))??;
            if ack.send(()).is_err() {
                // Focus was lost during registration. Discard queued reports
                // and never wake the device for a cancelled session.
                send_report(&mut stream, 8, &[], failure).await?;
                continue;
            }
            active = true;
            if wireless {
                wireless_timing = true;
                tick = heartbeat_timer(WIRELESS_PERIOD);
            }
            if wake {
                send_report(&mut stream, 7, &[], failure).await?;
            }
            continue;
        }
        // Exercise production timing without attaching UHID or even allowing
        // input frames on the probe's unactivated channel.
        #[cfg(test)]
        if matches!(msg, Some(Report::ProbeWirelessTiming)) {
            wireless_timing = true;
            tick = heartbeat_timer(WIRELESS_PERIOD);
            continue;
        }
        if !active && !matches!(msg, None | Some(Report::Stop)) {
            continue;
        }
        if wireless_timing && discard.skip(&msg, recovery.is_some()) {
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
            Some(Report::Mouse(b)) => {
                input.buttons = b[0] != 0;
                (3, b)
            }
            Some(Report::Keyboard(b)) => {
                input.keys = *b != [0; 8];
                (4, b)
            }
            Some(Report::Navigation(b)) => (6, b),
            Some(Report::Release) => {
                active = false;
                input = InputState::default();
                if wireless {
                    // Release has its own short drain budget. An overdue
                    // active probe must not preempt an already queued Stop.
                    if recovery.is_some() && !pending.is_empty() {
                        draining = Some(Instant::now());
                    }
                    recovery = None;
                    discard = Discard::default();
                    last_ack = 0;
                    wireless_timing = false;
                    tick = heartbeat_timer(STANDARD_PERIOD);
                }
                (8, &[])
            }
            Some(Report::Stop) | None => (5, &[]),
            Some(Report::Activate(..) | Report::Check(_)) => unreachable!(),
            #[cfg(test)]
            Some(Report::ProbeWirelessTiming) => unreachable!(),
        };
        send_report(&mut stream, kind, buf, failure).await?;
        if kind == 5 {
            return Ok(());
        }
    }
}

async fn send_report(
    stream: &mut Stream,
    kind: u8,
    buf: &[u8],
    failure: &mut Option<Observation>,
) -> io::Result<()> {
    timeout(WRITE_TIMEOUT, stream.send(kind, buf))
        .await
        .inspect_err(|_| *failure = Some(Observation::WriteTimeout))?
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
