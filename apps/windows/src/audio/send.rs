//! Default render endpoint -> selected Android controller. Never open a capture endpoint.
mod mute;
use super::{AudioState, Phase, output::Apartment};
use std::{
    io,
    path::Path,
    sync::atomic::Ordering::{Acquire, Release},
    time::Duration,
};
use tokio::{
    io::{AsyncRead, AsyncReadExt, AsyncWrite, AsyncWriteExt},
    time::{Instant, sleep, sleep_until, timeout},
};
use windows::Win32::{
    Media::{Audio::*, timeBeginPeriod, timeEndPeriod},
    System::Com::*,
};

struct Loopback {
    capture: IAudioCaptureClient,
    client: IAudioClient,
    device: IMMDevice,
    timer: bool,
    _apartment: Apartment,
}

impl Loopback {
    fn open() -> windows::core::Result<Self> {
        let format = WAVEFORMATEX {
            wFormatTag: WAVE_FORMAT_PCM as u16,
            nChannels: 2,
            nSamplesPerSec: 48000,
            nAvgBytesPerSec: 192000,
            nBlockAlign: 4,
            wBitsPerSample: 16,
            cbSize: 0,
        };
        // SAFETY: all calls, including final release, run on one COM worker.
        unsafe {
            CoInitializeEx(None, COINIT_MULTITHREADED).ok()?;
            let apartment = Apartment;
            let devices: IMMDeviceEnumerator =
                CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL)?;
            let device = devices.GetDefaultAudioEndpoint(eRender, eMultimedia)?;
            let client: IAudioClient = device.Activate(CLSCTX_ALL, None)?;
            // Keep the default pre-volume loopback tap. Muting this render
            // endpoint must not silence the samples delivered to Android.
            client.Initialize(
                AUDCLNT_SHAREMODE_SHARED,
                AUDCLNT_STREAMFLAGS_LOOPBACK
                    | AUDCLNT_STREAMFLAGS_AUTOCONVERTPCM
                    | AUDCLNT_STREAMFLAGS_SRC_DEFAULT_QUALITY,
                800_000,
                0,
                &format,
                None,
            )?;
            let capture = client.GetService()?;
            client.Start()?;
            Ok(Self {
                capture,
                client,
                device,
                timer: timeBeginPeriod(1) == 0,
                _apartment: apartment,
            })
        }
    }

    fn packet(&self, pcm: &mut Vec<u8>) -> windows::core::Result<bool> {
        // SAFETY: copy the packet before releasing it. A silent packet may
        // have a null pointer and must never reuse the last audible samples.
        unsafe {
            if self.capture.GetNextPacketSize()? == 0 {
                return Ok(false);
            }
            let (mut data, mut frames, mut flags) = (std::ptr::null_mut(), 0, 0);
            self.capture
                .GetBuffer(&mut data, &mut frames, &mut flags, None, None)?;
            if frames == 0 {
                return Ok(false);
            }
            let bytes = frames as usize * 4;
            pcm.clear();
            if flags & AUDCLNT_BUFFERFLAGS_SILENT.0 as u32 != 0 || data.is_null() {
                pcm.resize(bytes, 0);
            } else {
                pcm.extend_from_slice(std::slice::from_raw_parts(data, bytes));
            }
            self.capture.ReleaseBuffer(frames)?;
            Ok(true)
        }
    }
}

impl Drop for Loopback {
    fn drop(&mut self) {
        // SAFETY: the stream is started once and the timer is paired only on success.
        unsafe {
            let _ = self.client.Stop();
            if self.timer {
                timeEndPeriod(1);
            }
        }
    }
}

pub(super) async fn forward(
    adb: &Path,
    id: u64,
    state: &AudioState,
    enabled: impl Fn() -> bool,
) -> Phase {
    let cancelled = async {
        while enabled() {
            sleep(Duration::from_millis(50)).await;
        }
    };
    let stream = tokio::select! {
        biased;
        _ = cancelled => return Phase::Off,
        result = timeout(Duration::from_secs(9), rustinput_adb::audio::pc_receiver(adb, id)) => match result {
            Ok(Ok(stream)) => stream,
            _ => return Phase::ReceiverUnavailable,
        },
    };
    if !enabled() {
        return Phase::Off;
    }
    let Ok(input) = Loopback::open() else {
        return Phase::NoOutput;
    };
    let mut mute = mute::AutoMute::default();
    let result = transmit(stream, state, &enabled, |pcm| {
        // A reply proves that the receiver opened its player and accepted a
        // block or heartbeat. A failed handshake must never silence the PC.
        if state.status() == Phase::Playing && enabled() {
            let requested = state.auto_mute.load(Acquire);
            if mute.requested() != requested {
                let failed = mute.change(&input.device, requested).is_err();
                state.mute_warning.store(failed, Release);
            }
        }
        input.packet(pcm).map_err(io::Error::other)
    })
    .await;
    state.mute_warning.store(mute.restore().is_err(), Release);
    if result.is_ok() || !enabled() {
        Phase::Off
    } else {
        Phase::Interrupted
    }
}

