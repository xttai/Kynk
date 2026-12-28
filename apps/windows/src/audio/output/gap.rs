//! Short wireless stalls only. Fade back to the received stream over 2 ms.
use super::{BLOCK_BYTES, FRAMES, MS};

type Block = [u8; BLOCK_BYTES];
const N: usize = FRAMES as usize;
const HISTORY: usize = N * 4;
const FADE: usize = 2 * MS as usize;
const HOLD: usize = 15 * MS as usize;
const LIMIT: usize = super::MAX_BRIDGE as usize;

pub(super) struct Gap {
    history: Box<[[i16; 2]]>,
    period: usize,
    missing: usize,
}

impl Gap {
    pub fn new() -> Self {
        Self {
            history: vec![[0; 2]; HISTORY].into_boxed_slice(),
            period: N,
            missing: 0,
        }
    }

    // Match the end of the last real block against both channels together.
    // Only search on the first late packet, never in the normal playback path.
    fn best_period(&self) -> usize {
        (N..=HISTORY - FADE)
            .min_by_key(|&lag| {
                (HISTORY - FADE..HISTORY)
                    .step_by(2)
                    .map(|i| {
                        let [l, r] = self.history[i];
                        let [a, b] = self.history[i - lag];
                        u32::from(l.abs_diff(a)) + u32::from(r.abs_diff(b))
                    })
                    .sum::<u32>()
            })
            .unwrap()
    }

    fn continuation(&self, frame: usize, channel: usize) -> i32 {
        let age = self.missing + frame;
        let sample = self.history[HISTORY - self.period + age % self.period][channel];
        let gain = LIMIT.saturating_sub(age).min(LIMIT - HOLD);
        i32::from(sample) * gain as i32 / (LIMIT - HOLD) as i32
    }

    pub fn bridge(&mut self) -> Option<Block> {
        if self.missing >= LIMIT {
            return None;
        }
        if self.missing == 0 {
            if self.history[HISTORY - N..]
                .iter()
                .all(|frame| *frame == [0, 0])
            {
                return None;
            }
            self.period = self.best_period();
        }
        let mut data = [0; BLOCK_BYTES];
        for (i, bytes) in data.as_chunks_mut::<2>().0.iter_mut().enumerate() {
            *bytes = (self.continuation(i / 2, i % 2) as i16).to_le_bytes();
        }
        self.missing += N;
        Some(data)
    }

    pub fn receive(&mut self, data: &Block) -> Option<Block> {
        let mixed = (self.missing > 0).then(|| {
            let mut mixed = *data;
            for (i, bytes) in mixed
                .as_chunks_mut::<2>()
                .0
                .iter_mut()
                .take(FADE * 2)
                .enumerate()
            {
                let old = self.continuation(i / 2, i % 2);
                let new = i32::from(i16::from_le_bytes(*bytes));
                let sample = old + (new - old) * (i / 2 + 1) as i32 / FADE as i32;
                *bytes = (sample as i16).to_le_bytes();
            }
            mixed
        });
        self.missing = 0;
        self.history.copy_within(N.., 0);
        for (frame, data) in self.history[HISTORY - N..]
            .iter_mut()
            .zip(data.as_chunks::<4>().0)
        {
            *frame = [
                i16::from_le_bytes([data[0], data[1]]),
                i16::from_le_bytes([data[2], data[3]]),
            ];
        }
        mixed
    }

