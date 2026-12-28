//! scrcpy 4 audio only. Use the existing ADB smart socket directly so there
//! is no forwarded TCP listener to leak or remove from another session.
use super::{command, run, spawn};
use std::{future::Future, io, net::Ipv4Addr, path::Path, process::Stdio, time::Duration};
use tokio::{
    io::{AsyncRead, AsyncReadExt, AsyncWrite, AsyncWriteExt},
    net::TcpStream,
    time::{sleep, timeout},
};

pub const SERVER: &str = "scrcpy-server-v4.0";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Capture {
    Playback,
    Output,
}

impl Capture {
    pub fn sources(sdk: Option<u32>) -> &'static [Self] {
        // A connected USB headset can keep receiving media even when the
        // system output capture succeeds and returns a stream of silence.
        if sdk.is_some_and(|v| v < 33) {
            &[Self::Output]
        } else {
            &[Self::Playback, Self::Output]
        }
    }
}

fn launch(scid: &str, path: &str, capture: Capture) -> String {
    let source = match capture {
        Capture::Playback => "playback",
        Capture::Output => "output",
    };
    // Keep the dummy byte and codec id so capture failure cannot become PCM.
    format!(
        "CLASSPATH={path} exec app_process / com.genymobile.scrcpy.Server 4.0 \
         scid={scid} tunnel_forward=true video=false control=false audio=true \
         audio_source={source} audio_codec=raw send_device_meta=false send_frame_meta=false \
         cleanup=true log_level=warn"
    )
}

async fn request<S: AsyncRead + AsyncWrite + Unpin>(
    stream: &mut S,
    service: &str,
) -> io::Result<bool> {
    let message = format!("{:04x}{service}", service.len());
    stream.write_all(message.as_bytes()).await?;
    let mut reply = [0; 4];
    stream.read_exact(&mut reply).await?;
    match &reply {
        b"OKAY" => Ok(true),
        b"FAIL" => Ok(false),
        _ => Err(io::ErrorKind::InvalidData.into()),
    }
}

async fn connect(transport: u64, scid: &str) -> io::Result<TcpStream> {
    let target = format!("host:transport-id:{transport}");
    let socket = format!("localabstract:scrcpy_{scid}");
    loop {
        let mut stream = TcpStream::connect((Ipv4Addr::LOCALHOST, 5037)).await?;
        if !request(&mut stream, &target).await? {
            return Err(io::ErrorKind::NotConnected.into());
        }
        if request(&mut stream, &socket).await? {
            return Ok(stream);
        }
        // The transport is online, but app_process has not bound its socket yet.
        drop(stream);
        sleep(Duration::from_millis(60)).await;
    }
}

// The Android receiver advertises only while waiting for an authenticated PC.
// Keep the ticket in memory and bind both the broadcast and socket to one transport.
fn receiver_ticket(reply: &str) -> Option<(u16, &str, &str)> {
    let data = reply.lines().find_map(|line| {
        line.trim()
            .strip_prefix("Broadcast completed: result=-1, data=\"kynk1:")?
            .strip_suffix('"')
    })?;
    let mut fields = data.split(':');
    let port = fields.next()?.parse::<u16>().ok()?;
    let client = fields.next()?;
    let server = fields.next()?;
    if port == 0
        || fields.next().is_some()
        || client == server
        || [client, server]
            .iter()
            .any(|s| s.len() != 32 || !s.bytes().all(|c| c.is_ascii_hexdigit()))
    {
        return None;
    }
    Some((port, client, server))
}

async fn authenticate(
    stream: &mut (impl AsyncRead + AsyncWrite + Unpin),
    client: &str,
    server: &str,
) -> io::Result<()> {
    stream.write_all(client.as_bytes()).await?;
    let mut proof = [0u8; 32];
    stream.read_exact(&mut proof).await?;
    if proof != server.as_bytes() {
        return Err(io::ErrorKind::PermissionDenied.into());
    }
    Ok(())
}

async fn query_receiver(exe: &Path, transport: u64) -> io::Result<String> {
    run(
        exe,
        &[
            "-t",
            &transport.to_string(),
            "shell",
            "am",
            "broadcast",
            "--user",
            "current",
            "--receiver-foreground",
            "-a",
            "dev.rustinput.controller.PC_AUDIO",
            "-p",
            "dev.rustinput.controller",
        ],
    )
    .await
}

