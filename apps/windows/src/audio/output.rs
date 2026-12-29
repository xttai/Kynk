//! WASAPI shared-mode playback. All COM objects stay on the audio worker.
mod gap;
use rustinput_device::Transport;
use windows::{
    Win32::{
        Media::{Audio::*, timeBeginPeriod, timeEndPeriod},
        System::Com::*,
    },
    core::Result,
};

const RATE: u32 = 48_000;
const FRAME: u32 = 4; // PCM16 stereo
const FRAMES: u32 = RATE / 200; // 5 ms
pub(super) const BLOCK_BYTES: usize = (FRAMES * FRAME) as usize;
const MS: u32 = RATE / 1000;
const USB_START: u32 = 20 * MS;
const WIRELESS_START: u32 = 30 * MS;
const MAX_RESERVE: u32 = 20 * MS;
const MAX_BRIDGE: u32 = 125 * MS;
const WINDOW: u32 = RATE / FRAMES / 2;

// The Android and Windows clocks are independent. Average half a second
// of padding to avoid reacting to each mixer tick or wireless burst.
#[derive(Default)]
struct Pacing {
    blocks: u32,
    sum: u32,
    base: u32,
    hold: u32,
    bridging: bool,
    inserted: u32,
    cooldown: u32,
    reserve: u32,
    adjustment: i32,
}

impl Pacing {
    fn new(transport: &Transport) -> Self {
        Self {
            base: if *transport == Transport::Wireless {
                WIRELESS_START
            } else {
                USB_START
            },
            ..Default::default()
        }
    }

    fn target(&self) -> u32 {
        self.base + self.reserve
    }

    // A single 10 ms mixer read can drain a nearly empty queue between
    // watchdog ticks. Count each delayed packet only once, even if we need
    // several short bridges before the real audio resumes.
    fn bridge_blocks(&self, queued: u32) -> u32 {
        if queued < 12 * MS {
            // A 10 ms queue can disappear in one tick on USB, too. Keep
            // two mixer periods on wireless to tolerate a late worker wake.
            let fill = if self.base == WIRELESS_START { 20 } else { 15 };
            (fill * MS - queued).div_ceil(FRAMES)
        } else {
            0
        }
    }

    fn late(&mut self) {
        self.inserted = (self.inserted + FRAMES).min(MAX_BRIDGE);
        self.cooldown = 5;
        if !self.bridging {
            self.bridging = true;
            self.reserve = (self.reserve + FRAMES).min(MAX_RESERVE);
            self.hold = 6;
        }
    }

    // Shorten at most one matching period per 100 ms, and only to
    // recover extra audio inserted by a bridge. Give ADB time to refill.
    fn recovery_budget(&mut self, queued: u32) -> u32 {
        if self.bridging || self.inserted < MS {
            return 0;
        }
        if self.cooldown > 0 {
            self.cooldown -= 1;
            return 0;
        }
        if queued <= self.target() + FRAMES {
            self.inserted = 0;
            return 0;
        }
        if queued < self.target() + 12 * MS {
            return 0;
        }
        self.cooldown = 19;
        self.inserted
    }

    fn observe(&mut self, queued: u32) -> Option<f32> {
        self.blocks += 1;
        self.sum += queued;
        if self.blocks < WINDOW {
            return None;
        }
        // Hold for three seconds, then shed 1 ms per second. The clock
        // correction is gradual even when no matching overlap is available.
        if self.hold > 0 {
            self.hold -= 1;
        } else {
            self.reserve = self.reserve.saturating_sub(MS / 2);
        }
        let error = (self.sum / self.blocks) as i32 - self.target() as i32;
        self.blocks = 0;
        self.sum = 0;
        // Only speed up beyond 0.15% when a late burst left a large backlog.
        let desired = if error.unsigned_abs() <= 2 * MS {
            0
        } else if error > (10 * MS) as i32 {
            (error / 5).min(192)
        } else {
            (error / 6).clamp(-72, 72)
        };
        let limit = if desired > 72 || self.adjustment > 72 {
            48
        } else {
            24
        };
        let step = (desired - self.adjustment).clamp(-limit, limit);
        if step == 0 {
            return None;
        }
        self.adjustment += step;
        Some((RATE as i32 + self.adjustment) as f32)
    }
}

