use super::*;

fn wave(bits: u16, channels: u16, data: &[u8]) -> Vec<u8> {
    let block = channels * (bits / 8);
    let rate = 44_100u32;
    let mut out = Vec::new();
    out.extend_from_slice(b"RIFF");
    out.extend_from_slice(&(36 + data.len() as u32).to_le_bytes());
    out.extend_from_slice(b"WAVEfmt ");
    out.extend_from_slice(&16u32.to_le_bytes());
    out.extend_from_slice(&1u16.to_le_bytes());
    out.extend_from_slice(&channels.to_le_bytes());
    out.extend_from_slice(&rate.to_le_bytes());
    out.extend_from_slice(&(rate * u32::from(block)).to_le_bytes());
    out.extend_from_slice(&block.to_le_bytes());
    out.extend_from_slice(&bits.to_le_bytes());
    out.extend_from_slice(b"data");
    out.extend_from_slice(&(data.len() as u32).to_le_bytes());
    out.extend_from_slice(data);
    out
}

fn words(samples: &[i16]) -> Vec<u8> {
    samples
        .iter()
        .flat_map(|sample| sample.to_le_bytes())
        .collect()
}

#[test]
fn reads_the_format_and_keeps_whole_frames_only() {
    let mut data = words(&[1000, -2000, 3000, -4000]);
    data.push(7);
    let pcm = Pcm::parse(&wave(16, 2, &data)).expect("pcm");
    assert_eq!(
        (pcm.sample_rate, pcm.channels, pcm.bits, pcm.block()),
        (44_100, 2, 16, 4)
    );
    assert_eq!(pcm.data.len(), 8);
}

#[test]
fn refuses_what_it_cannot_play() {
    assert_eq!(Pcm::parse(b""), None);
    assert_eq!(Pcm::parse(b"RIFF\0\0\0\0WAVE"), None);
    assert_eq!(Pcm::parse(&wave(16, 1, &[])), None);
    assert_eq!(Pcm::parse(&wave(12, 1, &[0, 0])), None);
    assert_eq!(Pcm::parse(&wave(16, 0, &[0, 0])), None);
}

#[test]
fn volume_scales_every_width() {
    let mut pcm = Pcm::parse(&wave(16, 1, &words(&[1000, -2000]))).expect("pcm");
    pcm.scale(0.5);
    assert_eq!(pcm.data, words(&[500, -1000]));
    pcm.scale(0.0);
    assert_eq!(pcm.data, words(&[0, 0]));

    let mut eight = Pcm::parse(&wave(8, 1, &[128, 228, 28])).expect("pcm");
    eight.scale(0.5);
    assert_eq!(eight.data, vec![128, 178, 78]);

    let mut wide = Pcm::parse(&wave(24, 1, &[0x00, 0x00, 0x40, 0x00, 0x00, 0xC0])).expect("pcm");
    wide.scale(0.5);
    assert_eq!(wide.data, vec![0x00, 0x00, 0x20, 0x00, 0x00, 0xE0]);
}

#[test]
fn full_or_unknown_volume_leaves_the_samples_alone() {
    let original = words(&[123, -456]);
    let mut pcm = Pcm::parse(&wave(16, 1, &original)).expect("pcm");
    pcm.scale(1.0);
    pcm.scale(f32::NAN);
    pcm.scale(3.0);
    assert_eq!(pcm.data, original);
}
