use std::io::Cursor;

use image::{
    DynamicImage, ImageDecoder, ImageFormat, ImageReader, Limits, codecs::bmp::BmpDecoder,
};

const MAX_PIXEL_BYTES: u64 = 256 << 20;
const PNG_HEAD: &[u8] = b"\x89PNG\r\n\x1a\n";
const V5_HEADER: u32 = 124;
const BITFIELDS: u32 = 3;
const SRGB: u32 = 0x7352_4742;

pub fn is_png(bytes: &[u8]) -> bool {
    bytes.starts_with(PNG_HEAD)
}

fn number(dib: &[u8], at: usize) -> Option<u32> {
    let bytes = dib.get(at..)?.first_chunk::<4>()?;
    Some(u32::from_le_bytes(*bytes))
}

fn with_masks_after_the_header(dib: &[u8]) -> Option<Vec<u8>> {
    let header = number(dib, 0)?;
    if !matches!(header, 108 | V5_HEADER) || number(dib, 16)? != BITFIELDS {
        return None;
    }
    let bits = u64::from(*dib.get(14)?);
    let width = u64::from(number(dib, 4)?);
    let height = u64::from(number(dib, 8)?.cast_signed().unsigned_abs());
    let pixels = width
        .checked_mul(bits)?
        .div_ceil(32)
        .checked_mul(4)?
        .checked_mul(height)?;
    let header = header as usize;
    if dib.len() as u64 >= pixels.checked_add(header as u64 + 12)? {
        return None;
    }
    let masks = dib.get(40..52)?;
    Some([dib.get(..header)?, masks, dib.get(header..)?].concat())
}

pub fn png_of_dib(dib: &[u8]) -> Option<Vec<u8>> {
    let spaced = with_masks_after_the_header(dib);
    let dib = spaced.as_deref().unwrap_or(dib);
    let decoder = BmpDecoder::new_without_file_header(Cursor::new(dib)).ok()?;
    let (width, height) = decoder.dimensions();
    if width == 0 || height == 0 || u64::from(width) * u64::from(height) * 4 > MAX_PIXEL_BYTES {
        return None;
    }
    let image = DynamicImage::from_decoder(decoder).ok()?;
    let mut png = Cursor::new(Vec::new());
    image.write_to(&mut png, ImageFormat::Png).ok()?;
    Some(png.into_inner())
}

pub fn dib_of_png(png: &[u8]) -> Option<Vec<u8>> {
    let mut reader = ImageReader::with_format(Cursor::new(png), ImageFormat::Png);
    let mut limits = Limits::default();
    limits.max_alloc = Some(MAX_PIXEL_BYTES);
    reader.limits(limits);
    let image = reader.decode().ok()?.into_rgba8();
    let (width, height) = image.dimensions();
    let size = width.checked_mul(height)?.checked_mul(4)?;
    let mut dib = Vec::with_capacity(V5_HEADER as usize + size as usize);
    let signed = |value: u32| i32::try_from(value).ok();
    dib.extend(V5_HEADER.to_le_bytes());
    dib.extend(signed(width)?.to_le_bytes());
    dib.extend(signed(height)?.to_le_bytes());
    dib.extend(1u16.to_le_bytes());
    dib.extend(32u16.to_le_bytes());
    for value in [BITFIELDS, size, 2835, 2835, 0, 0] {
        dib.extend(value.to_le_bytes());
    }
    for mask in [0x00ff_0000u32, 0x0000_ff00, 0x0000_00ff, 0xff00_0000] {
        dib.extend(mask.to_le_bytes());
    }
    dib.extend(SRGB.to_le_bytes());
    dib.resize(V5_HEADER as usize, 0);
    for row in image.rows().rev() {
        for pixel in row {
            let [red, green, blue, alpha] = pixel.0;
            dib.extend([blue, green, red, alpha]);
        }
    }
    Some(dib)
}

#[cfg(test)]
pub fn sample_png(width: u32, height: u32) -> Vec<u8> {
    let image = image::RgbaImage::from_fn(width, height, |x, y| {
        image::Rgba([x as u8, y as u8, 200, if x == 0 { 128 } else { 255 }])
    });
    let mut png = Cursor::new(Vec::new());
    image.write_to(&mut png, ImageFormat::Png).expect("png");
    png.into_inner()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_picture_keeps_its_pixels_and_transparency_on_the_way_through_a_dib() {
        let png = sample_png(3, 2);
        let back = png_of_dib(&dib_of_png(&png).expect("dib")).expect("png");
        let pixels = |bytes: &[u8]| {
            image::load_from_memory(bytes)
                .expect("decodes")
                .into_rgba8()
        };
        assert_eq!(pixels(&back), pixels(&png));
        let mut padded = dib_of_png(&png).expect("dib");
        let masks = padded[40..52].to_vec();
        padded.splice(124..124, masks);
        assert_eq!(pixels(&png_of_dib(&padded).expect("png")), pixels(&png));
    }

    #[test]
    fn broken_or_oversized_pictures_are_refused() {
        assert!(png_of_dib(b"not a bitmap").is_none());
        assert!(dib_of_png(b"not a picture").is_none());
        assert!(!is_png(b"GIF89a"));
        let mut huge = dib_of_png(&sample_png(1, 1)).expect("dib");
        huge[4..8].copy_from_slice(&100_000i32.to_le_bytes());
        huge[8..12].copy_from_slice(&100_000i32.to_le_bytes());
        assert!(png_of_dib(&huge).is_none());
    }
}
