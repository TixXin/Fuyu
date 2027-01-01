use std::{io::Cursor, time::Duration};

use app_kit::image::{Decoded, Frame, Trouble};
use gpui::ImageFormat;
use image::{AnimationDecoder, DynamicImage, ImageDecoder, ImageReader, Limits, codecs::{gif::GifDecoder, png::PngDecoder, webp::WebPDecoder}, metadata::Orientation};
use resvg::{tiny_skia::{Pixmap, Transform}, usvg};

use super::pictures::{smaller, within};

const SIDE: u32 = 8192;
const PIXELS: u64 = 16 * 1024 * 1024;
const FRAMES: usize = 120;

#[cfg_attr(test, allow(dead_code))]
pub(crate) fn still(bytes: Vec<u8>, longest: u32) -> Option<Decoded> {
    let format = match image::guess_format(&bytes).ok()? {
        image::ImageFormat::Png => ImageFormat::PNG,
        image::ImageFormat::Jpeg => ImageFormat::JPEG,
        image::ImageFormat::WebP => ImageFormat::WEBP,
        _ => return None,
    };
    let mut decoded = unpack(format, bytes, Some(longest)).ok()?;
    decoded.frames.truncate(1);
    Some(decoded)
}

fn check(width: u32, height: u32, count: usize) -> Result<(), Trouble> {
    if width == 0 || height == 0 || count == 0 {
        return Err(Trouble::Broken);
    }
    if width.max(height) > SIDE || count > FRAMES || u64::from(width) * u64::from(height) > PIXELS / count as u64 {
        return Err(Trouble::TooBig);
    }
    Ok(())
}

fn take<'a>(bytes: &mut &'a [u8], n: usize) -> Result<&'a [u8], Trouble> {
    let (front, rest) = bytes.split_at_checked(n).ok_or(Trouble::Broken)?;
    *bytes = rest;
    Ok(front)
}

fn palette(bytes: &mut &[u8], flags: u8) -> Result<(), Trouble> {
    if flags & 128 != 0 {
        take(bytes, 6 << (flags & 7))?;
    }
    Ok(())
}

fn gif(mut bytes: &[u8]) -> Result<usize, Trouble> {
    let header = take(&mut bytes, 13)?;
    palette(&mut bytes, header[10])?;
    let side = |pair: &[u8]| u32::from(u16::from_le_bytes([pair[0], pair[1]]));
    let (width, height) = (side(&header[6..]), side(&header[8..]));
    let mut count = 0;
    loop {
        match take(&mut bytes, 1)?[0] {
            0x3b => return Ok(count),
            0x21 => { take(&mut bytes, 1)?; }
            0x2c => {
                count += 1;
                check(width, height, count)?;
                let area = take(&mut bytes, 9)?;
                if side(area) + side(&area[4..]) > width || side(&area[2..]) + side(&area[6..]) > height {
                    return Err(Trouble::Broken);
                }
                palette(&mut bytes, area[8])?;
                take(&mut bytes, 1)?;
            }
            _ => return Err(Trouble::Broken),
        }
        loop {
            let size = take(&mut bytes, 1)?[0];
            if size == 0 {
                break;
            }
            take(&mut bytes, size.into())?;
        }
    }
}

fn chunks(mut bytes: &[u8], png: bool) -> Result<usize, Trouble> {
    take(&mut bytes, if png { 8 } else { 12 })?;
    let mut count = 0;
    while !bytes.is_empty() {
        let header = take(&mut bytes, 8)?;
        let (tag, size) = if png {
            (&header[4..], u32::from_be_bytes(header[..4].try_into().unwrap()) as usize)
        } else {
            (&header[..4], u32::from_le_bytes(header[4..].try_into().unwrap()) as usize)
        };
        let data = take(&mut bytes, size)?;
        take(&mut bytes, if png { 4 } else { size % 2 })?;
        if png && tag == b"acTL" {
            let declared = data.get(..4).ok_or(Trouble::Broken)?;
            if u32::from_be_bytes(declared.try_into().unwrap()) as usize > FRAMES {
                return Err(Trouble::TooBig);
            }
        }
        if (png && tag == b"fcTL") || (!png && tag == b"ANMF") {
            count += 1;
            if count > FRAMES {
                return Err(Trouble::TooBig);
            }
        }
        if png && tag == b"IEND" {
            break;
        }
    }
    Ok(count)
}

