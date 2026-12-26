use std::path::Path;

use app_system_base::{Error, Result};
use fuyu_system_image::image::{Format, Output};
use image::{
    ExtendedColorType, ImageEncoder, ImageError, RgbaImage,
    codecs::{
        jpeg::JpegEncoder,
        png::{CompressionType, FilterType, PngEncoder},
        webp::WebPEncoder,
    },
};

const QUALITY: u8 = 85;

pub(crate) fn chosen(asked: Option<Format>, output: &Output) -> Result<Format> {
    let format = asked.unwrap_or_else(|| match output {
        Output::File(path) => by_name(path),
        Output::Blob | Output::Inline => Format::Png,
    });
    match format {
        Format::Png | Format::Jpeg | Format::Webp => Ok(format),
        Format::Gif | Format::Bmp => {
            Err(Error::invalid("pictures are written as PNG, JPEG or WebP"))
        }
    }
}

fn by_name(path: &str) -> Format {
    let extension = Path::new(path)
        .extension()
        .map(|extension| extension.to_string_lossy().to_ascii_lowercase());
    match extension.as_deref() {
        Some("jpg" | "jpeg") => Format::Jpeg,
        Some("webp") => Format::Webp,
        _ => Format::Png,
    }
}

fn on_white(rgba: &[u8]) -> Vec<u8> {
    let mut rgb = Vec::with_capacity(rgba.len() / 4 * 3);
    for pixel in rgba.as_chunks::<4>().0 {
        let alpha = u16::from(pixel[3]);
        let rest = 255 - alpha;
        let blend = |channel: u8| ((u16::from(channel) * alpha + 255 * rest + 127) / 255) as u8;
        rgb.extend_from_slice(&[blend(pixel[0]), blend(pixel[1]), blend(pixel[2])]);
    }
    rgb
}

pub(crate) fn encode(picture: &RgbaImage, format: Format, quality: Option<u8>) -> Result<Vec<u8>> {
    let (width, height) = picture.dimensions();
    let pixels = picture.as_raw();
    let mut out = Vec::new();
    let written = match format {
        Format::Jpeg => {
            let quality = quality.unwrap_or(QUALITY).clamp(1, 100);
            JpegEncoder::new_with_quality(&mut out, quality).write_image(
                &on_white(pixels),
                width,
                height,
                ExtendedColorType::Rgb8,
            )
        }
        Format::Webp => WebPEncoder::new_lossless(&mut out).write_image(
            pixels,
            width,
            height,
            ExtendedColorType::Rgba8,
        ),
        _ => PngEncoder::new_with_quality(&mut out, CompressionType::Fast, FilterType::Up)
            .write_image(pixels, width, height, ExtendedColorType::Rgba8),
    };
    written
        .map_err(|error: ImageError| Error::failed(format!("it could not be written: {error}")))?;
    Ok(out)
}
