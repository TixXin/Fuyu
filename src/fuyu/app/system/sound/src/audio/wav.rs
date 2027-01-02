#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Pcm {
    pub sample_rate: u32,
    pub channels: u16,
    pub bits: u16,
    pub data: Vec<u8>,
}

const FORMAT_PCM: u16 = 1;
const FORMAT_EXTENSIBLE: u16 = 0xFFFE;
const SUBTYPE_PCM: [u8; 16] = [
    0x01, 0x00, 0x00, 0x00, 0x00, 0x00, 0x10, 0x00, 0x80, 0x00, 0x00, 0xAA, 0x00, 0x38, 0x9B, 0x71,
];

impl Pcm {
    pub fn block(&self) -> u16 {
        self.channels.checked_mul(self.bits / 8).unwrap_or(0)
    }

    pub fn parse(wav: &[u8]) -> Option<Self> {
        if wav.get(0..4)? != b"RIFF" || wav.get(8..12)? != b"WAVE" {
            return None;
        }
        let mut offset = 12usize;
        let mut format = None;
        let mut data = None;
        while let Some(header) = wav.get(offset..offset + 8) {
            let size = u32::from_le_bytes(header[4..8].try_into().ok()?) as usize;
            let start = offset + 8;
            let body = &wav[start..start.saturating_add(size).min(wav.len())];
            match &header[0..4] {
                b"fmt " if body.len() >= 16 => {
                    let field = |at: usize| u16::from_le_bytes([body[at], body[at + 1]]);
                    let kind = field(0);
                    let rate = u32::from_le_bytes([body[4], body[5], body[6], body[7]]);
                    let valid = kind == FORMAT_PCM
                        || (kind == FORMAT_EXTENSIBLE
                            && body.len() >= 40
                            && field(16) >= 22
                            && body[24..40] == SUBTYPE_PCM);
                    format = valid.then(|| (field(2), rate, field(14)));
                }
                b"data" => data = Some(body),
                _ => {}
            }
            offset = start.saturating_add(size).saturating_add(size & 1);
        }
        let (channels, sample_rate, bits) = format?;
        let supported =
            matches!(bits, 8 | 16 | 24 | 32) && (1..=8).contains(&channels) && sample_rate > 0;
        if !supported {
            return None;
        }
        let block = usize::from(channels.checked_mul(bits / 8)?);
        let data = data?;
        let whole = data.len() - data.len() % block;
        (whole > 0).then(|| Self {
            sample_rate,
            channels,
            bits,
            data: data[..whole].to_vec(),
        })
    }

    #[cfg(any(windows, test))]
    pub fn scale(&mut self, volume: f32) {
        let gain = if volume.is_finite() {
            volume.clamp(0.0, 1.0)
        } else {
            1.0
        };
        Self::scale_samples(self.bits, &mut self.data, gain);
    }

    #[cfg(any(windows, test))]
    pub fn scale_samples(bits: u16, samples: &mut [u8], gain: f32) {
        if gain >= 1.0 {
            return;
        }
        match bits {
            8 => {
                for sample in samples {
                    let level = f32::from(*sample) - 128.0;
                    *sample = (level * gain + 128.0).round() as u8;
                }
            }
            bits => {
                let width = usize::from(bits / 8);
                for sample in samples.chunks_exact_mut(width) {
                    let mut bytes = [0u8; 4];
                    bytes[4 - width..].copy_from_slice(sample);
                    let scaled = (f64::from(i32::from_le_bytes(bytes)) * f64::from(gain)) as i32;
                    sample.copy_from_slice(&scaled.to_le_bytes()[4 - width..]);
                }
            }
        }
    }

    #[cfg(any(windows, test))]
    pub fn append_16bit_as_stereo(
        channels: u16,
        samples: &[u8],
        carry: &mut Vec<u8>,
        into: &mut Vec<u8>,
        limit: usize,
    ) -> bool {
        if channels <= 2 {
            if into.len().saturating_add(samples.len()) > limit {
                return false;
            }
            into.extend_from_slice(samples);
            return true;
        }
        let ch_count = usize::from(channels);
        let frame_bytes = ch_count * 2;
        let frames = carry.len().saturating_add(samples.len()) / frame_bytes;
        let out_bytes = frames.saturating_mul(4);
        if into.len().saturating_add(out_bytes) > limit {
            return false;
        }
        into.reserve(out_bytes);
        let mut rest = samples;
        if !carry.is_empty() {
            let need = frame_bytes - carry.len();
            if rest.len() < need {
                carry.extend_from_slice(rest);
                return true;
            }
            carry.extend_from_slice(&rest[..need]);
            rest = &rest[need..];
            into.extend_from_slice(&fold_frame_16bit(ch_count, carry));
            carry.clear();
        }
        let chunks = rest.chunks_exact(frame_bytes);
        carry.extend_from_slice(chunks.remainder());
        for frame in chunks {
            into.extend_from_slice(&fold_frame_16bit(ch_count, frame));
        }
        true
    }
}

#[cfg(any(windows, test))]
fn fold_frame_16bit(channels: usize, frame: &[u8]) -> [u8; 4] {
    let at = |index: usize| i32::from(i16::from_le_bytes([frame[index * 2], frame[index * 2 + 1]]));
    let mut left = at(0);
    let mut right = at(1);
    if channels == 3 {
        let center = at(2) * 724 / 1024;
        left += center;
        right += center;
    } else if channels == 4 {
        left += at(2) * 724 / 1024;
        right += at(3) * 724 / 1024;
    } else {
        let center = at(2) * 724 / 1024;
        left += center;
        right += center;
        for idx in 4..channels {
            let surround = at(idx) * 724 / 1024;
            if idx % 2 == 0 {
                left += surround;
            } else {
                right += surround;
            }
        }
    }
    let clamp = |v: i32| v.clamp(i32::from(i16::MIN), i32::from(i16::MAX)) as i16;
    let l = clamp(left).to_le_bytes();
    let r = clamp(right).to_le_bytes();
    [l[0], l[1], r[0], r[1]]
}

#[cfg(test)]
mod tests;
