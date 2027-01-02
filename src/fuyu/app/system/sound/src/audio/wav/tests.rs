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

fn extensible(bits: u16, channels: u16, cb_size: u16, subtype: &[u8], data: &[u8]) -> Vec<u8> {
    let block = channels * (bits / 8);
    let rate = 48_000u32;
    let mut fmt = Vec::new();
    fmt.extend_from_slice(&FORMAT_EXTENSIBLE.to_le_bytes());
    fmt.extend_from_slice(&channels.to_le_bytes());
    fmt.extend_from_slice(&rate.to_le_bytes());
    fmt.extend_from_slice(&(rate * u32::from(block)).to_le_bytes());
    fmt.extend_from_slice(&block.to_le_bytes());
    fmt.extend_from_slice(&bits.to_le_bytes());
    fmt.extend_from_slice(&cb_size.to_le_bytes());
    fmt.extend_from_slice(&bits.to_le_bytes());
    fmt.extend_from_slice(&3u32.to_le_bytes());
    fmt.extend_from_slice(subtype);
    let mut out = Vec::new();
    out.extend_from_slice(b"RIFF");
    out.extend_from_slice(&(12 + fmt.len() as u32 + 8 + data.len() as u32).to_le_bytes());
    out.extend_from_slice(b"WAVEfmt ");
    out.extend_from_slice(&(fmt.len() as u32).to_le_bytes());
    out.extend_from_slice(&fmt);
    out.extend_from_slice(b"data");
    out.extend_from_slice(&(data.len() as u32).to_le_bytes());
    out.extend_from_slice(data);
    out
}

#[test]
fn extensible_wav_accepts_only_integer_pcm_subformat() {
    let float_subtype: [u8; 16] = [
        0x03, 0x00, 0x00, 0x00, 0x00, 0x00, 0x10, 0x00, 0x80, 0x00, 0x00, 0xAA, 0x00, 0x38, 0x9B,
        0x71,
    ];
    let sample = 0.5f32.to_le_bytes();
    assert_eq!(Pcm::parse(&extensible(32, 1, 22, &float_subtype, &sample)), None);
    assert_eq!(Pcm::parse(&extensible(16, 1, 16, &SUBTYPE_PCM, &[0, 0])), None);
    assert_eq!(Pcm::parse(&extensible(16, 1, 22, &SUBTYPE_PCM[..8], &[0, 0])), None);
    let pcm = Pcm::parse(&extensible(16, 2, 22, &SUBTYPE_PCM, &words(&[100, -100]))).expect("pcm");
    assert_eq!((pcm.sample_rate, pcm.channels, pcm.bits), (48_000, 2, 16));
}

#[test]
fn multichannel_16bit_pcm_downmixes_to_clamped_stereo_across_split_chunks() {
    let six_ch = words(&[10_000, -8_000, 4_096, 30_000, 2_048, -2_048]);
    let mut carry = Vec::new();
    let mut stereo = Vec::new();
    assert!(Pcm::append_16bit_as_stereo(
        6,
        &six_ch[..5],
        &mut carry,
        &mut stereo,
        1024
    ));
    assert!(stereo.is_empty());
    assert!(Pcm::append_16bit_as_stereo(
        6,
        &six_ch[5..],
        &mut carry,
        &mut stereo,
        1024
    ));
    assert!(carry.is_empty());
    let l = i16::from_le_bytes([stereo[0], stereo[1]]);
    let r = i16::from_le_bytes([stereo[2], stereo[3]]);
    assert_eq!(l, 10_000 + 2_896 + 1_448);
    assert_eq!(r, -8_000 + 2_896 - 1_448);

    let loud = words(&[30_000, -30_000, 20_000]);
    let mut clamped = Vec::new();
    assert!(Pcm::append_16bit_as_stereo(
        3,
        &loud,
        &mut Vec::new(),
        &mut clamped,
        4
    ));
    assert_eq!(
        i16::from_le_bytes([clamped[0], clamped[1]]),
        i16::MAX
    );
    assert!(!Pcm::append_16bit_as_stereo(
        3,
        &loud,
        &mut Vec::new(),
        &mut clamped,
        4
    ));
}
