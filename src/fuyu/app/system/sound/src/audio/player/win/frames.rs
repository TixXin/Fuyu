use fuyu_system_sound::audio::MAX_SOUND_BYTES;

use super::{Pcm, Playback};

pub(super) const BUFFERS: usize = 3;
const MAX_BUFFER: usize = 64 * 1024;
const MAX_QUEUED: usize = 192 * 1024;

pub(super) struct Frames {
    pcm: Pcm,
    playback: Playback,
    pub bytes_per_second: u32,
    pub buffer_size: usize,
    width: usize,
    offset: usize,
    elapsed: u64,
    fade: u64,
    remaining: u64,
}

impl Frames {
    pub fn new(mut pcm: Pcm, playback: Playback) -> Result<Self, String> {
        let invalid = "Invalid PCM format or size.";
        let block = pcm.block();
        let width = usize::from(block);
        if pcm.sample_rate == 0 || !(1..=8).contains(&pcm.channels)
            || !matches!(pcm.bits, 8 | 16 | 24 | 32) || width == 0
            || pcm.data.is_empty() || pcm.data.len() > MAX_SOUND_BYTES
            || !pcm.data.len().is_multiple_of(width) || !playback.volume.is_finite()
        {
            return Err(invalid.into());
        }
        let bytes_per_second = pcm.sample_rate.checked_mul(u32::from(block)).ok_or(invalid)?;
        let frames = (pcm.sample_rate.div_ceil(20) as usize).min(MAX_BUFFER / width);
        let buffer_size = frames.checked_mul(width).ok_or(invalid)?;
        if buffer_size == 0 || buffer_size.checked_mul(BUFFERS).ok_or(invalid)? > MAX_QUEUED {
            return Err(invalid.into());
        }
        let mut remaining = if playback.looping { u64::MAX } else { (pcm.data.len() / width) as u64 };
        if let Some(limit) = playback.limit {
            let nanos = limit.as_nanos().checked_mul(u128::from(pcm.sample_rate)).ok_or(invalid)?;
            let count = (nanos + 500_000_000) / 1_000_000_000;
            remaining = remaining.min(u64::try_from(count).map_err(|_| invalid)?);
            if remaining == 0 {
                return Err("The sound is empty.".into());
            }
        }
        let fade = if playback.volume == 0.0 {
            0
        } else {
            u64::from(pcm.sample_rate)
                .checked_mul(u64::from(playback.fade_in_ms))
                .ok_or(invalid)?
                .div_ceil(1000)
        };
        if fade == 0 {
            pcm.scale(playback.initial());
        }
        Ok(Self {
            pcm, playback, bytes_per_second, buffer_size, width, offset: 0, elapsed: 0,
            fade, remaining,
        })
    }

