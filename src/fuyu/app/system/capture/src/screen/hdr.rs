use app_system_base::{Error, Result};
use fuyu_system_capture::screen::Rect;

use super::shot::{Picture, overlap};

const BRIGHTEST: f32 = 125.0;
const STEPS: usize = 8192;

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Slice {
    pub area: Rect,
    pub white: Option<f32>,
}

pub fn half(bits: u16) -> f32 {
    let sign = u32::from(bits >> 15);
    let exponent = u32::from((bits >> 10) & 0x1f);
    let mantissa = u32::from(bits & 0x03ff);
    match (exponent, mantissa) {
        (0, 0) => f32::from_bits(sign << 31),
        (0, _) => {
            let value = mantissa as f32 * f32::from_bits(0x3380_0000);
            if sign == 0 { value } else { -value }
        }
        (31, 0) => f32::from_bits((sign << 31) | 0x7f80_0000),
        (31, _) => f32::NAN,
        _ => f32::from_bits((sign << 31) | ((exponent + 112) << 23) | (mantissa << 13)),
    }
}

pub struct Tones([u8; STEPS + 1]);

impl Tones {
    pub fn new() -> Self {
        let mut table = [0u8; STEPS + 1];
        for (index, slot) in table.iter_mut().enumerate() {
            let root = index as f64 / STEPS as f64;
            let linear = root * root;
            let encoded = if linear <= 0.003_130_8 {
                linear * 12.92
            } else {
                1.055 * linear.powf(1.0 / 2.4) - 0.055
            };
            *slot = (encoded.clamp(0.0, 1.0) * 255.0 + 0.5) as u8;
        }
        Self(table)
    }

    fn encode(&self, value: f32) -> u8 {
        if value.is_nan() || value <= 0.0 {
            0
        } else if value <= 0.003_130_8 {
            (value * (12.92 * 255.0) + 0.5) as u8
        } else if value >= 1.0 {
            255
        } else {
            self.0[((value.sqrt() * STEPS as f32 + 0.5) as usize).min(STEPS)]
        }
    }

    pub fn map(&self, color: [f32; 3], white: f32) -> [u8; 3] {
        let down = if white.is_finite() && white > 0.0 {
            1.0 / white
        } else {
            1.0
        };
        let color = color.map(|value| {
            let value = if value.is_nan() || value <= 0.0 {
                0.0
            } else {
                value.min(BRIGHTEST)
            };
            value * down
        });
        let peak = color[0].max(color[1]).max(color[2]);
        let ratio = if peak > 1.0 { 1.0 / peak } else { 1.0 };
        color.map(|value| self.encode(value * ratio))
    }
}

pub fn from_scrgb(bytes: &[u8], pitch: usize, area: Rect, white: f32) -> Option<Picture> {
    let x = usize::try_from(area.x).ok()?;
    let y = usize::try_from(area.y).ok()?;
    let width = usize::try_from(area.width)
        .ok()
        .filter(|&width| width > 0)?;
    let height = usize::try_from(area.height)
        .ok()
        .filter(|&height| height > 0)?;
    let start = x.checked_mul(8)?;
    let row = width.checked_mul(8)?;
    let end = start.checked_add(row)?;
    let needed = y
        .checked_add(height - 1)?
        .checked_mul(pitch)?
        .checked_add(end)?;
    if pitch < end || bytes.len() < needed {
        return None;
    }
    let tones = Tones::new();
    let mut rgba = Vec::with_capacity(width.checked_mul(height)?.checked_mul(4)?);
    for line in y..y + height {
        let from = line * pitch + start;
        for dot in bytes[from..from + row].as_chunks::<8>().0 {
            let parts = [0, 2, 4].map(|at| u16::from_le_bytes([dot[at], dot[at + 1]]));
            let [r, g, b] = tones.map(parts.map(half), white);
            rgba.extend_from_slice(&[r, g, b, 255]);
        }
    }
    Some(Picture {
        width: width as u32,
        height: height as u32,
        rgba: rgba.into(),
    })
}