const MAX_PENDING: usize = 12;
const MAX_BYTES: usize = 4096;

async fn transmit(
    mut stream: impl AsyncRead + AsyncWrite + Unpin,
    state: &AudioState,
    enabled: impl Fn() -> bool,
    mut next: impl FnMut(&mut Vec<u8>) -> io::Result<bool>,
) -> io::Result<()> {
    let mut poll = Instant::now();
    let mut last_pcm = poll;
    let mut pending = 0;
    let mut replies = [0; MAX_PENDING];
    let mut acknowledged = Instant::now();
    let mut sent = None::<Instant>;
    let mut packet = Vec::with_capacity(MAX_BYTES);
    let mut offset = 0;
    let mut frame = [0; MAX_BYTES + 2];
    while enabled() {
        tokio::select! {
            biased;
            ack = stream.read(&mut replies) => {
                let count = ack?;
                if count == 0 || count > pending || replies[..count].iter().any(|&b| b != 1) {
                    return Err(io::ErrorKind::InvalidData.into());
                }
                if pending == MAX_PENDING {
                    poll = Instant::now();
                }
                pending -= count;
                acknowledged = Instant::now();
                state.playing();
                continue;
            }
            _ = sleep_until(poll) => {}
        }
        if pending > 0 && acknowledged.elapsed() > Duration::from_secs(2) {
            return Err(io::ErrorKind::TimedOut.into());
        }
        // Preserve even a split packet when the ACK window fills. Leave the
        // next packets in the bounded WASAPI buffer until a slot opens.
        while pending < MAX_PENDING && enabled() {
            let idle = if offset == packet.len() {
                offset = 0;
                packet.clear();
                !next(&mut packet)?
            } else {
                false
            };
            if idle && sent.is_some_and(|last| last.elapsed() < Duration::from_millis(500)) {
                break;
            }
            let len = (packet.len() - offset).min(MAX_BYTES);
            if !idle {
                last_pcm = Instant::now();
            }
            frame[..2].copy_from_slice(&(len as u16).to_be_bytes());
            frame[2..2 + len].copy_from_slice(&packet[offset..offset + len]);
            timeout(
                Duration::from_millis(300),
                stream.write_all(&frame[..2 + len]),
            )
            .await??;
            if pending == 0 {
                acknowledged = Instant::now();
            }
            pending += 1;
            sent = Some(Instant::now());
            offset += len;
            if idle {
                break;
            }
        }
        // No mixer packets during silence. A reply wakes a full window directly.
        let delay = if pending == MAX_PENDING {
            40
        } else if last_pcm.elapsed() >= Duration::from_millis(250) {
            12
        } else {
            4
        };
        poll = Instant::now() + Duration::from_millis(delay);
    }
    let _ = timeout(Duration::from_millis(100), stream.write_u16(u16::MAX)).await;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::Cell;

    #[tokio::test]
    #[ignore = "needs an authorized Android controller, sends only silence, never captures PC audio"]
    async fn start_android_receiver_from_pc() {
        let root = std::path::PathBuf::from(std::env::var_os("KYNK_TEST_ROOT").unwrap());
        let id = std::env::var("KYNK_TEST_TRANSPORT")
            .unwrap()
            .parse()
            .unwrap();
        let mut stream = timeout(
            Duration::from_secs(9),
            rustinput_adb::audio::pc_receiver(&root.join("platform-tools/adb.exe"), id),
        )
        .await
        .unwrap()
        .unwrap();
        for size in [0, 1920, 1920, 4096, 1920, 0] {
            stream.write_u16(size).await.unwrap();
            stream.write_all(&vec![0; usize::from(size)]).await.unwrap();
            assert_eq!(
                timeout(Duration::from_secs(2), stream.read_u8())
                    .await
                    .unwrap()
                    .unwrap(),
                1
            );
        }
        stream.write_u16(u16::MAX).await.unwrap();
        let mut one = [0];
        assert_eq!(
            timeout(Duration::from_secs(2), stream.read(&mut one))
                .await
                .unwrap()
                .unwrap(),
            0
        );
    }

    #[test]
    #[ignore = "briefly mute and restore the default output, verify pre-mute loopback locally"]
    fn local_mute_keeps_loopback_audio() {
        use super::super::output::{BLOCK_BYTES, Output};
        use windows::Win32::Media::Audio::Endpoints::IAudioEndpointVolume;
        let input = Loopback::open().unwrap();
        let mut output = Output::open(&rustinput_device::Transport::Usb).unwrap();
        // SAFETY: scoped to the same worker and endpoint as the capture client.
        let endpoint: IAudioEndpointVolume =
            unsafe { input.device.Activate(CLSCTX_ALL, None) }.unwrap();
        let muted = || unsafe { endpoint.GetMute().unwrap().as_bool() };
        let initial = muted();
        let mut mute = mute::AutoMute::default();
        mute.change(&input.device, true).unwrap();
        assert!(muted());
        {
            let mut already_muted = mute::AutoMute::default();
            already_muted.change(&input.device, true).unwrap();
            already_muted.restore().unwrap();
            assert!(muted());
        }
        // Local test signal only, no device transport or recording.
        let mut block = [0; BLOCK_BYTES];
        for (i, frame) in block.as_chunks_mut::<4>().0.iter_mut().enumerate() {
            let value = (256.0 * (std::f32::consts::TAU * i as f32 / 48.0).sin()) as i16;
            frame[..2].copy_from_slice(&value.to_le_bytes());
            frame[2..].copy_from_slice(&value.to_le_bytes());
        }
        let mut packet = Vec::new();
        let mut matched = 0;
        for _ in 0..36 {
            output.push(Some(&block)).unwrap();
            std::thread::sleep(Duration::from_millis(5));
            while input.packet(&mut packet).unwrap() {
                let (frames, _) = packet.as_chunks::<4>();
                let mut re = 0.0;
                let mut im = 0.0;
                for (i, frame) in frames.iter().enumerate() {
                    let s = f64::from(i16::from_le_bytes([frame[0], frame[1]]));
                    let phase = std::f64::consts::TAU * i as f64 / 48.0;
                    re += s * phase.cos();
                    im += s * phase.sin();
                }
                if frames.len() >= 48 && re.hypot(im) > 20.0 * frames.len() as f64 {
                    matched += 1;
                }
            }
        }
        drop(output);
        assert!(muted());
        mute.restore().unwrap();
        assert_eq!(muted(), initial);
        assert!(matched >= 3, "test signal was absent from loopback");
    }

    #[tokio::test]
    async fn fragmented_stereo_idle_and_stop() {
        let (pc, mut phone) = tokio::io::duplex(67);
        let state = AudioState::default();
        state.begin(true).unwrap();
        let running = Cell::new(true);
        let mut step = 0;
        let sender = transmit(
            pc,
            &state,
            || running.get(),
            |pcm| {
                step += 1;
                if step == 2 {
                    pcm.extend(vec![9; 5760]);
                }
                Ok(step == 2)
            },
        );
        let receiver = async {
            for size in [0, 4096, 1664] {
                assert_eq!(phone.read_u16().await.unwrap(), size);
                let mut data = vec![0; size as usize];
                phone.read_exact(&mut data).await.unwrap();
                assert!(data.iter().all(|&v| v == 9));
                phone.write_u8(1).await.unwrap();
            }
            assert_eq!(state.status(), Phase::Playing);
            running.set(false);
            assert_eq!(phone.read_u16().await.unwrap(), u16::MAX);
        };
        let (result, _) = tokio::join!(sender, receiver);
        result.unwrap();
    }

    #[tokio::test]
    async fn full_ack_window_preserves_split_packet_and_stops_reading_mixer() {
        let (pc, mut phone) = tokio::io::duplex(8192);
        let state = AudioState::default();
        state.begin(true).unwrap();
        let count = Cell::new(0);
        let running = Cell::new(true);
        let sender = transmit(
            pc,
            &state,
            || running.get(),
            |pcm| {
                count.set(count.get() + 1);
                match count.get() {
                    MAX_PENDING => pcm.resize(MAX_BYTES + 8, 42),
                    i if i < MAX_PENDING => pcm.extend([0; 4]),
                    _ => return Ok(false),
                }
                Ok(true)
            },
        );
        let receiver = async {
            for _ in 1..MAX_PENDING {
                assert_eq!(phone.read_u16().await.unwrap(), 4);
                assert_eq!(phone.read_u32().await.unwrap(), 0);
            }
            assert_eq!(phone.read_u16().await.unwrap(), MAX_BYTES as u16);
            let mut data = [0; MAX_BYTES];
            phone.read_exact(&mut data).await.unwrap();
            assert_eq!(data, [42; MAX_BYTES]);
            sleep(Duration::from_millis(60)).await;
            assert_eq!(count.get(), MAX_PENDING);
            assert_eq!(state.status(), Phase::Starting);
            phone.write_all(&[1; MAX_PENDING]).await.unwrap();
            assert_eq!(phone.read_u16().await.unwrap(), 8);
            assert_eq!(phone.read_u64().await.unwrap(), u64::from_be_bytes([42; 8]));
            running.set(false);
            assert_eq!(phone.read_u16().await.unwrap(), u16::MAX);
        };
        let (result, _) = tokio::join!(sender, receiver);
        result.unwrap();
        assert_eq!(state.status(), Phase::Playing);
    }

    #[test]
    #[ignore = "needs a live default Windows output, no audio is retained or forwarded"]
    fn open_local_render_loopback() {
        let input = Loopback::open().unwrap();
        let mut packet = Vec::new();
        for _ in 0..60 {
            while input.packet(&mut packet).unwrap() {
                assert!(!packet.is_empty() && packet.len() % 4 == 0);
            }
            std::thread::sleep(Duration::from_millis(4));
        }
    }
}
