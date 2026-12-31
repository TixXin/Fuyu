use app_system_base::{Error, Result};
use fuyu_system_image::image::{Blur, Layer, MAX_BLUR, MAX_LAYERS, Mosaic};
use image::{Rgba, RgbaImage};

use super::canvas::{Area, within};

fn edges(start: u32, length: u32, block: u32) -> Vec<u32> {
    let end = start + length;
    let mut edges = vec![start];
    let mut at = start;
    while at < end {
        let next = at.saturating_add(block);
        at = if next >= end || end - next < block / 2 {
            end
        } else {
            next
        };
        edges.push(at);
    }
    edges
}

fn average(picture: &RgbaImage, x: (u32, u32), y: (u32, u32)) -> [u8; 4] {
    let mut colour = [0u64; 3];
    let mut alpha = 0u64;
    for row in y.0..y.1 {
        for column in x.0..x.1 {
            let pixel = picture.get_pixel(column, row).0;
            let weight = u64::from(pixel[3]);
            for (sum, channel) in colour.iter_mut().zip(pixel) {
                *sum += u64::from(channel) * weight;
            }
            alpha += weight;
        }
    }
    let count = u64::from(x.1 - x.0) * u64::from(y.1 - y.0);
    let part = |sum: u64| (sum + alpha / 2).checked_div(alpha).unwrap_or(0) as u8;
    [
        part(colour[0]),
        part(colour[1]),
        part(colour[2]),
        ((alpha + count / 2) / count) as u8,
    ]
}

pub(crate) fn mosaic(picture: &mut RgbaImage, wanted: Mosaic) -> Result<()> {
    if wanted.block < 2 {
        return Err(Error::invalid("a square of a mosaic is at least 2 pixels"));
    }
    let Some(area) = within(wanted.area, picture.width(), picture.height()) else {
        return Ok(());
    };
    let across = edges(area.x, area.width, wanted.block);
    for rows in edges(area.y, area.height, wanted.block).windows(2) {
        for columns in across.windows(2) {
            let (x, y) = ((columns[0], columns[1]), (rows[0], rows[1]));
            let colour = Rgba(average(picture, x, y));
            for row in y.0..y.1 {
                for column in x.0..x.1 {
                    picture.put_pixel(column, row, colour);
                }
            }
        }
    }
    Ok(())
}

fn blur_line(source: &[f32], target: &mut [f32], stride: usize, length: usize, radius: usize) {
    let at = |index: usize| source[index.min(length - 1) * stride];
    let span = (radius * 2 + 1) as f32;
    let mut sum = at(0) * (radius as f32 + 1.0);
    for step in 1..=radius {
        sum += at(step);
    }
    for index in 0..length {
        target[index * stride] = sum / span;
        sum += at(index + radius + 1) - at(index.saturating_sub(radius));
    }
}

fn box_blur(plane: &mut [f32], scratch: &mut [f32], width: usize, height: usize, radius: usize) {
    if radius == 0 {
        return;
    }
    for _ in 0..3 {
        for row in 0..height {
            let at = row * width;
            blur_line(&plane[at..], &mut scratch[at..], 1, width, radius);
        }
        for column in 0..width {
            blur_line(
                &scratch[column..],
                &mut plane[column..],
                width,
                height,
                radius,
            );
        }
    }
}

fn pixels_of(area: Area) -> impl Iterator<Item = (u32, u32)> {
    (area.y..area.y + area.height)
        .flat_map(move |y| (area.x..area.x + area.width).map(move |x| (x, y)))
}

pub(crate) fn blur(picture: &mut RgbaImage, wanted: Blur) -> Result<()> {
    if wanted.radius == 0 || wanted.radius > MAX_BLUR {
        return Err(Error::invalid(format!("a blur is 1 to {MAX_BLUR} pixels")));
    }
    let (width, height) = picture.dimensions();
    let area = match wanted.area {
        Some(rect) => match within(rect, width, height) {
            Some(area) => area,
            None => return Ok(()),
        },
        None => Area {
            x: 0,
            y: 0,
            width,
            height,
        },
    };
    let (across, down) = (area.width as usize, area.height as usize);
    let radius = wanted.radius as usize;
    let mut scratch = vec![0.0f32; across * down];
    let clear = pixels_of(area).any(|(x, y)| picture.get_pixel(x, y)[3] < 255);
    let alpha = clear.then(|| {
        let mut alpha: Vec<f32> = pixels_of(area)
            .map(|(x, y)| f32::from(picture.get_pixel(x, y)[3]))
            .collect();
        box_blur(&mut alpha, &mut scratch, across, down, radius);
        alpha
    });
    let mut plane = vec![0.0f32; across * down];
    for channel in 0..3 {
        for (index, (x, y)) in pixels_of(area).enumerate() {
            let pixel = picture.get_pixel(x, y).0;
            let value = f32::from(pixel[channel]);
            plane[index] = if clear {
                value * f32::from(pixel[3]) / 255.0
            } else {
                value
            };
        }
        box_blur(&mut plane, &mut scratch, across, down, radius);
        for (index, (x, y)) in pixels_of(area).enumerate() {
            let value = match &alpha {
                None => plane[index],
                Some(alpha) if alpha[index] > 0.0 => plane[index] * 255.0 / alpha[index],
                Some(_) => 0.0,
            };
            picture.get_pixel_mut(x, y)[channel] = value.round().clamp(0.0, 255.0) as u8;
        }
    }
    if let Some(alpha) = alpha {
        for (index, (x, y)) in pixels_of(area).enumerate() {
            picture.get_pixel_mut(x, y)[3] = alpha[index].round().clamp(0.0, 255.0) as u8;
        }
    }
    Ok(())
}

