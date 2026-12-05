use std::borrow::Cow;

use image::{
    codecs::{jpeg::JpegEncoder, webp::WebPEncoder},
    ExtendedColorType, ImageEncoder,
};

use super::output::Picture;

const JPEG_QUALITY: u8 = 90;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) enum SaveFormat {
    #[default]
    Png,
    Jpeg,
    Webp,
}

impl SaveFormat {
    pub(crate) fn parse(text: Option<&str>) -> Self {
        match text {
            Some("jpeg") => Self::Jpeg,
            Some("webp") => Self::Webp,
            _ => Self::Png,
        }
    }

    pub(super) fn extension(self) -> &'static str {
        match self {
            Self::Png => "png",
            Self::Jpeg => "jpg",
            Self::Webp => "webp",
        }
    }

    pub(super) fn bytes<'a>(self, picture: &Picture, png: &'a [u8]) -> Result<Cow<'a, [u8]>, String> {
        match self {
            Self::Png => Ok(Cow::Borrowed(png)),
            Self::Jpeg => {
                let mut out = Vec::new();
                JpegEncoder::new_with_quality(&mut out, JPEG_QUALITY)
                    .write_image(&on_white(&picture.rgba), picture.width, picture.height, ExtendedColorType::Rgb8)
                    .map_err(|error| format!("Failed to encode the JPEG: {error}"))?;
                Ok(Cow::Owned(out))
            }
            Self::Webp => {
                let mut out = Vec::new();
                WebPEncoder::new_lossless(&mut out)
                    .write_image(&picture.rgba, picture.width, picture.height, ExtendedColorType::Rgba8)
                    .map_err(|error| format!("Failed to encode the WebP: {error}"))?;
                Ok(Cow::Owned(out))
            }
        }
    }
}

pub(super) fn on_white(rgba: &[u8]) -> Vec<u8> {
    let mut rgb = Vec::with_capacity(rgba.len() / 4 * 3);
    for &[red, green, blue, alpha] in rgba.as_chunks::<4>().0 {
        let alpha = u16::from(alpha);
        let blend = |channel: u8| ((u16::from(channel) * alpha + 255 * (255 - alpha) + 127) / 255) as u8;
        rgb.extend_from_slice(&[blend(red), blend(green), blend(blue)]);
    }
    rgb
}