pub(super) struct Apartment;
impl Drop for Apartment {
    fn drop(&mut self) {
        // SAFETY: paired with successful CoInitializeEx on this same thread.
        unsafe { CoUninitialize() }
    }
}

pub(super) struct Output {
    gap: gap::Gap,
    pacing: Pacing,
    clock: Option<IAudioClockAdjustment>,
    render: IAudioRenderClient,
    client: IAudioClient,
    capacity: u32,
    started: bool,
    fine_timer: bool,
    // Release the audio interfaces before uninitializing COM.
    _apartment: Apartment,
}

impl Output {
    pub(super) fn open(transport: &Transport) -> Result<Self> {
        let format = WAVEFORMATEX {
            wFormatTag: WAVE_FORMAT_PCM as u16,
            nChannels: 2,
            nSamplesPerSec: RATE,
            nAvgBytesPerSec: RATE * FRAME,
            nBlockAlign: FRAME as u16,
            wBitsPerSample: 16,
            cbSize: 0,
        };
        // SAFETY: the worker owns all interfaces and the format lives through
        // Initialize. Let the system mix/resample for the default output.
        unsafe {
            CoInitializeEx(None, COINIT_MULTITHREADED).ok()?;
            let apartment = Apartment;
            let devices: IMMDeviceEnumerator =
                CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL)?;
            let device = devices.GetDefaultAudioEndpoint(eRender, eMultimedia)?;
            let open = |flags| -> Result<IAudioClient> {
                let client: IAudioClient = device.Activate(CLSCTX_ALL, None)?;
                client.Initialize(
                    AUDCLNT_SHAREMODE_SHARED,
                    AUDCLNT_STREAMFLAGS_AUTOCONVERTPCM
                        | AUDCLNT_STREAMFLAGS_SRC_DEFAULT_QUALITY
                        | flags,
                    800_000, // Room for bursts, not the startup delay.
                    0,
                    &format,
                    None,
                )?;
                Ok(client)
            };
            let (client, clock) = match open(AUDCLNT_STREAMFLAGS_RATEADJUST) {
                Ok(client) => {
                    let clock = client.GetService().ok();
                    (client, clock)
                }
                Err(_) => (open(0)?, None),
            };
            Ok(Self {
                gap: gap::Gap::new(),
                pacing: Pacing::new(transport),
                clock,
                capacity: client.GetBufferSize()?,
                render: client.GetService()?,
                client,
                started: false,
                fine_timer: false,
                _apartment: apartment,
            })
        }
    }

    pub(super) fn push(&mut self, block: Option<&[u8; BLOCK_BYTES]>) -> Result<()> {
        if let Some(data) = block {
            let mixed = self.gap.receive(data);
            let result = self.write(mixed.as_ref().unwrap_or(data));
            self.pacing.bridging = false;
            return result;
        }
        // SAFETY: the audio worker owns the client until playback ends.
        let queued = unsafe { self.client.GetCurrentPadding()? };
        if self.started {
            for _ in 0..self.pacing.bridge_blocks(queued) {
                let Some(block) = self.gap.bridge() else {
                    break;
                };
                self.pacing.late();
                self.write(&block)?;
            }
        }
        Ok(())
    }

    fn write(&mut self, block: &[u8; BLOCK_BYTES]) -> Result<()> {
        // SAFETY: one writer, each successful GetBuffer is paired with a
        // ReleaseBuffer for exactly the same number of whole stereo frames.
        unsafe {
            let mut queued = self.client.GetCurrentPadding()?;
            // Recover from a long stall during digital silence. A very quiet
            // signal is still audio, so never use a volume threshold here.
            if queued >= self.pacing.target() + 20 * MS && block.iter().all(|&b| b == 0) {
                self.pacing.inserted = self.pacing.inserted.saturating_sub(FRAMES);
                return Ok(());
            }
            if self.started
                && let Some(rate) = self.pacing.observe(queued)
                && let Some(clock) = &self.clock
                && clock.SetSampleRate(rate).is_err()
            {
                self.clock = None;
            }
            if self.capacity.saturating_sub(queued) < FRAMES {
                // Give the mixer a chance to consume a period instead of
                // discarding an entire incoming packet at the first burst.
                let deadline = std::time::Instant::now() + std::time::Duration::from_millis(80);
                while self.capacity.saturating_sub(queued) < FRAMES {
                    if std::time::Instant::now() >= deadline {
                        return Err(AUDCLNT_E_BUFFER_TOO_LARGE.into());
                    }
                    std::thread::sleep(std::time::Duration::from_millis(3));
                    queued = self.client.GetCurrentPadding()?;
                }
            }
            let budget = self.pacing.recovery_budget(queued);
            let shorter = if budget > 0 {
                self.gap.shorten(budget)
            } else {
                None
            };
            let (data, frames) = match &shorter {
                Some((data, frames)) => {
                    self.pacing.inserted -= FRAMES - *frames;
                    (data, *frames)
                }
                None => (block, FRAMES),
            };
            let dest = self.render.GetBuffer(frames)?;
            std::ptr::copy_nonoverlapping(data.as_ptr(), dest, (frames * FRAME) as usize);
            self.render.ReleaseBuffer(frames, 0)?;
            if !self.started && queued + FRAMES >= self.pacing.base {
                self.client.Start()?;
                self.started = true;
                // A default Windows timer tick can exceed a mixer period.
                // Only request fine wakeups while this output is active.
                self.fine_timer = timeBeginPeriod(1) == 0;
            }
            Ok(())
        }
    }
}

