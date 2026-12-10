use std::io::Cursor;

use arboard::ImageData;
use image::{codecs::bmp::BmpDecoder, DynamicImage, ImageDecoder};

const MAX_BYTES: usize = 128 * 1024 * 1024;

#[cfg_attr(not(windows), allow(dead_code))]
pub(super) fn decode(dib: &[u8]) -> Option<ImageData<'static>> {
    if dib.len() > MAX_BYTES {
        return None;
    }
    let decoder = BmpDecoder::new_without_file_header(Cursor::new(dib)).ok()?;
    let (width, height) = decoder.dimensions();
    if width == 0 || height == 0 || u64::from(width) * u64::from(height) * 4 > MAX_BYTES as u64 {
        return None;
    }
    let rgba = DynamicImage::from_decoder(decoder).ok()?.into_rgba8();
    Some(ImageData {
        width: usize::try_from(width).ok()?,
        height: usize::try_from(height).ok()?,
        bytes: rgba.into_raw().into(),
    })
}

#[cfg(windows)]
pub(super) fn read() -> Option<ImageData<'static>> {
    use clipboard_win::{formats, raw, Clipboard};
    let _open = Clipboard::new_attempts(10).ok()?;
    [formats::CF_DIBV5, formats::CF_DIB].into_iter().find_map(|format| {
        if raw::size(format)?.get() > MAX_BYTES {
            return None;
        }
        let mut data = Vec::new();
        raw::get_vec(format, &mut data).ok()?;
        decode(&data)
    })
}

#[cfg(not(windows))]
pub(super) fn read() -> Option<ImageData<'static>> {
    None
}

#[cfg(test)]
mod tests {
    use super::decode;

    fn info_header(width: i32, height: i32, bits: u16, compression: u32, image_size: u32) -> Vec<u8> {
        let mut header = Vec::new();
        header.extend_from_slice(&40u32.to_le_bytes());
        header.extend_from_slice(&width.to_le_bytes());
        header.extend_from_slice(&height.to_le_bytes());
        header.extend_from_slice(&1u16.to_le_bytes());
        header.extend_from_slice(&bits.to_le_bytes());
        header.extend_from_slice(&compression.to_le_bytes());
        header.extend_from_slice(&image_size.to_le_bytes());
        header.extend_from_slice(&[0; 16]);
        header
    }

    #[test]
    fn a_bottom_up_24_bit_dib_reads_as_rgba() {
        let mut dib = info_header(2, 2, 24, 0, 16);
        dib.extend_from_slice(&[255, 0, 0, 0, 255, 0, 0, 0]);
        dib.extend_from_slice(&[0, 0, 255, 255, 255, 255, 0, 0]);
        let image = decode(&dib).expect("decodes");
        assert_eq!((image.width, image.height), (2, 2));
        assert_eq!(
            image.bytes.as_ref(),
            [255, 0, 0, 255, 255, 255, 255, 255, 0, 0, 255, 255, 0, 255, 0, 255]
        );
    }

    #[test]
    fn a_top_down_32_bit_dib_stays_opaque() {
        let mut dib = info_header(1, -2, 32, 0, 8);
        dib.extend_from_slice(&[10, 20, 30, 0, 40, 50, 60, 0]);
        let image = decode(&dib).expect("decodes");
        assert_eq!((image.width, image.height), (1, 2));
        assert_eq!(image.bytes.as_ref(), [30, 20, 10, 255, 60, 50, 40, 255]);
    }

    #[test]
    fn broken_or_oversized_bitmaps_are_skipped() {
        assert!(decode(&[]).is_none());
        assert!(decode(&info_header(2, 2, 24, 0, 16)[..20]).is_none());
        assert!(decode(&info_header(0, 2, 24, 0, 0)).is_none());
        assert!(decode(&info_header(40_000, 40_000, 32, 0, 0)).is_none());
    }
}
