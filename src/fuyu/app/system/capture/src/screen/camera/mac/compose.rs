use app_system_base::{Error, Result};
use fuyu_system_capture::screen::{Display, Rect};

use crate::screen::{MAX_PIXELS, MAX_SIDE, Picture, overlap};

const MIN_SAMPLE_POINTS: i32 = 2;

#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct SlicePlan {
    pub display_id: u32,
    pub sample_rect: Rect,
    pub native_pixels: (u32, u32),
    pub native_crop_offset: (u32, u32),
    pub native_crop_pixels: (u32, u32),
    pub target_pixels: (u32, u32),
    pub canvas_pos: (u32, u32),
}

#[derive(Debug, Clone, PartialEq)]
pub(super) struct RegionPlan {
    pub width: u32,
    pub height: u32,
    pub scale: f64,
    pub single_whole: bool,
    pub slices: Vec<SlicePlan>,
}

fn display_scale(scale: f32) -> f64 {
    if scale.is_finite() {
        f64::from(scale).max(1.0)
    } else {
        1.0
    }
}

fn scaled_len(points: i32, scale: f64) -> u32 {
    (f64::from(points.max(0)) * scale).round().max(1.0) as u32
}

fn scaled_offset(points: i64, scale: f64) -> u32 {
    (points.max(0) as f64 * scale).round().max(0.0) as u32
}

pub(super) fn check_size(width: u32, height: u32) -> Result<()> {
    let w = i64::from(width);
    let h = i64::from(height);
    if w <= 0 || h <= 0 {
        return Err(Error::invalid("the rectangle is empty"));
    }
    if w > i64::from(MAX_SIDE) || h > i64::from(MAX_SIDE) || w * h > MAX_PIXELS {
        return Err(Error::invalid("the rectangle is too large"));
    }
    Ok(())
}

fn expand_inside(shared: Rect, bounds: Rect) -> Rect {
    let expand_axis = |start: i32, len: i32, bound_start: i32, bound_len: i32| -> (i32, i32) {
        if len >= MIN_SAMPLE_POINTS || bound_len <= len {
            return (start, len);
        }
        let wanted = MIN_SAMPLE_POINTS.min(bound_len);
        let bound_end = i64::from(bound_start) + i64::from(bound_len);
        let start_i64 = i64::from(start);
        let shifted = if start_i64 + i64::from(wanted) <= bound_end {
            start
        } else {
            (bound_end - i64::from(wanted)).max(i64::from(bound_start)) as i32
        };
        (shifted, wanted)
    };
    let (x, width) = expand_axis(shared.x, shared.width, bounds.x, bounds.width);
    let (y, height) = expand_axis(shared.y, shared.height, bounds.y, bounds.height);
    Rect {
        x,
        y,
        width,
        height,
    }
}

pub(super) fn best_scale(area: Rect, displays: &[Display]) -> f64 {
    let mut best: Option<(i64, f64)> = None;
    for display in displays {
        if let Some(shared) = overlap(area, display.bounds) {
            let covered = i64::from(shared.width) * i64::from(shared.height);
            let scale = display_scale(display.scale);
            if best.is_none_or(|(prev, _)| covered > prev) {
                best = Some((covered, scale));
            }
        }
    }
    best.map_or(1.0, |(_, scale)| scale)
}