impl Drop for Output {
    fn drop(&mut self) {
        // SAFETY: Stop runs before releasing the interfaces and apartment.
        if self.started {
            let _ = unsafe { self.client.Stop() };
        }
        if self.fine_timer {
            // SAFETY: paired with the successful request on this worker.
            let _ = unsafe { timeEndPeriod(1) };
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn window(pacing: &mut Pacing, queued: u32) -> Option<f32> {
        for _ in 1..WINDOW {
            assert_eq!(pacing.observe(queued), None);
        }
        pacing.observe(queued)
    }

    #[test]
    fn corrects_drift_in_small_bounded_steps_and_returns_to_nominal() {
        let mut pacing = Pacing::new(&Transport::Usb);
        assert_eq!(window(&mut pacing, USB_START), None);
        for rate in [48024., 48048., 48072.] {
            assert_eq!(window(&mut pacing, 30 * MS), Some(rate));
        }
        assert_eq!(window(&mut pacing, 30 * MS), None);
        for rate in [48048., 48024., 48000.] {
            assert_eq!(window(&mut pacing, USB_START), Some(rate));
        }
        assert_eq!(window(&mut pacing, USB_START - MS), None);
        assert_eq!(window(&mut pacing, 10 * MS), Some(47976.));
    }

    #[test]
    fn reserve_counts_separate_stalls_and_decays_after_recovery() {
        let mut pacing = Pacing::new(&Transport::Wireless);
        assert_eq!(pacing.target(), 30 * MS);
        for _ in 0..12 {
            pacing.late();
        }
        assert_eq!(pacing.target(), 35 * MS);
        for _ in 0..3 {
            pacing.bridging = false;
            pacing.late();
        }
        assert_eq!(pacing.target(), 50 * MS);
        for _ in 0..6 {
            window(&mut pacing, WIRELESS_START);
            assert_eq!(pacing.reserve, MAX_RESERVE);
        }
        for _ in 0..40 {
            window(&mut pacing, WIRELESS_START);
        }
        assert_eq!(pacing.reserve, 0);
        assert_eq!(pacing.target(), WIRELESS_START);
    }

    #[test]
    fn catch_up_requires_bridged_audio_and_a_real_backlog() {
        let mut pacing = Pacing::new(&Transport::Wireless);
        assert_eq!(pacing.recovery_budget(70 * MS), 0);
        pacing.late();
        assert_eq!(pacing.recovery_budget(70 * MS), 0);
        pacing.bridging = false;
        for _ in 0..5 {
            assert_eq!(pacing.recovery_budget(70 * MS), 0);
        }
        assert_eq!(pacing.recovery_budget(70 * MS), FRAMES);
        for _ in 0..19 {
            assert_eq!(pacing.recovery_budget(70 * MS), 0);
        }
        assert_eq!(pacing.recovery_budget(pacing.target()), 0);
        assert_eq!(pacing.recovery_budget(70 * MS), 0);
    }

    #[test]
    fn wireless_queue_bridges_before_the_last_full_mixer_tick() {
        let wifi = Pacing::new(&Transport::Wireless);
        let usb = Pacing::new(&Transport::Usb);
        assert_eq!(usb.base, 20 * MS);
        let mut queued = wifi.base - 10 * MS;
        assert_eq!(wifi.bridge_blocks(queued), 0);
        assert_eq!(wifi.bridge_blocks(10 * MS), 2);
        // Delaying a packet for 60 ms must not drain the output between
        // mixer ticks, even when the watchdog wakes 4 ms after each tick.
        for _ in 0..5 {
            assert!(queued >= 10 * MS);
            queued -= 10 * MS;
            assert!(queued > 0);
            queued += wifi.bridge_blocks(queued) * FRAMES;
            assert_eq!(queued, 20 * MS);
        }
        assert_eq!(usb.bridge_blocks(10 * MS), 1);
        assert!(usb.bridge_blocks(5 * MS) > 0);
    }

    #[test]
    #[ignore = "requires a Windows default playback device"]
    fn render_silence_and_reopen() {
        for _ in 0..2 {
            let mut output = Output::open(&Transport::Usb).unwrap();
            for _ in 0..8 {
                output.write(&[0; BLOCK_BYTES]).unwrap();
            }
            assert!(output.started);
            std::thread::sleep(std::time::Duration::from_millis(90));
            assert_eq!(unsafe { output.client.GetCurrentPadding().unwrap() }, 0);
        }
    }

    #[tokio::test]
    #[ignore = "requires a Windows playback device and real-time scheduling"]
    async fn late_pcm_bursts_on_real_output() {
        use super::super::{AudioState, Phase, play};
        use tokio::io::AsyncWriteExt;
        use tokio::time::{Duration, Instant, sleep_until};

        // Six bursts in one stream. Queue all late packets on recovery,
        // as ADB does. Use alternating one-bit samples, never user audio.
        let mut output = Output::open(&Transport::Wireless).unwrap();
        let state = AudioState::default();
        state.begin(false).unwrap();
        let (mut tx, rx) = tokio::io::duplex(32 * BLOCK_BYTES);
        let stalls = [25, 40, 55, 30, 145, 45];
        let total = stalls.len() * 100;
        let send = async {
            tx.write_all(b"\0\0raw").await.unwrap();
            let mut block = [0; BLOCK_BYTES];
            for pair in block.as_chunks_mut::<8>().0 {
                pair.copy_from_slice(&[1, 0, 1, 0, 255, 255, 255, 255]);
            }
            let start = Instant::now();
            for i in 0..total {
                let delay = if i % 100 == 50 { stalls[i / 100] } else { 0 };
                sleep_until(start + Duration::from_millis(5 * i as u64 + delay)).await;
                tx.write_all(&block).await.unwrap();
            }
        };
        let mut real = 0;
        let mut empty = 0;
        let mut last_write = Instant::now();
        let receive = play(
            rx,
            &state,
            || state.status() != Phase::Stopping,
            |block| {
                if output.started && unsafe { output.client.GetCurrentPadding().unwrap() } == 0 {
                    eprintln!(
                        "underrun before block {real}, real={}, last wake {:?}, inserted {}ms",
                        block.is_some(),
                        last_write.elapsed(),
                        output.pacing.inserted / MS
                    );
                    empty += 1;
                }
                last_write = Instant::now();
                output.push(block).map_err(std::io::Error::other)?;
                real += usize::from(block.is_some());
                if real == total {
                    state.stop();
                }
                Ok(())
            },
        );
        let (_, result) = tokio::join!(send, receive);
        result.unwrap();
        eprintln!("bursts {stalls:?} ms, received {real} blocks, empty queue observations {empty}");
        assert_eq!(real, total);
        assert_eq!(empty, 0);
        assert!(output.pacing.reserve > 0);
    }
}