    pub fn fill(&mut self, out: &mut [u8]) -> usize {
        let frames = self.remaining.min((out.len() / self.width) as u64);
        let bytes = frames as usize * self.width;
        let mut copied = 0;
        while copied < bytes {
            let take = (bytes - copied).min(self.pcm.data.len() - self.offset);
            out[copied..copied + take].copy_from_slice(&self.pcm.data[self.offset..self.offset + take]);
            self.offset = (self.offset + take) % self.pcm.data.len();
            copied += take;
        }
        if self.fade > 0 {
            let rising = frames.min(self.fade - self.elapsed) as usize * self.width;
            for frame in out[..rising].chunks_exact_mut(self.width) {
                let fraction = self.elapsed as f64 / self.fade as f64;
                let gain = (f64::from(self.playback.volume) * fraction) as f32;
                Pcm::scale_samples(self.pcm.bits, frame, gain);
                self.elapsed += 1;
            }
            Pcm::scale_samples(self.pcm.bits, &mut out[rising..bytes], self.playback.volume);
        }
        self.remaining -= frames;
        bytes
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn stereo() -> Pcm {
        let frame = [10_000i16.to_le_bytes(), (-10_000i16).to_le_bytes()].concat();
        Pcm { sample_rate: 100, channels: 2, bits: 16, data: frame.repeat(7) }
    }

    fn rising() -> Playback {
        Playback { fade_in_ms: 20_000, ..Playback::plain(0.35, true) }
    }

    #[test]
    fn first_frame_is_silent_and_all_loops_share_one_ramp() {
        let mut source = Frames::new(stereo(), rising()).unwrap();
        let mut buffer = vec![0xff; source.buffer_size];
        let mut levels = Vec::new();
        while levels.len() < 2_015 {
            assert_eq!(source.fill(&mut buffer), buffer.len());
            for frame in buffer.as_chunks::<4>().0 {
                let left = i16::from_le_bytes([frame[0], frame[1]]);
                let right = i16::from_le_bytes([frame[2], frame[3]]);
                assert!((left + right).abs() <= 1);
                levels.push(left);
            }
        }
        assert_eq!(levels[0], 0);
        for (frame, expected) in [(7, 12), (1_000, 1_750), (2_000, 3_500), (2_014, 3_500)] {
            assert!((levels[frame] - expected).abs() <= 1);
        }
        assert!(levels.windows(2).all(|pair| (0..=2).contains(&(pair[1] - pair[0]))));
        assert!(levels[2_000..].iter().all(|level| *level == levels[2_000]));
    }

    #[test]
    fn unsigned_and_signed_formats_start_with_a_whole_silent_frame() {
        for bits in [8, 16, 24, 32] {
            let width = usize::from(bits / 8) * 2;
            let pcm = Pcm { sample_rate: 100, channels: 2, bits, data: vec![0x55; width] };
            let mut source = Frames::new(pcm, rising()).unwrap();
            let mut buffer = vec![0x55; width];
            assert_eq!(source.fill(&mut buffer), width);
            assert_eq!(buffer, vec![if bits == 8 { 128 } else { 0 }; width]);
        }
    }

    #[test]
    fn one_shot_and_timed_repeats_end_at_whole_frames() {
        for (looping, count) in [(false, 7), (true, 21)] {
            let playback = Playback {
                looping, limit: Some(std::time::Duration::from_millis(210)), ..rising()
            };
            let mut source = Frames::new(stereo(), playback).unwrap();
            let mut received = 0;
            let mut buffer = [0u8; 19];
            while received < count {
                let size = source.fill(&mut buffer);
                assert!(size > 0 && size.is_multiple_of(4));
                received += size / 4;
            }
            assert_eq!(received, count);
            assert_eq!(source.fill(&mut buffer), 0);
        }
    }

    #[test]
    fn no_fade_starts_at_the_target_and_zero_never_rises() {
        for (playback, level) in [
            (Playback::plain(0.35, true), 3_500),
            (Playback { volume: 0.0, ..rising() }, 0),
        ] {
            let mut source = Frames::new(stereo(), playback).unwrap();
            let mut buffer = [0u8; 32];
            for _ in 0..260 {
                assert_eq!(source.fill(&mut buffer), buffer.len());
                for frame in buffer.as_chunks::<4>().0 {
                    let left = i16::from_le_bytes([frame[0], frame[1]]);
                    assert!((left - level).abs() <= 1);
                }
            }
        }
    }

    #[test]
    fn malformed_formats_cannot_overflow_or_allocate_unbounded_buffers() {
        for pcm in [
            Pcm { channels: 0, ..stereo() },
            Pcm { channels: u16::MAX, ..stereo() },
            Pcm { sample_rate: 0, ..stereo() },
            Pcm { sample_rate: u32::MAX, ..stereo() },
            Pcm { data: vec![0; 5], ..stereo() },
        ] {
            assert!(Frames::new(pcm, rising()).is_err());
        }
        let pcm = Pcm { sample_rate: 384_000, channels: 6, bits: 24, data: vec![0; 18] };
        let source = Frames::new(pcm, rising()).unwrap();
        assert!(source.buffer_size.is_multiple_of(18));
        assert!(source.buffer_size <= MAX_BUFFER && source.buffer_size * BUFFERS <= MAX_QUEUED);
    }
}
