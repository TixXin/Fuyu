pub(crate) fn encode_pcm_wav(sample_rate: u32, channels: u16, pcm: &[u8]) -> Vec<u8> {
    let data_len = u32::try_from(pcm.len()).unwrap_or(u32::MAX);
    let pcm = &pcm[..data_len as usize];
    let block_align = channels.saturating_mul(2);
    let byte_rate = sample_rate.saturating_mul(u32::from(block_align));
    let mut out = Vec::with_capacity(44 + pcm.len());
    out.extend_from_slice(b"RIFF");
    out.extend_from_slice(&data_len.saturating_add(36).to_le_bytes());
    out.extend_from_slice(b"WAVE");
    out.extend_from_slice(b"fmt ");
    out.extend_from_slice(&16u32.to_le_bytes());
    out.extend_from_slice(&1u16.to_le_bytes());
    out.extend_from_slice(&channels.to_le_bytes());
    out.extend_from_slice(&sample_rate.to_le_bytes());
    out.extend_from_slice(&byte_rate.to_le_bytes());
    out.extend_from_slice(&block_align.to_le_bytes());
    out.extend_from_slice(&16u16.to_le_bytes());
    out.extend_from_slice(b"data");
    out.extend_from_slice(&data_len.to_le_bytes());
    out.extend_from_slice(pcm);
    out
}

pub(crate) fn scale_pcm_wav(wav: &[u8], volume: f32) -> Vec<u8> {
    let gain = if volume.is_finite() { volume.clamp(0.0, 1.0) } else { 1.0 };
    let mut out = wav.to_vec();
    if gain >= 0.999 || out.len() < 44 || &out[0..4] != b"RIFF" || &out[8..12] != b"WAVE" {
        return out;
    }
    let mut offset = 12usize;
    let mut is_pcm16 = false;
    let mut data_range: Option<(usize, usize)> = None;
    while offset + 8 <= out.len() {
        let id = &out[offset..offset + 4];
        let size = u32::from_le_bytes([out[offset + 4], out[offset + 5], out[offset + 6], out[offset + 7]]) as usize;
        let start = offset + 8;
        let end = start.saturating_add(size).min(out.len());
        if id == b"fmt " && end >= start + 16 {
            let format = u16::from_le_bytes([out[start], out[start + 1]]);
            let bits = u16::from_le_bytes([out[start + 14], out[start + 15]]);
            is_pcm16 = format == 1 && bits == 16;
        } else if id == b"data" {
            data_range = Some((start, end));
        }
        let step = size.saturating_add(size & 1);
        offset = start.saturating_add(step);
    }
    if !is_pcm16 {
        return out;
    }
    let Some((start, end)) = data_range else {
        return out;
    };
    let mut pos = start;
    while pos + 1 < end {
        let sample = i16::from_le_bytes([out[pos], out[pos + 1]]);
        let scaled = (f32::from(sample) * gain).round().clamp(f32::from(i16::MIN), f32::from(i16::MAX)) as i16;
        let bytes = scaled.to_le_bytes();
        out[pos] = bytes[0];
        out[pos + 1] = bytes[1];
        pos += 2;
    }
    out
}

#[cfg(test)]
mod tests {
    use super::{encode_pcm_wav, scale_pcm_wav};

    #[test]
    fn encodes_a_valid_pcm16_wave_header_and_scales_samples() {
        let pcm = [1000i16, -2000i16].iter().flat_map(|sample| sample.to_le_bytes()).collect::<Vec<_>>();
        let wav = encode_pcm_wav(44_100, 1, &pcm);
        assert_eq!(&wav[0..4], b"RIFF");
        assert_eq!(&wav[8..12], b"WAVE");
        assert_eq!(wav.len(), 48);
        let halved = scale_pcm_wav(&wav, 0.5);
        assert_eq!(i16::from_le_bytes([halved[44], halved[45]]), 500);
        assert_eq!(i16::from_le_bytes([halved[46], halved[47]]), -1000);
        let muted = scale_pcm_wav(&wav, 0.0);
        assert_eq!(&muted[44..48], &[0, 0, 0, 0]);
        assert_eq!(scale_pcm_wav(&wav, 1.0), wav);
    }
}