pub(crate) fn round(picture: &mut RgbaImage, radius: u32) {
    let (width, height) = picture.dimensions();
    let radius = (radius as f32)
        .min(width as f32 / 2.0)
        .min(height as f32 / 2.0);
    if radius <= 0.5 {
        return;
    }
    let (middle_x, middle_y) = (width as f32 / 2.0, height as f32 / 2.0);
    let (inner_x, inner_y) = (middle_x - radius, middle_y - radius);
    let band = radius.ceil() as u32 + 2;
    for y in 0..height {
        if y >= band && y + band < height {
            continue;
        }
        let from_y = ((y as f32 + 0.5 - middle_y).abs() - inner_y).max(0.0);
        for x in 0..width {
            if x >= band && x + band < width {
                continue;
            }
            let from_x = ((x as f32 + 0.5 - middle_x).abs() - inner_x).max(0.0);
            let outside = (from_x * from_x + from_y * from_y).sqrt() - radius;
            let kept = (0.5 - outside).clamp(0.0, 1.0);
            let pixel = picture.get_pixel_mut(x, y);
            pixel[3] = (f32::from(pixel[3]) * kept).round() as u8;
        }
    }
}

fn cast(picture: &RgbaImage, layer: &Layer, shade: &mut [f32]) {
    let (width, height) = picture.dimensions();
    for (index, value) in shade.iter_mut().enumerate() {
        let (x, y) = (index as u32 % width, index as u32 / width);
        let from_x = i64::from(x) - i64::from(layer.x);
        let from_y = i64::from(y) - i64::from(layer.y);
        let inside =
            (0..i64::from(width)).contains(&from_x) && (0..i64::from(height)).contains(&from_y);
        *value = if inside {
            f32::from(picture.get_pixel(from_x as u32, from_y as u32)[3]) / 255.0
        } else {
            0.0
        };
    }
}

pub(crate) fn shadow(picture: &mut RgbaImage, layers: &[Layer]) -> Result<()> {
    if layers.len() > MAX_LAYERS || layers.iter().any(|layer| layer.blur > MAX_BLUR) {
        return Err(Error::invalid(format!(
            "a shadow has at most {MAX_LAYERS} layers of at most {MAX_BLUR} pixels of blur"
        )));
    }
    let (width, height) = (picture.width() as usize, picture.height() as usize);
    let mut dark = Vec::new();
    let mut scratch = vec![0.0f32; width * height];
    for layer in layers {
        let opacity = if layer.opacity.is_finite() {
            layer.opacity.clamp(0.0, 1.0)
        } else {
            0.0
        };
        let mut shade = vec![0.0f32; width * height];
        cast(picture, layer, &mut shade);
        box_blur(&mut shade, &mut scratch, width, height, layer.blur as usize);
        for shade in &mut shade {
            *shade = (*shade * opacity).clamp(0.0, 1.0);
        }
        if dark.is_empty() {
            dark = shade;
            continue;
        }
        for (dark, more) in dark.iter_mut().zip(&shade) {
            *dark += more * (1.0 - *dark);
        }
    }
    drop(scratch);
    for (pixel, dark) in picture.pixels_mut().zip(&dark) {
        let top = f32::from(pixel[3]) / 255.0;
        let out = top + dark * (1.0 - top);
        if out <= 0.0 {
            continue;
        }
        let keep = top / out;
        let tint = |channel: u8| (f32::from(channel) * keep).round().clamp(0.0, 255.0) as u8;
        *pixel = Rgba([
            tint(pixel[0]),
            tint(pixel[1]),
            tint(pixel[2]),
            (out * 255.0).round().clamp(0.0, 255.0) as u8,
        ]);
    }
    Ok(())
}
