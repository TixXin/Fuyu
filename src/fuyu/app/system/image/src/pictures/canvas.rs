use app_system_base::{Error, Result};
use fuyu_system_image::{
    Rect,
    image::{Axis, Color, Fill, Padding, Resize, Turn},
};
use image::{Rgba, RgbaImage, imageops};

use crate::load::check_size;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Area {
    pub x: u32,
    pub y: u32,
    pub width: u32,
    pub height: u32,
}

pub(crate) fn within(rect: Rect, width: u32, height: u32) -> Option<Area> {
    let cut = |start: i32, length: u32, limit: u32| {
        let from = i64::from(start).clamp(0, i64::from(limit));
        let to = (i64::from(start) + i64::from(length)).clamp(0, i64::from(limit));
        (to > from).then_some((from as u32, (to - from) as u32))
    };
    let (x, width) = cut(rect.x, rect.width, width)?;
    let (y, height) = cut(rect.y, rect.height, height)?;
    Some(Area {
        x,
        y,
        width,
        height,
    })
}

pub(crate) fn crop(picture: &RgbaImage, rect: Rect) -> Result<RgbaImage> {
    let area = within(rect, picture.width(), picture.height())
        .ok_or_else(|| Error::invalid("that part lies outside the picture"))?;
    Ok(imageops::crop_imm(picture, area.x, area.y, area.width, area.height).to_image())
}

fn new_size(width: u32, height: u32, wanted: Resize) -> Result<(u64, u64)> {
    let (width, height) = (f64::from(width), f64::from(height));
    let other = |side: f64| (side.round() as u64).max(1);
    Ok(match (wanted.width, wanted.height) {
        (Some(across), None) => (across.into(), other(height * f64::from(across) / width)),
        (None, Some(down)) => (other(width * f64::from(down) / height), down.into()),
        (Some(across), Some(down)) if wanted.stretch => (across.into(), down.into()),
        (Some(across), Some(down)) if across > 0 && down > 0 => {
            let scale = (f64::from(across) / width).min(f64::from(down) / height);
            (other(width * scale), other(height * scale))
        }
        (Some(_), Some(_)) => (0, 0),
        (None, None) => return Err(Error::invalid("give a width or a height")),
    })
}

pub(crate) fn resize(picture: RgbaImage, wanted: Resize) -> Result<RgbaImage> {
    if wanted.width == Some(0) || wanted.height == Some(0) {
        return Err(Error::invalid("the picture would be empty"));
    }
    let (width, height) = new_size(picture.width(), picture.height(), wanted)?;
    check_size(width, height)?;
    let (width, height) = (width as u32, height as u32);
    if (width, height) == picture.dimensions() {
        return Ok(picture);
    }
    Ok(imageops::resize(
        &picture,
        width,
        height,
        imageops::FilterType::Lanczos3,
    ))
}

pub(crate) fn turn(picture: &RgbaImage, turn: Turn) -> RgbaImage {
    match turn {
        Turn::Right => imageops::rotate90(picture),
        Turn::Half => imageops::rotate180(picture),
        Turn::Left => imageops::rotate270(picture),
    }
}

pub(crate) fn flip(picture: &RgbaImage, axis: Axis) -> RgbaImage {
    match axis {
        Axis::Horizontal => imageops::flip_horizontal(picture),
        Axis::Vertical => imageops::flip_vertical(picture),
    }
}

fn widened(width: u64, height: u64, ratio: (u32, u32)) -> Option<(u64, u64)> {
    let (across, down) = (u64::from(ratio.0), u64::from(ratio.1));
    if across == 0 || down == 0 {
        return None;
    }
    Some(if width * down >= height * across {
        (width, (width * down).div_ceil(across))
    } else {
        ((height * across).div_ceil(down), height)
    })
}

pub(crate) fn pad(picture: RgbaImage, padding: Padding) -> Result<RgbaImage> {
    let (width, height) = picture.dimensions();
    let base_width = u64::from(width) + u64::from(padding.left) + u64::from(padding.right);
    let base_height = u64::from(height) + u64::from(padding.top) + u64::from(padding.bottom);
    check_size(base_width, base_height)?;
    let (out_width, out_height) = padding
        .ratio
        .and_then(|ratio| widened(base_width, base_height, ratio))
        .filter(|&(across, down)| check_size(across, down).is_ok())
        .unwrap_or((base_width, base_height));
    if (out_width, out_height) == (u64::from(width), u64::from(height)) {
        return Ok(picture);
    }
    let left = u64::from(padding.left) + (out_width - base_width) / 2;
    let top = u64::from(padding.top) + (out_height - base_height) / 2;
    let mut out = RgbaImage::new(out_width as u32, out_height as u32);
    imageops::replace(&mut out, &picture, left as i64, top as i64);
    Ok(out)
}

pub(crate) fn over(under: [u8; 4], top: [u8; 4]) -> [u8; 4] {
    let alpha = f32::from(top[3]) / 255.0;
    if alpha >= 1.0 || under[3] == 0 {
        return top;
    }
    if alpha <= 0.0 {
        return under;
    }
    let below = f32::from(under[3]) / 255.0 * (1.0 - alpha);
    let out = alpha + below;
    let mix = |channel: usize| {
        let value = (f32::from(top[channel]) * alpha + f32::from(under[channel]) * below) / out;
        value.round().clamp(0.0, 255.0) as u8
    };
    [
        mix(0),
        mix(1),
        mix(2),
        (out * 255.0).round().clamp(0.0, 255.0) as u8,
    ]
}

fn mix(from: Color, to: Color, at: f32) -> [u8; 4] {
    let one = |a: u8, b: u8| (f32::from(a) + (f32::from(b) - f32::from(a)) * at).round() as u8;
    [
        one(from.r, to.r),
        one(from.g, to.g),
        one(from.b, to.b),
        one(from.a, to.a),
    ]
}

pub(crate) fn background(mut picture: RgbaImage, fill: Fill) -> RgbaImage {
    let span = (picture.width() + picture.height())
        .saturating_sub(2)
        .max(1) as f32;
    for (x, y, pixel) in picture.enumerate_pixels_mut() {
        let under = match fill {
            Fill::Color(color) => [color.r, color.g, color.b, color.a],
            Fill::Gradient { from, to } => mix(from, to, (x + y) as f32 / span),
        };
        *pixel = Rgba(over(under, pixel.0));
    }
    picture
}
