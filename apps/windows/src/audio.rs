mod output;
mod send;

use crate::{control::Control, restore::Restore};
use output::{BLOCK_BYTES, Output};
use rustinput_adb::audio::{Capture, SERVER, with_audio};
use rustinput_core::monitor::{Monitor, Snapshot};
use rustinput_device::{Status, Transport};
use std::{
    io,
    sync::{
        Mutex,
        atomic::{
            AtomicBool,
            Ordering::{Acquire, Release},
        },
    },
    time::Duration,
};
use tauri::{AppHandle, Manager, async_runtime};
use tokio::{
    io::{AsyncRead, AsyncReadExt},
    time::{sleep, timeout},
};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, serde::Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Phase {
    #[default]
    Off,
    Starting,
    Playing,
    Stopping,
    NoOutput,
    Unavailable,
    ReceiverUnavailable,
    Interrupted,
}

impl Phase {
    fn running(self) -> bool {
        matches!(self, Self::Starting | Self::Playing | Self::Stopping)
    }
}

pub struct AudioState {
    session: Mutex<(Phase, bool)>,
    auto_mute: AtomicBool,
    mute_warning: AtomicBool,
}

impl Default for AudioState {
    fn default() -> Self {
        Self {
            session: Mutex::default(),
            auto_mute: AtomicBool::new(true),
            mute_warning: AtomicBool::new(false),
        }
    }
}

impl AudioState {
    pub fn status(&self) -> Phase {
        self.snapshot().0
    }

    pub fn running(&self) -> bool {
        self.status().running()
    }

    pub fn snapshot(&self) -> (Phase, bool) {
        *self.session.lock().unwrap()
    }

    pub fn mute_warning(&self) -> bool {
        self.mute_warning.load(Acquire)
    }

    fn playing(&self) {
        let mut status = self.session.lock().unwrap();
        if status.0 == Phase::Starting {
            status.0 = Phase::Playing;
        }
    }

    fn begin(&self, to_android: bool) -> Result<(), &'static str> {
        let mut status = self.session.lock().unwrap();
        if status.0.running() {
            return Err("请等待声音通道关闭");
        }
        self.mute_warning.store(false, Release);
        *status = (Phase::Starting, to_android);
        Ok(())
    }

    pub fn stop(&self) {
        let mut status = self.session.lock().unwrap();
        status.0 = if status.0.running() {
            Phase::Stopping
        } else {
            Phase::Off
        };
    }

    fn finish(&self, result: Phase) {
        let mut status = self.session.lock().unwrap();
        status.0 = if status.0 == Phase::Stopping {
            Phase::Off
        } else {
            result
        };
    }
}

// The same authorized endpoint must still be selected (or the sole available
// one). Never follow a new device, even if wireless reconnect selects it.
fn target(snapshot: &Snapshot, key: &str) -> Result<(u64, Option<u32>, Transport), &'static str> {
    let mut online = snapshot.devices.iter().filter(|d| {
        d.status == Status::Online
            && matches!(d.transport, Transport::Usb | Transport::Wireless)
            && d.transport_id.is_some()
    });
    let device = match snapshot.selected.as_deref() {
        Some(selected) if selected == key => online.find(|d| d.key() == key),
        None => online
            .next()
            .filter(|d| d.key() == key && online.next().is_none()),
        _ => None,
    }
    .ok_or("设备状态已变化，请重新选择")?;
    if device.sdk.is_some_and(|sdk| sdk < 30) {
        return Err("音频转发需要 Android 11 或更高版本。");
    }
    Ok((
        device.transport_id.ok_or("设备已离线")?,
        device.sdk,
        device.transport.clone(),
    ))
}

// Only the forwarding worker touches COM, even for a live switch change.
#[tauri::command]
pub fn set_audio_mute(state: tauri::State<'_, AudioState>, enabled: bool) {
    state.auto_mute.store(enabled, Release);
}