pub(super) fn plan_region(area: Rect, displays: &[Display]) -> Result<RegionPlan> {
    if area.width <= 0 || area.height <= 0 {
        return Err(Error::invalid("the rectangle is empty"));
    }
    let mut hits = Vec::new();
    let mut scale = 1.0f64;
    for display in displays {
        let Some(shared) = overlap(area, display.bounds) else {
            continue;
        };
        let Ok(display_id) = display.id.parse::<u32>() else {
            continue;
        };
        let own_scale = display_scale(display.scale);
        if own_scale > scale {
            scale = own_scale;
        }
        hits.push((display_id, display.bounds, own_scale, shared));
    }
    if hits.is_empty() {
        return Err(Error::not_found("the rectangle is outside every display"));
    }
    let width = scaled_len(area.width, scale);
    let height = scaled_len(area.height, scale);
    check_size(width, height)?;

    let single_whole = hits.len() == 1 && hits[0].3 == area;
    let mut slices = Vec::with_capacity(hits.len());
    for (display_id, bounds, own_scale, shared) in hits {
        let left_pts = i64::from(shared.x) - i64::from(area.x);
        let top_pts = i64::from(shared.y) - i64::from(area.y);
        let right_pts = left_pts + i64::from(shared.width);
        let bottom_pts = top_pts + i64::from(shared.height);
        let canvas_x = scaled_offset(left_pts, scale).min(width);
        let canvas_y = scaled_offset(top_pts, scale).min(height);
        let canvas_right = if single_whole {
            width
        } else {
            scaled_offset(right_pts, scale).min(width)
        };
        let canvas_bottom = if single_whole {
            height
        } else {
            scaled_offset(bottom_pts, scale).min(height)
        };
        let target_w = canvas_right.saturating_sub(canvas_x);
        let target_h = canvas_bottom.saturating_sub(canvas_y);
        if target_w == 0 || target_h == 0 {
            continue;
        }
        let sample_rect = expand_inside(shared, bounds);
        let native_crop_x = scaled_offset(i64::from(shared.x) - i64::from(sample_rect.x), own_scale);
        let native_crop_y = scaled_offset(i64::from(shared.y) - i64::from(sample_rect.y), own_scale);
        let same_scale = (own_scale - scale).abs() < 1e-6;
        let native_crop_w = if same_scale {
            target_w
        } else {
            scaled_len(shared.width, own_scale)
        };
        let native_crop_h = if same_scale {
            target_h
        } else {
            scaled_len(shared.height, own_scale)
        };
        let native_w = scaled_len(sample_rect.width, own_scale)
            .max(native_crop_x.saturating_add(native_crop_w));
        let native_h = scaled_len(sample_rect.height, own_scale)
            .max(native_crop_y.saturating_add(native_crop_h));
        check_size(native_w, native_h)?;
        slices.push(SlicePlan {
            display_id,
            sample_rect,
            native_pixels: (native_w, native_h),
            native_crop_offset: (native_crop_x, native_crop_y),
            native_crop_pixels: (native_crop_w, native_crop_h),
            target_pixels: (target_w, target_h),
            canvas_pos: (canvas_x, canvas_y),
        });
    }
    Ok(RegionPlan {
        width,
        height,
        scale,
        single_whole,
        slices,
    })
}

pub(super) fn crop(picture: &Picture, x: u32, y: u32, width: u32, height: u32) -> Option<Picture> {
    if width == 0
        || height == 0
        || x.checked_add(width)? > picture.width
        || y.checked_add(height)? > picture.height
    {
        return None;
    }
    let src_stride = (picture.width as usize).checked_mul(4)?;
    if picture.rgba.len() < src_stride.checked_mul(picture.height as usize)? {
        return None;
    }
    if x == 0 && y == 0 && width == picture.width && height == picture.height {
        return Some(picture.clone());
    }
    let row_bytes = (width as usize) * 4;
    let start_x = (x as usize) * 4;
    let mut rgba = Vec::with_capacity(row_bytes * (height as usize));
    for row in (y as usize)..(y as usize + height as usize) {
        let from = row * src_stride + start_x;
        rgba.extend_from_slice(&picture.rgba[from..from + row_bytes]);
    }
    Some(Picture {
        width,
        height,
        rgba,
    })
}

pub(super) fn scale_picture(picture: Picture, dst_w: u32, dst_h: u32) -> Result<Picture> {
    if picture.width == dst_w && picture.height == dst_h {
        return Ok(picture);
    }
    check_size(dst_w, dst_h)?;
    let (src_w, src_h) = (picture.width as usize, picture.height as usize);
    let Some(needed) = src_w.checked_mul(src_h).and_then(|n| n.checked_mul(4)) else {
        return Err(Error::failed("the picture could not be resized"));
    };
    if src_w == 0 || src_h == 0 || picture.rgba.len() < needed {
        return Err(Error::failed("the picture could not be resized"));
    }
    let (out_w, out_h) = (dst_w as usize, dst_h as usize);
    let mut x_map = Vec::with_capacity(out_w);
    for x in 0..out_w {
        let pos = ((x as f64 + 0.5) * src_w as f64 / out_w as f64 - 0.5)
            .clamp(0.0, (src_w - 1) as f64);
        let x0 = pos.floor() as usize;
        let x1 = (x0 + 1).min(src_w - 1);
        let fx = ((pos - x0 as f64) * 256.0).round() as u32;
        x_map.push((x0 * 4, x1 * 4, fx));
    }
    let src_stride = src_w * 4;
    let mut rgba = Vec::with_capacity(out_w * out_h * 4);
    for y in 0..out_h {
        let pos = ((y as f64 + 0.5) * src_h as f64 / out_h as f64 - 0.5)
            .clamp(0.0, (src_h - 1) as f64);
        let y0 = pos.floor() as usize;
        let y1 = (y0 + 1).min(src_h - 1);
        let fy = ((pos - y0 as f64) * 256.0).round() as u32;
        let iy = 256 - fy;
        let row0 = &picture.rgba[y0 * src_stride..(y0 + 1) * src_stride];
        let row1 = &picture.rgba[y1 * src_stride..(y1 + 1) * src_stride];
        for &(x0, x1, fx) in &x_map {
            let ix = 256 - fx;
            for ch in 0..4 {
                let top = u32::from(row0[x0 + ch]) * ix + u32::from(row0[x1 + ch]) * fx;
                let bot = u32::from(row1[x0 + ch]) * ix + u32::from(row1[x1 + ch]) * fx;
                let mixed = (top * iy + bot * fy + 32_768) >> 16;
                rgba.push(mixed.min(255) as u8);
            }
        }
    }
    Ok(Picture {
        width: dst_w,
        height: dst_h,
        rgba,
    })
}

