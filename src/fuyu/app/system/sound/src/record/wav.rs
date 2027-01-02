use std::{
    fs::File,
    io::{self, Seek, SeekFrom, Write},
};

use app_system_base::{Error, Result, blob::Blobs};
use fuyu_system_sound::record::{BITS_PER_SAMPLE, CHANNELS, SAMPLE_RATE};

const HEADER_BYTES: usize = 44;
const FLUSH_BYTES: usize = 16 * 1024;
const METER_WINDOW: usize = (SAMPLE_RATE as usize) * 80 / 1000;

pub fn wav_header(data_bytes: u32) -> [u8; HEADER_BYTES] {
    let mut header = [0u8; HEADER_BYTES];
    let block_align = CHANNELS * (BITS_PER_SAMPLE / 8);
    let byte_rate = SAMPLE_RATE * u32::from(block_align);
    header[0..4].copy_from_slice(b"RIFF");
    header[4..8].copy_from_slice(&data_bytes.saturating_add(36).to_le_bytes());
    header[8..12].copy_from_slice(b"WAVE");
    header[12..16].copy_from_slice(b"fmt ");
    header[16..20].copy_from_slice(&16u32.to_le_bytes());
    header[20..22].copy_from_slice(&1u16.to_le_bytes());
    header[22..24].copy_from_slice(&CHANNELS.to_le_bytes());
    header[24..28].copy_from_slice(&SAMPLE_RATE.to_le_bytes());
    header[28..32].copy_from_slice(&byte_rate.to_le_bytes());
    header[32..34].copy_from_slice(&block_align.to_le_bytes());
    header[34..36].copy_from_slice(&BITS_PER_SAMPLE.to_le_bytes());
    header[36..40].copy_from_slice(b"data");
    header[40..44].copy_from_slice(&data_bytes.to_le_bytes());
    header
}

pub struct Resampler {
    from_rate: f64,
    step: f64,
    position: f64,
    last: Option<f32>,
    mono: Vec<f32>,
}

impl Resampler {
    pub fn new(from_rate: f64) -> Self {
        let valid = if from_rate.is_finite() && from_rate >= 1.0 {
            from_rate
        } else {
            f64::from(SAMPLE_RATE)
        };
        Self {
            from_rate: valid,
            step: valid / f64::from(SAMPLE_RATE),
            position: 0.0,
            last: None,
            mono: Vec::new(),
        }
    }

    pub fn matches_rate(&self, rate: f64) -> bool {
        (self.from_rate - rate).abs() < 0.5
    }

    pub fn push(&mut self, samples: &[f32], channels: usize, out: &mut Vec<f32>) {
        out.clear();
        if samples.is_empty() || channels == 0 {
            return;
        }
        let source = if channels == 1 {
            samples
        } else {
            let frames = samples.len() / channels;
            self.mono.clear();
            self.mono.reserve(frames);
            let scale = 1.0 / channels as f32;
            for frame in samples.chunks_exact(channels) {
                let sum: f32 = frame
                    .iter()
                    .copied()
                    .filter(|sample| sample.is_finite())
                    .sum();
                self.mono.push((sum * scale).clamp(-1.0, 1.0));
            }
            &self.mono
        };
        if source.is_empty() {
            return;
        }
        if (self.step - 1.0).abs() < 1e-6 {
            out.extend(source.iter().copied().map(clean_sample));
            self.last = source.last().copied().map(clean_sample);
            return;
        }
        let before = self.last.unwrap_or_else(|| clean_sample(source[0]));
        let at = |index: f64| {
            if index < 0.0 {
                before
            } else {
                clean_sample(source[(index as usize).min(source.len() - 1)])
            }
        };
        let end = (source.len() - 1) as f64;
        out.reserve((source.len() as f64 / self.step) as usize + 2);
        while self.position <= end {
            let floor = self.position.floor();
            let part = (self.position - floor) as f32;
            out.push(at(floor) * (1.0 - part) + at(floor + 1.0) * part);
            self.position += self.step;
        }
        self.position -= source.len() as f64;
        self.last = source.last().copied().map(clean_sample);
    }
}

fn clean_sample(sample: f32) -> f32 {
    if sample.is_finite() {
        sample.clamp(-1.0, 1.0)
    } else {
        0.0
    }
}

pub fn to_pcm_i16(sample: f32) -> i16 {
    let clamped = clean_sample(sample);
    (clamped * 32_767.0).round().clamp(-32_768.0, 32_767.0) as i16
}

#[derive(Default)]
pub struct Meter {
    sum_sq: f64,
    peak: f32,
    count: usize,
}