fn limits() -> Limits {
    let mut limits = Limits::default();
    limits.max_image_width = Some(SIDE);
    limits.max_image_height = Some(SIDE);
    limits.max_alloc = Some(PIXELS * 8);
    limits
}

fn failure(error: image::ImageError) -> Trouble {
    if matches!(error, image::ImageError::Limits(_)) { Trouble::TooBig } else { Trouble::Broken }
}

fn frame(width: u32, height: u32, mut rgba: Vec<u8>, delay: Duration, longest: Option<u32>) -> Result<Frame, Trouble> {
    for pixel in rgba.as_chunks_mut::<4>().0 {
        pixel.swap(0, 2);
    }
    let (width, height, bgra) = within(width, height, rgba, longest).ok_or(Trouble::Broken)?;
    Ok(Frame { width, height, bgra, delay })
}

fn animated<'a>(decoder: impl AnimationDecoder<'a>, count: usize, width: u32, height: u32, longest: Option<u32>) -> Result<Decoded, Trouble> {
    check(width, height, count)?;
    let mut frames = Vec::new();
    for part in decoder.into_frames().take(count) {
        let part = part.map_err(failure)?;
        let (n, d) = part.delay().numer_denom_ms();
        let delay = Duration::from_micros(u64::from(n) * 1000 / u64::from(d.max(1)));
        let buffer = part.into_buffer();
        if buffer.dimensions() != (width, height) {
            return Err(Trouble::Broken);
        }
        frames.push(frame(width, height, buffer.into_raw(), delay, longest)?);
    }
    if frames.len() != count {
        return Err(Trouble::Broken);
    }
    Ok(Decoded { width, height, frames })
}

fn svg(bytes: &[u8], longest: Option<u32>) -> Result<Decoded, Trouble> {
    if bytes.len() > 1 << 20 {
        return Err(Trouble::TooBig);
    }
    let mut resolvers = usvg::Resolvers::default();
    resolvers.image_href.resolve_data = Box::new(|_, _, _, _| None);
    resolvers.image_href.resolve_string = Box::new(|_, _, _| None);
    let text = std::str::from_utf8(bytes).map_err(|_| Trouble::Broken)?;
    let tree = usvg::Tree::from_str(text, &usvg::Options::default(), &resolvers).map_err(|_| Trouble::Broken)?;
    let size = tree.size().to_int_size();
    let (width, height) = (size.width(), size.height());
    check(width, height, 1)?;
    let scale = longest.map_or(1.0, |side| (side as f32 / width.max(height) as f32).min(1.0));
    let side = |value| ((value as f32 * scale).round() as u32).max(1);
    let mut map = Pixmap::new(side(width), side(height)).ok_or(Trouble::TooBig)?;
    resvg::render(&tree, Transform::from_scale(scale, scale), &mut map.as_mut());
    let image = frame(map.width(), map.height(), map.take(), Duration::ZERO, None)?;
    Ok(Decoded { width, height, frames: vec![image] })
}