    // During catch-up only, look for a repeated 1–2.5 ms stereo period.
    // Test the full overlap, then blend both channels with the same phase
    // and length. Leave transients and unmatched blocks to clock correction.
    pub fn shorten(&self, limit: u32) -> Option<(Block, u32)> {
        let samples = &self.history[HISTORY - N..];
        let mut best = None;
        let mut lowest = u32::MAX;
        for lag in MS as usize..=(limit as usize).min(N / 2) {
            let mut error = [0u32; 2];
            let mut energy = [0u32; 2];
            for (a, b) in samples.iter().zip(&samples[lag..]) {
                for channel in 0..2 {
                    error[channel] += u32::from(a[channel].abs_diff(b[channel]));
                    energy[channel] +=
                        u32::from(a[channel].unsigned_abs()) + u32::from(b[channel].unsigned_abs());
                }
            }
            // A loud, steady channel must never mask an attack on the other.
            if energy != [0, 0] && (0..2).all(|i| error[i] * 8 <= energy[i]) {
                let score = (u64::from(error[0] + error[1]) * 65536
                    / u64::from(energy[0] + energy[1])) as u32;
                if score < lowest {
                    lowest = score;
                    best = Some(lag);
                    if score == 0 {
                        break;
                    }
                }
            }
        }
        let lag = best?;
        let count = N - lag;
        let mut block = [0; BLOCK_BYTES];
        for (i, frame) in block
            .as_chunks_mut::<4>()
            .0
            .iter_mut()
            .take(count)
            .enumerate()
        {
            for channel in 0..2 {
                let a = i32::from(samples[i][channel]);
                let b = i32::from(samples[i + lag][channel]);
                let value = a + (b - a) * i as i32 / (count - 1) as i32;
                frame[channel * 2..channel * 2 + 2].copy_from_slice(&(value as i16).to_le_bytes());
            }
        }
        Some((block, count as u32))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn stereo(l: i16, r: i16) -> Block {
        let mut block = [0; BLOCK_BYTES];
        for frame in block.as_chunks_mut::<4>().0 {
            frame[..2].copy_from_slice(&l.to_le_bytes());
            frame[2..].copy_from_slice(&r.to_le_bytes());
        }
        block
    }

    #[test]
    fn silence_stays_silent_and_a_gap_cannot_repeat_indefinitely() {
        let mut gap = Gap::new();
        assert!(gap.bridge().is_none());
        let signal = stereo(i16::MAX, i16::MIN);
        for _ in 0..4 {
            assert!(gap.receive(&signal).is_none());
        }
        assert_eq!(gap.bridge().unwrap(), signal);
        for _ in 1..LIMIT / N {
            assert!(gap.bridge().is_some());
        }
        assert!(gap.bridge().is_none());
        let recovered = gap.receive(&signal).unwrap();
        assert_eq!(&recovered[4 * FADE..], &signal[4 * FADE..]);
        assert!(gap.receive(&signal).is_none());
        assert!(gap.receive(&[0; BLOCK_BYTES]).is_none());
        assert!(gap.bridge().is_none());
    }

    #[test]
    fn stereo_crossfade_preserves_channels_and_limits_the_transition() {
        let mut gap = Gap::new();
        let original = stereo(12000, -12000);
        let next = stereo(-12000, 12000);
        for _ in 0..4 {
            gap.receive(&original);
        }
        gap.bridge().unwrap();
        let mixed = gap.receive(&next).unwrap();
        assert!(i16::from_le_bytes([mixed[0], mixed[1]]) > 11000);
        assert!(i16::from_le_bytes([mixed[2], mixed[3]]) < -11000);
        assert_eq!(&mixed[(FADE - 1) * 4..], &next[(FADE - 1) * 4..]);
    }

    #[test]
    fn bridge_fades_gradually_through_an_eighty_ms_stall() {
        let mut gap = Gap::new();
        for _ in 0..4 {
            gap.receive(&stereo(10000, -10000));
        }
        let mut previous = 10000;
        for i in 0..LIMIT / N {
            let b = gap.bridge().unwrap();
            let first = i16::from_le_bytes([b[0], b[1]]);
            assert!(first <= previous);
            if i == 16 {
                assert!(first > 3000);
            }
            previous = first;
        }
        assert!(previous < 500);
        assert!(gap.bridge().is_none());
    }

    #[test]
    fn catch_up_only_joins_matching_stereo_waveforms() {
        let mut gap = Gap::new();
        let mut signal = stereo(0, 0);
        assert!(gap.shorten(FRAMES).is_none());
        for (i, frame) in signal.as_chunks_mut::<4>().0.iter_mut().enumerate() {
            let sample = ((i % 96) as i16 - 48) * 600;
            frame[..2].copy_from_slice(&sample.to_le_bytes());
            frame[2..].copy_from_slice(&(-sample).to_le_bytes());
        }
        gap.receive(&signal);
        assert!(gap.shorten(60).is_none());
        let (short, frames) = gap.shorten(FRAMES).unwrap();
        assert_eq!(frames, FRAMES - 96);
        assert_eq!(
            &short[..frames as usize * 4],
            &signal[..frames as usize * 4]
        );
        let mut attack = stereo(0, 0);
        attack[384..388].fill(127);
        gap.receive(&attack);
        assert!(gap.shorten(FRAMES).is_none());
        let mut one_sided = stereo(30000, 0);
        one_sided[386..388].fill(16);
        gap.receive(&one_sided);
        assert!(gap.shorten(FRAMES).is_none());
    }
}