async fn start_receiver(exe: &Path, transport: u64) -> io::Result<String> {
    // An explicit foreground service avoids launching the Android UI or
    // interrupting the app in front. The service requires the shell permission.
    run(
        exe,
        &[
            "-t",
            &transport.to_string(),
            "shell",
            "am",
            "start-foreground-service",
            "--user",
            "current",
            "-a",
            "dev.rustinput.controller.START_PC_AUDIO",
            "-n",
            "dev.rustinput.controller/.PcAudioService",
        ],
    )
    .await
}

async fn discover_receiver<Q, F>(
    mut query: Q,
    launch: impl Future<Output = io::Result<String>>,
) -> io::Result<String>
where
    Q: FnMut() -> F,
    F: Future<Output = io::Result<String>>,
{
    // A manually prepared receiver (including build 20) needs no relaunch.
    let reply = query().await?;
    if receiver_ticket(&reply).is_some() {
        return Ok(reply);
    }
    launch.await?;
    // ActivityManager can return before the service registers its receiver.
    for wait in [0, 70, 140, 280, 500, 750, 1000] {
        if wait != 0 {
            sleep(Duration::from_millis(wait)).await;
        }
        let reply = query().await?;
        if receiver_ticket(&reply).is_some() {
            return Ok(reply);
        }
    }
    Err(io::ErrorKind::NotConnected.into())
}

pub async fn pc_receiver(exe: &Path, transport: u64) -> io::Result<TcpStream> {
    let reply = discover_receiver(
        || query_receiver(exe, transport),
        start_receiver(exe, transport),
    )
    .await?;
    let (port, client, server) = receiver_ticket(&reply).ok_or(io::ErrorKind::NotConnected)?;
    let mut stream = TcpStream::connect((Ipv4Addr::LOCALHOST, 5037)).await?;
    stream.set_nodelay(true)?;
    if !request(&mut stream, &format!("host:transport-id:{transport}")).await?
        || !request(&mut stream, &format!("tcp:{port}")).await?
    {
        return Err(io::ErrorKind::ConnectionRefused.into());
    }
    authenticate(&mut stream, client, server).await?;
    Ok(stream)
}