#[tauri::command]
pub async fn set_audio(
    app: AppHandle,
    change: bool,
    key: Option<String>,
    to_android: Option<bool>,
    auto_mute: Option<bool>,
) -> Result<Phase, String> {
    let to_android = to_android.unwrap_or(false);
    let state = app.state::<AudioState>();
    if !change {
        state.stop();
        return Ok(state.status());
    }

    // Serialize startup with Stop ADB, but never hold the gate during playback.
    let restore = app.state::<Restore>();
    let _guard = restore.gate.lock().await;
    let control = app.state::<Control>();
    let monitor = app.state::<Monitor>();
    if control.quitting.load(Acquire) {
        return Err("Kynk 正在退出".into());
    }
    if monitor.suspended() {
        return Err("请先启动 ADB".into());
    }
    let key = key.ok_or("请先选择设备")?;
    let (id, sdk, transport) = target(&monitor.snapshot(), &key)?;
    let adb = rustinput_adb::locate(&control.root, &control.settings).map_err(|e| e.to_string())?;
    let server = control.root.join(SERVER);
    if !to_android && !server.is_file() {
        return Err("缺少音频转发组件，请重新安装 Kynk。".into());
    }
    monitor.select_if_idle(key.clone())?;
    if !monitor.is_selected(&key) {
        return Err("设备状态已变化，请重新选择".into());
    }
    state.begin(to_android)?;
    if to_android {
        state.auto_mute.store(auto_mute.unwrap_or(true), Release);
    }
    let handle = app.clone();
    // WASAPI interfaces must stay on one thread. This worker drives the stream
    // locally and owns neither the WebView nor an input control session.
    let job = async_runtime::spawn_blocking(move || {
        let control = handle.state::<Control>();
        let monitor = handle.state::<Monitor>();
        let state = handle.state::<AudioState>();
        let enabled = || {
            state.status() != Phase::Stopping
                && !control.quitting.load(Acquire)
                && !monitor.suspended()
                && monitor.is_selected(&key)
        };
        if to_android {
            return async_runtime::block_on(send::forward(&adb, id, &state, enabled));
        }
        let Ok(mut output) = Output::open(&transport) else {
            return Phase::NoOutput;
        };
        for &capture in Capture::sources(sdk) {
            if !enabled() {
                return Phase::Off;
            }
            let cancelled = async {
                while enabled() {
                    sleep(Duration::from_millis(80)).await;
                }
            };
            let result = async_runtime::block_on(with_audio(
                &adb,
                id,
                &server,
                capture,
                cancelled,
                |stream| {
                    play(stream, &state, enabled, |block| {
                        output.push(block).map_err(io::Error::other)
                    })
                },
            ));
            if result.is_ok() || !enabled() {
                return Phase::Off;
            }
            // Only try another source if capture never started. Never restart
            // an interrupted session or mistake quiet media for a failure.
            if state.status() != Phase::Starting {
                return Phase::Interrupted;
            }
        }
        Phase::Unavailable
    });
    let handle = app.clone();
    async_runtime::spawn(async move {
        let result = job.await.unwrap_or(Phase::Interrupted);
        handle.state::<AudioState>().finish(result);
    });
    Ok(state.status())
}

