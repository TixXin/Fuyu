const SAMPLE_RATE: u32 = 8_000;
const SAMPLES: usize = 2_800;

pub const CHIME_FILE: &str = "chime.wav";

pub fn gentle_chime_wav() -> Vec<u8> {
    let data_bytes = (SAMPLES * 2) as u32;
    let riff_size = 36 + data_bytes;
    let mut out = Vec::with_capacity(44 + data_bytes as usize);
    out.extend_from_slice(b"RIFF");
    out.extend_from_slice(&riff_size.to_le_bytes());
    out.extend_from_slice(b"WAVE");
    out.extend_from_slice(b"fmt ");
    out.extend_from_slice(&16_u32.to_le_bytes());
    out.extend_from_slice(&1_u16.to_le_bytes());
    out.extend_from_slice(&1_u16.to_le_bytes());
    out.extend_from_slice(&SAMPLE_RATE.to_le_bytes());
    out.extend_from_slice(&(SAMPLE_RATE * 2).to_le_bytes());
    out.extend_from_slice(&2_u16.to_le_bytes());
    out.extend_from_slice(&16_u16.to_le_bytes());
    out.extend_from_slice(b"data");
    out.extend_from_slice(&data_bytes.to_le_bytes());
    let tau = std::f64::consts::TAU;
    for i in 0..SAMPLES {
        let t = i as f64 / SAMPLE_RATE as f64;
        let attack = (t / 0.015).min(1.0);
        let decay = (-t * 8.5).exp();
        let wave = 0.65 * (tau * 880.0 * t).sin() + 0.35 * (tau * 1318.5 * t).sin();
        let sample = (wave * attack * decay * 9_000.0).clamp(-32_767.0, 32_767.0) as i16;
        out.extend_from_slice(&sample.to_le_bytes());
    }
    out
}