impl Meter {
    pub fn push(&mut self, samples: &[f32]) -> Option<(f32, f32)> {
        let mut reported = None;
        for &raw in samples {
            let sample = clean_sample(raw);
            let abs = sample.abs();
            if abs > self.peak {
                self.peak = abs;
            }
            self.sum_sq += f64::from(sample) * f64::from(sample);
            self.count += 1;
            if self.count >= METER_WINDOW {
                let rms = (self.sum_sq / self.count as f64).sqrt().clamp(0.0, 1.0) as f32;
                reported = Some((rms, self.peak.clamp(0.0, 1.0)));
                self.sum_sq = 0.0;
                self.peak = 0.0;
                self.count = 0;
            }
        }
        reported
    }
}

pub struct WavWriter {
    file: File,
    buf: Vec<u8>,
    samples_written: u64,
    max_samples: u64,
}

impl WavWriter {
    pub fn create(max_seconds: u32) -> Result<Self> {
        let mut file = tempfile::tempfile()
            .map_err(|error| Error::failed(format!("cannot create temporary audio file: {error}")))?;
        file.write_all(&wav_header(0))
            .map_err(|error| Error::failed(format!("cannot initialize temporary audio file: {error}")))?;
        Ok(Self {
            file,
            buf: Vec::with_capacity(FLUSH_BYTES),
            samples_written: 0,
            max_samples: u64::from(max_seconds).saturating_mul(u64::from(SAMPLE_RATE)),
        })
    }

    pub fn push(&mut self, samples: &[f32]) -> io::Result<bool> {
        let remaining = self.max_samples.saturating_sub(self.samples_written);
        let take = samples
            .len()
            .min(usize::try_from(remaining).unwrap_or(usize::MAX));
        for &sample in &samples[..take] {
            self.buf.extend_from_slice(&to_pcm_i16(sample).to_le_bytes());
            if self.buf.len() >= FLUSH_BYTES {
                self.file.write_all(&self.buf)?;
                self.buf.clear();
            }
        }
        self.samples_written += take as u64;
        Ok(self.samples_written >= self.max_samples)
    }

    pub fn elapsed_ms(&self) -> u64 {
        self.samples_written
            .saturating_mul(1_000)
            / u64::from(SAMPLE_RATE)
    }

    pub fn finalize_into(mut self, blobs: &Blobs, owner: &str) -> Result<(u64, u64, u64)> {
        if !self.buf.is_empty() {
            self.file
                .write_all(&self.buf)
                .map_err(|error| Error::failed(format!("cannot flush audio data: {error}")))?;
            self.buf.clear();
        }
        let data_bytes = u32::try_from(self.samples_written.saturating_mul(2))
            .map_err(|_| Error::failed("recording exceeds WAV size limit"))?;
        self.file
            .seek(SeekFrom::Start(0))
            .and_then(|_| self.file.write_all(&wav_header(data_bytes)))
            .and_then(|_| self.file.flush())
            .and_then(|_| self.file.seek(SeekFrom::Start(0)))
            .map_err(|error| Error::failed(format!("cannot finalize WAV header: {error}")))?;
        let blob = blobs.put_from(owner, &mut self.file)?;
        let size = HEADER_BYTES as u64 + u64::from(data_bytes);
        let duration_ms = self.elapsed_ms();
        Ok((blob, size, duration_ms))
    }
}

pub struct SessionWriter {
    writer: WavWriter,
    resampler: Option<Resampler>,
    resampled: Vec<f32>,
    meter: Meter,
}

impl SessionWriter {
    pub fn new(max_seconds: u32) -> Result<Self> {
        Ok(Self {
            writer: WavWriter::create(max_seconds)?,
            resampler: None,
            resampled: Vec::new(),
            meter: Meter::default(),
        })
    }

    pub fn push(
        &mut self,
        rate: f64,
        channels: usize,
        samples: &[f32],
    ) -> io::Result<(Option<(f32, f32)>, bool)> {
        let resampler = match &mut self.resampler {
            Some(existing) if existing.matches_rate(rate) => existing,
            slot => slot.insert(Resampler::new(rate)),
        };
        resampler.push(samples, channels, &mut self.resampled);
        let meter = self.meter.push(&self.resampled);
        let reached_limit = self.writer.push(&self.resampled)?;
        Ok((meter, reached_limit))
    }

    pub fn elapsed_ms(&self) -> u64 {
        self.writer.elapsed_ms()
    }

    pub fn finalize_into(self, blobs: &Blobs, owner: &str) -> Result<(u64, u64, u64)> {
        self.writer.finalize_into(blobs, owner)
    }
}
