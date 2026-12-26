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

pub(crate) fn read(picture: &RgbaImage) -> Vec<Code> {
    let factor = shrink_factor(picture.width(), picture.height());
    let width = (picture.width() / factor).max(1);
    let height = (picture.height() / factor).max(1);
    let mut prepared = rqrr::PreparedImage::prepare_from_greyscale(
        width as usize,
        height as usize,
        |x, y| grey(picture.get_pixel(x as u32 * factor, y as u32 * factor).0),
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
        codes.push(Code {
            text,
            bounds: Rect {
                x: (left * factor) as i32,
                y: (top * factor) as i32,
                width: (right - left) * factor,
                height: (bottom - top) * factor,
            },
        });
    }
    codes
}
