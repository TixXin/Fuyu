use serde::Deserialize;

use super::output::Picture;
use super::window_shadow::{box_blur_3, rounded_mask};

const MAX_PADDING: u32 = 200;
const MAX_RADIUS: u32 = 64;
const MAX_PIXELS: u64 = 120_000_000;
const SHADOW_OFFSET: f32 = 8.0;
const SHADOW_BLUR: f32 = 16.0;
const SHADOW_ALPHA: f32 = 0.35;

#[derive(Deserialize, Default, Clone, Debug, PartialEq, Eq)]
#[serde(rename_all = "camelCase", default)]
pub(crate) struct Style {
    pub background: String,
    pub padding: u32,
    pub radius: u32,
    pub shadow: bool,
    pub ratio: String,
}

enum Fill {
    Clear,
    Solid([u8; 3]),
    Gradient([u8; 3], [u8; 3]),
}

fn fill_of(name: &str) -> Fill {
    match name {
        "white" => Fill::Solid([255, 255, 255]),
        "light" => Fill::Solid([242, 242, 247]),
        "dark" => Fill::Solid([28, 28, 30]),
        "sunset" => Fill::Gradient([255, 154, 158], [250, 208, 196]),
        "ocean" => Fill::Gradient([79, 172, 254], [0, 242, 254]),
        "grape" => Fill::Gradient([161, 140, 209], [251, 194, 235]),
        "forest" => Fill::Gradient([67, 233, 123], [56, 249, 215]),
        _ => Fill::Clear,
    }
}

fn ratio_of(name: &str) -> Option<(u64, u64)> {
    match name {
        "16:9" => Some((16, 9)),
        "4:3" => Some((4, 3)),
        "1:1" => Some((1, 1)),
        _ => None,
    }
}

pub(crate) fn parse(text: &str) -> Option<Style> {
    serde_json::from_str(text).ok()
}

fn canvas_size(width: u32, height: u32, pad: u32, ratio: Option<(u64, u64)>) -> (u32, u32) {
    let base_w = u64::from(width) + u64::from(pad) * 2;
    let base_h = u64::from(height) + u64::from(pad) * 2;
    let (out_w, out_h) = match ratio {
        Some((rw, rh)) if base_w * rh >= base_h * rw => (base_w, (base_w * rh).div_ceil(rw)),
        Some((rw, rh)) => ((base_h * rw).div_ceil(rh), base_h),
        None => (base_w, base_h),
    };
    if out_w * out_h > MAX_PIXELS {
        return (base_w.min(u64::from(u32::MAX)) as u32, base_h.min(u64::from(u32::MAX)) as u32);
    }
    (out_w as u32, out_h as u32)
}

fn paint(fill: &Fill, width: usize, height: usize) -> Vec<u8> {
    let mut rgba = vec![0u8; width * height * 4];
    let span = (width + height).saturating_sub(2).max(1) as f32;
    for y in 0..height {
        for x in 0..width {
            let at = (y * width + x) * 4;
            let color = match fill {
                Fill::Clear => continue,
                Fill::Solid(color) => *color,
                Fill::Gradient(from, to) => {
                    let t = (x + y) as f32 / span;
                    std::array::from_fn(|i| (f32::from(from[i]) + (f32::from(to[i]) - f32::from(from[i])) * t).round() as u8)
                }
            };
            rgba[at..at + 4].copy_from_slice(&[color[0], color[1], color[2], 255]);
        }
    }
    rgba
}

fn blend(dst: &mut [u8], src: [u8; 3], alpha: f32) {
    if alpha <= 0.0 {
        return;
    }
    let da = f32::from(dst[3]) / 255.0;
    let out_a = alpha + da * (1.0 - alpha);
    for i in 0..3 {
        let mixed = (f32::from(src[i]) * alpha + f32::from(dst[i]) * da * (1.0 - alpha)) / out_a;
        dst[i] = mixed.round().clamp(0.0, 255.0) as u8;
    }
    dst[3] = (out_a * 255.0).round().clamp(0.0, 255.0) as u8;
}