pub async fn with_audio<F, Fut>(
    exe: &Path,
    transport: u64,
    server: &Path,
    capture: Capture,
    cancelled: impl Future<Output = ()>,
    session: F,
) -> io::Result<()>
where
    F: FnOnce(TcpStream) -> Fut,
    Fut: Future<Output = io::Result<()>>,
{
    let local = server.to_str().ok_or(io::ErrorKind::InvalidInput)?;
    let id = transport.to_string();
    let random = getrandom::u32().map_err(|_| io::ErrorKind::Other)?;
    let scid = format!("{:08x}", random & 0x7fff_ffff);
    let remote = format!("/data/local/tmp/kynk-audio-{scid}.jar");
    let result = tokio::select! {
        biased;
        _ = cancelled => Ok(()),
        result = async {
            run(exe, &["-t", &id, "push", local, &remote]).await?;
            let mut child = spawn(
                command(exe, &["-t", &id, "shell", "-T", &launch(&scid, &remote, capture)])
                    .stdin(Stdio::null())
                    .stdout(Stdio::null())
                    .stderr(Stdio::null()),
            )?;
            let stream = tokio::select! {
                _ = child.wait() => return Err(io::ErrorKind::ConnectionAborted.into()),
                stream = timeout(Duration::from_secs(7), connect(transport, &scid)) => stream??,
            };
            let result = session(stream).await;
            let _ = timeout(Duration::from_millis(500), child.wait()).await;
            result
        } => result,
    };
    // Cancellation drops both the socket and the kill-on-drop adb child.
    // Also cover an interrupted push or a server that never started.
    let _ = timeout(
        Duration::from_secs(2),
        run(exe, &["-t", &id, "shell", "rm", "-f", &remote]),
    )
    .await;
    result
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn playback_precedes_output_only_on_supported_or_unknown_versions() {
        use Capture::*;
        assert_eq!(Capture::sources(Some(30)), &[Output]);
        assert_eq!(Capture::sources(Some(32)), &[Output]);
        assert_eq!(Capture::sources(Some(33)), &[Playback, Output]);
        assert_eq!(Capture::sources(None), &[Playback, Output]);
        assert!(
            launch("12345678", "/data/local/tmp/test.jar", Output)
                .contains(" audio_source=output ")
        );
    }

    #[test]
    fn only_parse_a_successful_bounded_pc_receiver_reply() {
        let client = "a".repeat(32);
        let server = "b".repeat(32);
        let reply = format!(
            "Broadcasting: Intent {{ ... }}\r\nBroadcast completed: result=-1, data=\"kynk1:44123:{client}:{server}\"\r\n"
        );
        assert_eq!(
            receiver_ticket(&reply),
            Some((44123, client.as_str(), server.as_str()))
        );
        for bad in [
            reply.replace("44123", "65536"),
            reply.replace("44123", "0"),
            reply.replace("44123", "5555:host"),
            reply.replace("-1", "0"),
            reply.replace(&client, &server),
            reply.replace(&server, "xyz"),
        ] {
            assert_eq!(receiver_ticket(&bad), None);
        }
    }

    #[tokio::test]
    async fn launch_only_once_if_not_already_listening() {
        use std::{cell::Cell, future::ready};
        let ticket = format!(
            "Broadcast completed: result=-1, data=\"kynk1:42123:{}:{}\"",
            "a".repeat(32),
            "b".repeat(32)
        );
        for ready_after in [0, 1, 2] {
            let mut queries = 0;
            let started = Cell::new(false);
            let found = discover_receiver(
                || {
                    queries += 1;
                    if queries > 1 {
                        assert!(started.get());
                    }
                    ready(Ok(if queries > ready_after {
                        ticket.clone()
                    } else {
                        "Broadcast completed: result=0".into()
                    }))
                },
                async {
                    assert!(!started.replace(true));
                    Ok(String::new())
                },
            )
            .await
            .unwrap();
            assert_eq!(found, ticket);
            assert_eq!(started.get(), ready_after != 0);
        }
    }

    #[tokio::test]
    async fn missing_receiver_does_not_create_a_connection() {
        let error = discover_receiver(|| std::future::ready(Ok(String::new())), async {
            Err(io::ErrorKind::PermissionDenied.into())
        })
        .await
        .unwrap_err();
        assert_eq!(error.kind(), io::ErrorKind::PermissionDenied);
    }

    #[tokio::test]
    async fn check_receiver_before_transmitting_any_audio() {
        for valid in [true, false] {
            let (mut local, mut remote) = tokio::io::duplex(64);
            let client = "a".repeat(32);
            let server = "b".repeat(32);
            let receiver = async {
                let mut response = [0; 32];
                remote.read_exact(&mut response).await.unwrap();
                assert_eq!(response, [b'a'; 32]);
                remote
                    .write_all(&[if valid { b'b' } else { b'a' }; 32])
                    .await
                    .unwrap();
            };
            let (result, _) = tokio::join!(authenticate(&mut local, &client, &server), receiver);
            assert_eq!(result.is_ok(), valid);
        }
    }

    #[test]
    fn only_android_playback_is_requested() {
        let args = launch("12345678", "/data/local/tmp/test.jar", Capture::Playback);
        let options: Vec<_> = args.split_whitespace().collect();
        for arg in [
            "video=false",
            "control=false",
            "audio_source=playback",
            "audio_codec=raw",
            "send_device_meta=false",
            "send_frame_meta=false",
            "scid=12345678",
        ] {
            assert!(options.contains(&arg));
        }
    }

    #[tokio::test]
    async fn smart_socket_selects_transport_and_rejects_unavailable_service() {
        let (mut client, mut adb) = tokio::io::duplex(128);
        let agent = async {
            assert!(request(&mut client, "host:transport-id:2").await.unwrap());
            assert!(
                !request(&mut client, "localabstract:scrcpy_01234567")
                    .await
                    .unwrap()
            );
        };
        let server = async {
            for (message, reply) in [
                ("0013host:transport-id:2", b"OKAY"),
                ("001dlocalabstract:scrcpy_01234567", b"FAIL"),
            ] {
                let mut bytes = vec![0; message.len()];
                adb.read_exact(&mut bytes).await.unwrap();
                assert_eq!(bytes, message.as_bytes());
                adb.write_all(reply).await.unwrap();
            }
        };
        tokio::join!(agent, server);
    }
}