pub(super) fn finish_slice(slice: &SlicePlan, sampled: Picture) -> Result<Picture> {
    let (cx, cy) = slice.native_crop_offset;
    let (cw, ch) = slice.native_crop_pixels;
    let cut = if (cx, cy) == (0, 0) && (sampled.width, sampled.height) == (cw, ch) {
        let needed = (cw as usize).saturating_mul(ch as usize).saturating_mul(4);
        if sampled.rgba.len() >= needed {
            sampled
        } else {
            return Err(Error::failed("the picture could not be cropped"));
        }
    } else {
        crop(&sampled, cx, cy, cw, ch)
            .ok_or_else(|| Error::failed("the picture could not be cropped"))?
    };
    scale_picture(cut, slice.target_pixels.0, slice.target_pixels.1)
}

pub(super) fn finish_region(
    plan: &RegionPlan,
    mut patches: Vec<((u32, u32), Picture)>,
) -> Result<Picture> {
    if plan.single_whole && patches.len() == 1 && patches[0].0 == (0, 0) {
        let picture = patches.remove(0).1;
        if picture.width == plan.width && picture.height == plan.height {
            return Ok(picture);
        }
    }
    assemble(plan.width, plan.height, &patches)
}

pub(super) fn assemble(
    width: u32,
    height: u32,
    patches: &[((u32, u32), Picture)],
) -> Result<Picture> {
    check_size(width, height)?;
    if patches.is_empty() {
        return Err(Error::failed("the screen could not be read"));
    }
    let canvas_w = width as usize;
    let canvas_h = height as usize;
    let mut rgba = [0u8, 0, 0, 255].repeat(canvas_w * canvas_h);
    for ((left, top), patch) in patches {
        let (left, top) = (*left as usize, *top as usize);
        let (pw, ph) = (patch.width as usize, patch.height as usize);
        if pw == 0 || ph == 0 || patch.rgba.len() < pw * ph * 4 || left >= canvas_w || top >= canvas_h
        {
            continue;
        }
        let copy_w = pw.min(canvas_w - left);
        let copy_h = ph.min(canvas_h - top);
        for line in 0..copy_h {
            let src_from = line * pw * 4;
            let dst_from = ((top + line) * canvas_w + left) * 4;
            rgba[dst_from..dst_from + copy_w * 4]
                .copy_from_slice(&patch.rgba[src_from..src_from + copy_w * 4]);
        }
    }
    Ok(Picture {
        width,
        height,
        rgba,
    })
}

pub(super) fn make_opaque(rgba: &mut [u8]) {
    for dot in rgba.as_chunks_mut::<4>().0 {
        dot[3] = 255;
    }
}

pub(super) fn unpremultiply_rgba(rgba: &mut [u8]) {
    for dot in rgba.as_chunks_mut::<4>().0 {
        let alpha = dot[3];
        if alpha == 0 {
            *dot = [0, 0, 0, 0];
        } else if alpha < 255 {
            let a = u16::from(alpha);
            let un = |channel: u8| ((u16::from(channel) * 255 + a / 2) / a).min(255) as u8;
            dot[0] = un(dot[0]);
            dot[1] = un(dot[1]);
            dot[2] = un(dot[2]);
        }
    }
}