pub(crate) fn apply(picture: &Picture, style: &Style, scale: f64) -> Picture {
    let (width, height) = (picture.width as usize, picture.height as usize);
    if width == 0 || height == 0 || picture.rgba.len() < width * height * 4 {
        return Picture { width: picture.width, height: picture.height, rgba: picture.rgba.clone() };
    }
    let s = if scale.is_finite() && scale > 0.0 { scale.clamp(0.5, 4.0) as f32 } else { 1.0 };
    let pad = (style.padding.min(MAX_PADDING) as f32 * s).round() as u32;
    let radius = (style.radius.min(MAX_RADIUS) as f32 * s).min(width as f32 / 2.0).min(height as f32 / 2.0);
    let (out_w, out_h) = canvas_size(picture.width, picture.height, pad, ratio_of(&style.ratio));
    let (w, h) = (out_w as usize, out_h as usize);
    let (left, top) = ((w - width) / 2, (h - height) / 2);
    let mut rgba = paint(&fill_of(&style.background), w, h);
    let mask = rounded_mask(width, height, radius);

    if style.shadow {
        let offset = (SHADOW_OFFSET * s).round() as usize;
        let mut shade = vec![0.0f32; w * h];
        for y in 0..height {
            let dy = (top + y + offset).min(h - 1);
            shade[dy * w + left..dy * w + left + width].copy_from_slice(&mask[y * width..(y + 1) * width]);
        }
        box_blur_3(&mut shade, w, h, (SHADOW_BLUR * s).round().max(1.0) as usize);
        for (i, coverage) in shade.iter().enumerate() {
            blend(&mut rgba[i * 4..i * 4 + 4], [0, 0, 0], (coverage * SHADOW_ALPHA).clamp(0.0, 1.0));
        }
    }

    for y in 0..height {
        for x in 0..width {
            let src = (y * width + x) * 4;
            let alpha = f32::from(picture.rgba[src + 3]) / 255.0 * mask[y * width + x];
            let dst = ((top + y) * w + left + x) * 4;
            blend(&mut rgba[dst..dst + 4], [picture.rgba[src], picture.rgba[src + 1], picture.rgba[src + 2]], alpha);
        }
    }
    Picture { width: out_w, height: out_h, rgba }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn solid(width: u32, height: u32) -> Picture {
        Picture { width, height, rgba: [10u8, 200, 30, 255].repeat((width * height) as usize) }
    }

    fn pixel(picture: &Picture, x: u32, y: u32) -> [u8; 4] {
        let at = ((y * picture.width + x) * 4) as usize;
        picture.rgba[at..at + 4].try_into().unwrap()
    }

    #[test]
    fn the_style_comes_from_json_with_missing_fields_defaulted() {
        assert_eq!(parse(r#"{"background":"ocean","padding":40}"#), Some(Style { background: "ocean".into(), padding: 40, ..Style::default() }));
        assert_eq!(parse("not json"), None);
    }

    #[test]
    fn padding_and_background_surround_the_picture_scaled_to_physical_pixels() {
        let style = Style { background: "white".into(), padding: 10, ..Style::default() };
        let out = apply(&solid(40, 20), &style, 2.0);
        assert_eq!((out.width, out.height), (80, 60));
        assert_eq!(pixel(&out, 0, 0), [255, 255, 255, 255]);
        assert_eq!(pixel(&out, 20, 20), [10, 200, 30, 255]);
        assert_eq!(pixel(&out, 59, 39), [10, 200, 30, 255]);
        assert_eq!(pixel(&out, 60, 40), [255, 255, 255, 255]);
    }

    #[test]
    fn a_ratio_grows_the_short_side_and_keeps_the_picture_centred() {
        let style = Style { background: "dark".into(), ratio: "1:1".into(), ..Style::default() };
        let out = apply(&solid(100, 40), &style, 1.0);
        assert_eq!((out.width, out.height), (100, 100));
        assert_eq!(pixel(&out, 50, 29), [28, 28, 30, 255]);
        assert_eq!(pixel(&out, 50, 30), [10, 200, 30, 255]);
        assert_eq!(pixel(&out, 50, 69), [10, 200, 30, 255]);
        assert_eq!(pixel(&out, 50, 70), [28, 28, 30, 255]);
        let tall = apply(&solid(40, 90), &Style { ratio: "16:9".into(), ..Style::default() }, 1.0);
        assert_eq!((tall.width, tall.height), (160, 90));
    }

    #[test]
    fn round_corners_show_the_background_and_a_shadow_darkens_below() {
        let style = Style { background: "white".into(), padding: 30, radius: 12, shadow: true, ..Style::default() };
        let out = apply(&solid(100, 60), &style, 1.0);
        let corner = pixel(&out, 30, 30);
        assert!(corner[0] > 200, "the cut corner is background, not picture: {corner:?}");
        assert_eq!(pixel(&out, 80, 60), [10, 200, 30, 255]);
        let below = pixel(&out, 80, 95);
        assert!(below[0] < 240 && below[3] == 255, "the shadow shows under the picture: {below:?}");
        assert!(pixel(&out, 80, 2)[0] > below[0], "the shadow falls downwards");
    }

    #[test]
    fn a_transparent_background_keeps_the_margin_clear_and_gradients_run_corner_to_corner() {
        let clear = apply(&solid(10, 10), &Style { padding: 5, ..Style::default() }, 1.0);
        assert_eq!(pixel(&clear, 0, 0), [0, 0, 0, 0]);
        let ocean = apply(&solid(10, 10), &Style { background: "ocean".into(), padding: 5, ..Style::default() }, 1.0);
        assert_eq!(pixel(&ocean, 0, 0), [79, 172, 254, 255]);
        assert_eq!(pixel(&ocean, 19, 19), [0, 242, 254, 255]);
    }

    #[test]
    fn a_ratio_that_would_need_too_many_pixels_is_left_out() {
        assert_eq!(canvas_size(1000, 200_000, 0, Some((1, 1))), (1000, 200_000));
        assert_eq!(canvas_size(1000, 500, 0, Some((1, 1))), (1000, 1000));
    }
}
