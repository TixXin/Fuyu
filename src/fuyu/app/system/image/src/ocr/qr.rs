use fuyu_system_image::{Rect, ocr::Code};
use image::RgbaImage;

const MAX_SIDE: u32 = 2000;

pub(crate) fn shrink_factor(width: u32, height: u32) -> u32 {
    width.max(height).div_ceil(MAX_SIDE).max(1)
}

fn grey(pixel: [u8; 4]) -> u8 {
    let light = (u32::from(pixel[0]) * 77 + u32::from(pixel[1]) * 150 + u32::from(pixel[2]) * 29) >> 8;
    let alpha = u32::from(pixel[3]);
    ((light * alpha + 255 * (255 - alpha) + 127) / 255) as u8
}

fn sample_grey(picture: &RgbaImage, x: u32, y: u32, factor: u32) -> u8 {
    if factor == 1 {
        return grey(picture.get_pixel(x, y).0);
    }
    let (left, top) = (x * factor, y * factor);
    let right = (left + factor).min(picture.width());
    let bottom = (top + factor).min(picture.height());
    let mut sum = 0u32;
    let mut count = 0u32;
    for py in top..bottom {
        for px in left..right {
            sum += u32::from(grey(picture.get_pixel(px, py).0));
            count += 1;
        }
    }
    ((sum + count / 2) / count.max(1)) as u8
}

pub(crate) fn read(picture: &RgbaImage) -> Vec<Code> {
    let factor = shrink_factor(picture.width(), picture.height());
    let codes = read_shrunk(picture, factor);
    if codes.is_empty() && factor > 1 {
        return read_shrunk(picture, 1);
    }
    codes
}

fn read_shrunk(picture: &RgbaImage, factor: u32) -> Vec<Code> {
    let width = (picture.width() / factor).max(1);
    let height = (picture.height() / factor).max(1);
    let mut prepared = rqrr::PreparedImage::prepare_from_greyscale(
        width as usize,
        height as usize,
        |x, y| sample_grey(picture, x as u32, y as u32, factor),
    );
    let mut codes: Vec<Code> = Vec::new();
    for grid in prepared.detect_grids() {
        let Ok((_, text)) = grid.decode() else {
            continue;
        };
        if text.is_empty() || codes.iter().any(|code| code.text == text) {
            continue;
        }
        let xs = grid.bounds.iter().map(|point| point.x.max(0) as u32);
        let ys = grid.bounds.iter().map(|point| point.y.max(0) as u32);
        let (left, right) = (xs.clone().min().unwrap_or(0), xs.max().unwrap_or(0));
        let (top, bottom) = (ys.clone().min().unwrap_or(0), ys.max().unwrap_or(0));
        codes.push(Code::new(text, Rect::new((left * factor) as i32, (top * factor) as i32, (right - left) * factor, (bottom - top) * factor)));
    }
    codes
}

#[cfg(test)]
mod tests {
    use image::Rgba;

    use super::*;

    #[test]
    fn downsampled_qr_reads_average_each_block_instead_of_dropping_off_grid_pixels() {
        let mut picture = RgbaImage::from_pixel(6, 6, Rgba([255, 255, 255, 255]));
        for py in 0..3 {
            for px in 1..3 {
                picture.put_pixel(px, py, Rgba([0, 0, 0, 255]));
            }
        }
        assert!(sample_grey(&picture, 0, 0, 3) < 100);
        assert_eq!(sample_grey(&picture, 1, 0, 3), 255);
    }
}