pub(super) fn unpack(format: ImageFormat, bytes: Vec<u8>, longest: Option<u32>) -> Result<Decoded, Trouble> {
    if format == ImageFormat::SVG {
        return svg(&bytes, longest);
    }
    if format == ImageFormat::GIF {
        let count = gif(&bytes)?;
        let mut decoder = GifDecoder::new(Cursor::new(bytes)).map_err(failure)?;
        decoder.set_limits(limits()).map_err(failure)?;
        let (width, height) = decoder.dimensions();
        return animated(decoder, count, width, height, longest);
    }
    let format = if format == ImageFormat::WEBP {
        image::ImageFormat::WebP
    } else if format == ImageFormat::PNG {
        image::ImageFormat::Png
    } else if format == ImageFormat::JPEG {
        image::ImageFormat::Jpeg
    } else if format == ImageFormat::BMP {
        image::ImageFormat::Bmp
    } else {
        return Err(Trouble::Broken);
    };
    if matches!(format, image::ImageFormat::Png | image::ImageFormat::WebP) {
        let png = format == image::ImageFormat::Png;
        let count = chunks(&bytes, png)?;
        if count > 0 {
            if png {
                let decoder = PngDecoder::with_limits(Cursor::new(bytes), limits()).map_err(failure)?;
                let (width, height) = decoder.dimensions();
                check(width, height, count)?;
                return animated(decoder.apng().map_err(failure)?, count, width, height, longest);
            }
            let mut decoder = WebPDecoder::new(Cursor::new(bytes)).map_err(failure)?;
            decoder.set_limits(limits()).map_err(failure)?;
            let (width, height) = decoder.dimensions();
            return animated(decoder, count, width, height, longest);
        }
    }
    let mut reader = ImageReader::with_format(Cursor::new(bytes), format);
    reader.limits(limits());
    let mut decoder = reader.into_decoder().map_err(failure)?;
    let (width, height) = decoder.dimensions();
    check(width, height, 1)?;
    if decoder.total_bytes() > PIXELS * 8 {
        return Err(Trouble::TooBig);
    }
    let orientation = decoder.orientation().unwrap_or(Orientation::NoTransforms);
    let mut decoded = DynamicImage::from_decoder(decoder).map_err(failure)?;
    if let Some((narrow, short)) = smaller(width, height, longest) {
        decoded = decoded.thumbnail_exact(narrow, short);
    }
    decoded.apply_orientation(orientation);
    let one = frame(decoded.width(), decoded.height(), decoded.into_rgba8().into_raw(), Duration::ZERO, None)?;
    let (width, height) = match orientation {
        Orientation::Rotate90 | Orientation::Rotate270 | Orientation::Rotate90FlipH | Orientation::Rotate270FlipH => (height, width),
        _ => (width, height),
    };
    Ok(Decoded { width, height, frames: vec![one] })
}

#[cfg(test)]
mod tests {
    use image::{ImageEncoder, Rgb, RgbImage, codecs::jpeg::JpegEncoder};

    use super::*;

    #[test]
    fn a_photo_taken_sideways_is_shrunk_and_stands_upright() {
        let photo = RgbImage::from_fn(200, 100, |x, _| if x < 100 { Rgb([250, 0, 0]) } else { Rgb([0, 0, 250]) });
        let mut bytes = Vec::new();
        let mut encoder = JpegEncoder::new_with_quality(&mut bytes, 95);
        encoder.set_exif_metadata(b"II\x2a\0\x08\0\0\0\x01\0\x12\x01\x03\0\x01\0\0\0\x06\0\0\0\0\0\0\0".to_vec()).unwrap();
        encoder.encode_image(&photo).unwrap();
        for (longest, size) in [(Some(64), (32, 64)), (None, (100, 200))] {
            let upright = unpack(ImageFormat::JPEG, bytes.clone(), longest).unwrap();
            assert_eq!((upright.width, upright.height), (100, 200));
            let one = &upright.frames[0];
            assert_eq!((one.width, one.height), size);
            let (top, bottom) = (one.bgra.first_chunk::<4>().unwrap(), one.bgra.last_chunk::<4>().unwrap());
            assert!(top[2] > 200 && top[0] < 50 && top[3] == 255, "{top:?}");
            assert!(bottom[0] > 200 && bottom[2] < 50 && bottom[3] == 255, "{bottom:?}");
        }
    }

    #[test]
    fn even_a_thumbnail_rejects_excessive_canvas_and_animation_cost_before_pixels() {
        let svg = br#"<svg xmlns="http://www.w3.org/2000/svg" width="9000" height="1"/>"#;
        assert_eq!(unpack(ImageFormat::SVG, svg.to_vec(), Some(64)).unwrap_err(), Trouble::TooBig);
        let mut bytes = b"GIF89a\x00\x10\x00\x10\0\0\0".to_vec();
        bytes.extend_from_slice(b",\0\0\0\0\x01\0\x01\0\0\x02\0,");
        assert_eq!(unpack(ImageFormat::GIF, bytes, Some(64)).unwrap_err(), Trouble::TooBig);
        let mut bytes = b"GIF89a\x01\0\x01\0\0\0\0".to_vec();
        for _ in 0..=FRAMES {
            bytes.extend_from_slice(b",\0\0\0\0\x01\0\x01\0\0\x02\0");
        }
        assert_eq!(unpack(ImageFormat::GIF, bytes, None).unwrap_err(), Trouble::TooBig);
    }
}