fn paste(canvas: &mut Picture, at: (i32, i32), patch: &Picture) -> bool {
    let (Ok(left), Ok(top)) = (usize::try_from(at.0), usize::try_from(at.1)) else {
        return false;
    };
    let width = canvas.width as usize;
    let (patch_width, patch_height) = (patch.width as usize, patch.height as usize);
    if left + patch_width > width
        || top + patch_height > canvas.height as usize
        || patch.rgba.len() != patch_width * patch_height * 4
        || patch_width == 0
    {
        return false;
    }
    for (line, row) in patch.rgba.chunks_exact(patch_width * 4).enumerate() {
        let from = ((top + line) * width + left) * 4;
        canvas.rgba[from..from + row.len()].copy_from_slice(row);
    }
    true
}

pub fn compose(
    area: Rect,
    displays: &[Slice],
    mut plain: impl FnMut(Rect) -> Result<Picture>,
    mut bright: impl FnMut(Rect, f32) -> Option<Picture>,
) -> Result<Picture> {
    let hdr: Vec<(Rect, f32)> = displays
        .iter()
        .filter_map(|one| Some((overlap(area, one.area)?, one.white?)))
        .collect();
    match hdr[..] {
        [] => return plain(area),
        [(part, white)] if part == area => {
            return bright(area, white).map_or_else(|| plain(area), Ok);
        }
        _ => {}
    }
    let base = plain(area);
    let had_base = base.is_ok();
    let mut canvas = base.unwrap_or_else(|_| {
        let dots = area.width as usize * area.height as usize;
        Picture {
            width: area.width as u32,
            height: area.height as u32,
            rgba: [0u8, 0, 0, 255].repeat(dots).into(),
        }
    });
    let mut patched = false;
    for (part, white) in hdr {
        if let Some(patch) = bright(part, white) {
            patched |= paste(&mut canvas, (part.x - area.x, part.y - area.y), &patch);
        }
    }
    (had_base || patched)
        .then_some(canvas)
        .ok_or_else(|| Error::failed("the screen could not be read"))
}

fn black(picture: &Picture) -> bool {
    picture
        .rgba
        .as_chunks::<4>()
        .0
        .iter()
        .all(|dot| dot[0] == 0 && dot[1] == 0 && dot[2] == 0)
}

pub fn pick(
    exclusive: bool,
    plain: impl FnOnce() -> Result<Picture>,
    composed: impl FnOnce() -> Option<Picture>,
) -> Result<Picture> {
    pick_region(exclusive, true, plain, composed)
}

pub fn pick_region(
    exclusive: bool,
    allow_black_fallback: bool,
    plain: impl FnOnce() -> Result<Picture>,
    composed: impl FnOnce() -> Option<Picture>,
) -> Result<Picture> {
    if exclusive {
        return composed().map_or_else(plain, Ok);
    }
    let shot = plain();
    if !allow_black_fallback || shot.as_ref().is_ok_and(|picture| !black(picture)) {
        return shot;
    }
    composed().map_or(shot, Ok)
}

pub fn compose_from(
    area: Rect,
    displays: &[Slice],
    mut read: impl FnMut(Rect, Option<f32>) -> Option<Picture>,
) -> Option<Picture> {
    let parts: Vec<(Rect, Option<f32>)> = displays
        .iter()
        .filter_map(|one| Some((overlap(area, one.area)?, one.white)))
        .collect();
    if let [(part, white)] = parts[..]
        && part == area
    {
        return read(area, white);
    }
    let width = u32::try_from(area.width).ok().filter(|&w| w > 0)?;
    let height = u32::try_from(area.height).ok().filter(|&h| h > 0)?;
    let dots = (width as usize).checked_mul(height as usize)?;
    let mut canvas = Picture {
        width,
        height,
        rgba: [0u8, 0, 0, 255].repeat(dots).into(),
    };
    let mut patched = false;
    for (part, white) in parts {
        if let Some(patch) = read(part, white) {
            patched |= paste(&mut canvas, (part.x - area.x, part.y - area.y), &patch);
        }
    }
    patched.then_some(canvas)
}

#[cfg(test)]
mod tests;