async fn play(
    mut stream: impl AsyncRead + Unpin,
    state: &AudioState,
    enabled: impl Fn() -> bool,
    mut write: impl FnMut(Option<&[u8; BLOCK_BYTES]>) -> io::Result<()>,
) -> io::Result<()> {
    // Forward mode dummy byte + big-endian raw codec id. Zero/one indicate
    // capture failure. Frame metadata is disabled, so the rest is pure PCM.
    let mut header = [0; 5];
    timeout(Duration::from_secs(7), stream.read_exact(&mut header)).await??;
    if &header != b"\0\0raw" {
        return Err(io::ErrorKind::InvalidData.into());
    }
    let mut block = [0; BLOCK_BYTES];
    let mut playing = false;
    while enabled() {
        {
            // Keep the same read future across watchdog ticks: read_exact
            // can already have consumed part of a stereo frame.
            let read = timeout(Duration::from_secs(4), stream.read_exact(&mut block));
            tokio::pin!(read);
            // Cover a full WASAPI queue followed by a 125 ms bridge,
            // then leave the read pending until its original deadline.
            const TICKS: usize = 52;
            for tick in 0..=TICKS {
                if tick == TICKS {
                    read.await??;
                    break;
                }
                let delay = if tick == 0 { 8 } else { 4 };
                if let Ok(result) = timeout(Duration::from_millis(delay), &mut read).await {
                    result??;
                    break;
                }
                if !enabled() {
                    return Ok(());
                }
                if playing {
                    write(None)?;
                }
            }
        }
        if !enabled() {
            break;
        }
        write(Some(&block))?;
        if !playing {
            state.playing();
            playing = true;
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::Cell;
    use tokio::io::AsyncWriteExt;

    #[test]
    fn requires_the_current_usb_or_wireless_transport() {
        let mut snapshot = Snapshot {
            devices: rustinput_adb::parse_list("a device usb:1 transport_id:1\n").unwrap(),
            ..Default::default()
        };
        assert_eq!(target(&snapshot, "1:a"), Ok((1, None, Transport::Usb)));
        snapshot.devices[0].sdk = Some(29);
        assert!(target(&snapshot, "1:a").is_err());
        snapshot.devices[0].sdk = Some(30);
        assert_eq!(target(&snapshot, "1:a"), Ok((1, Some(30), Transport::Usb)));
        snapshot.devices.extend(
            rustinput_adb::parse_list("b._adb-tls-connect._tcp device transport_id:2\n").unwrap(),
        );
        assert!(target(&snapshot, "1:a").is_err());
        let wifi = snapshot.devices[1].key();
        snapshot.selected = Some(wifi.clone());
        assert!(target(&snapshot, "1:a").is_err());
        assert_eq!(target(&snapshot, &wifi), Ok((2, None, Transport::Wireless)));
        snapshot.devices[1].status = Status::Unauthorized;
        assert!(target(&snapshot, &wifi).is_err());
        snapshot.devices[1].status = Status::Online;
        snapshot.devices[1].transport_id = Some(3);
        assert!(target(&snapshot, &wifi).is_err());
    }

    #[test]
    fn stop_during_startup_cannot_be_undone_by_worker_completion() {
        let state = AudioState::default();
        assert_eq!(state.status(), Phase::Off);
        state.begin(true).unwrap();
        assert!(state.begin(false).is_err());
        assert_eq!(state.snapshot(), (Phase::Starting, true));
        state.stop();
        assert!(state.running());
        assert!(state.begin(false).is_err());
        state.finish(Phase::Unavailable);
        assert_eq!(state.status(), Phase::Off);
        state.begin(false).unwrap();
        state.finish(Phase::NoOutput);
        assert!(!state.running());
        state.begin(false).unwrap();
    }

    #[tokio::test]
    #[ignore = "set KYNK_TEST_ROOT and KYNK_TEST_TRANSPORT, play test audio on the device during both passes"]
    async fn live_audio_without_control() {
        let root = std::path::PathBuf::from(std::env::var_os("KYNK_TEST_ROOT").unwrap());
        let id = std::env::var("KYNK_TEST_TRANSPORT")
            .unwrap()
            .parse()
            .unwrap();
        let count = 3 * 48_000 * 4 / BLOCK_BYTES;
        for _ in 0..2 {
            let state = AudioState::default();
            state.begin(false).unwrap();
            let mut output = Output::open(&Transport::Wireless).unwrap();
            let mut blocks = 0;
            let mut audible = 0;
            with_audio(
                &root.join("platform-tools/adb.exe"),
                id,
                &root.join(SERVER),
                Capture::Playback,
                sleep(Duration::from_secs(12)),
                |stream| {
                    play(
                        stream,
                        &state,
                        || state.status() != Phase::Stopping,
                        |block| {
                            output.push(block).map_err(io::Error::other)?;
                            let Some(block) = block else {
                                return Ok(());
                            };
                            blocks += 1;
                            audible += usize::from(block.iter().any(|&b| b != 0));
                            if blocks == count {
                                assert_eq!(state.status(), Phase::Playing);
                                state.stop();
                            }
                            Ok(())
                        },
                    )
                },
            )
            .await
            .unwrap();
            eprintln!("PCM blocks: {blocks}, nonzero: {audible}");
            assert_eq!(blocks, count);
            assert!(audible > 0, "received only silence from the test device");
            state.finish(Phase::Off);
            assert_eq!(state.status(), Phase::Off);
        }
    }

    #[tokio::test]
    async fn fragmented_pcm_preserves_frames_and_stops_on_request() {
        let state = AudioState::default();
        state.begin(false).unwrap();
        let (mut source, stream) = tokio::io::duplex(173);
        let blocks = Cell::new(0);
        let send = async {
            source.write_all(b"\0\0raw").await.unwrap();
            for i in 1..=3 {
                source.write_all(&[i; BLOCK_BYTES]).await.unwrap();
            }
        };
        let receive = play(
            stream,
            &state,
            || state.status() != Phase::Stopping,
            |data| {
                let Some(data) = data else {
                    return Ok(());
                };
                let i = blocks.get() + 1;
                assert_eq!(*data, [i; BLOCK_BYTES]);
                if i == 3 {
                    assert_eq!(state.status(), Phase::Playing);
                    state.stop();
                }
                blocks.set(i);
                Ok(())
            },
        );
        let (_, result) = tokio::join!(send, receive);
        result.unwrap();
        assert_eq!(blocks.get(), 3);
        assert_eq!(state.status(), Phase::Stopping);
    }

    #[tokio::test]
    async fn watchdog_keeps_a_partial_stereo_frame_across_a_stall() {
        let state = AudioState::default();
        state.begin(false).unwrap();
        let (mut source, stream) = tokio::io::duplex(BLOCK_BYTES * 2);
        let (resume, wait) = tokio::sync::oneshot::channel();
        let mut signal = Some(resume);
        let mut received = 0;
        let send = async {
            source.write_all(b"\0\0raw").await.unwrap();
            source.write_all(&[1; BLOCK_BYTES]).await.unwrap();
            source.write_all(&[2; 3]).await.unwrap();
            wait.await.unwrap();
            source.write_all(&[3; BLOCK_BYTES - 3]).await.unwrap();
        };
        let receive = play(
            stream,
            &state,
            || state.status() != Phase::Stopping,
            |block| {
                match block {
                    None => {
                        if let Some(tx) = signal.take() {
                            tx.send(()).unwrap();
                        }
                    }
                    Some(data) => {
                        received += 1;
                        if received == 2 {
                            assert_eq!(&data[..3], &[2; 3]);
                            assert!(data[3..].iter().all(|&v| v == 3));
                            state.stop();
                        }
                    }
                }
                Ok(())
            },
        );
        let (_, result) = tokio::join!(send, receive);
        result.unwrap();
        assert_eq!(received, 2);
    }

    #[tokio::test]
    async fn failed_capture_wrong_codec_and_truncation_never_play() {
        for source in [
            b"\0\0\0\0\0".as_slice(),
            b"\0\0\0\0\x01",
            b"\0opus",
            b"\0\0rawabc",
        ] {
            let state = AudioState::default();
            state.begin(false).unwrap();
            assert!(
                play(source, &state, || true, |_| panic!("invalid PCM"))
                    .await
                    .is_err()
            );
            assert_eq!(state.status(), Phase::Starting);
        }
    }
}
