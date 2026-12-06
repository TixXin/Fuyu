use std::sync::OnceLock;

const MAX_SCRGB: f32 = 125.0;
const LUT_STEPS: usize = 8192;
const WINDOW_REF_OCCLUSION_LIMIT: u32 = 12;

#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct MonitorHdrSlice {
    pub(crate) rect: (i32, i32, i32, i32),
    pub(crate) white_scale: Option<f32>,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct HdrAreaSlice {
    pub(crate) rect: (i32, i32, u32, u32),
    pub(crate) white_scale: f32,
}

#[derive(Clone, Copy)]
pub(crate) struct Fp16View<'a> {
    pub(crate) bytes: &'a [u8],
    pub(crate) row_pitch: usize,
    pub(crate) x: usize,
    pub(crate) y: usize,
    pub(crate) width: usize,
    pub(crate) height: usize,
}

#[allow(dead_code)]
pub(crate) mod display_abi {
    pub(crate) const QDC_ONLY_ACTIVE_PATHS: u32 = 0x0000_0002;
    pub(crate) const ERROR_INSUFFICIENT_BUFFER: i32 = 122;
    pub(crate) const INFO_GET_SOURCE_NAME: u32 = 1;
    pub(crate) const INFO_GET_ADVANCED_COLOR_INFO: u32 = 9;
    pub(crate) const INFO_GET_SDR_WHITE_LEVEL: u32 = 11;
    pub(crate) const INFO_GET_ADVANCED_COLOR_INFO_2: u32 = 15;

    #[repr(C)]
    #[derive(Clone, Copy, Default)]
    pub(crate) struct Luid {
        pub(crate) low: u32,
        pub(crate) high: i32,
    }

    #[repr(C)]
    #[derive(Clone, Copy, Default)]
    pub(crate) struct DeviceInfoHeader {
        pub(crate) info_type: u32,
        pub(crate) size: u32,
        pub(crate) adapter_id: Luid,
        pub(crate) id: u32,
    }

    #[repr(C)]
    #[derive(Clone, Copy)]
    pub(crate) struct SourceDeviceName {
        pub(crate) header: DeviceInfoHeader,
        pub(crate) view_gdi_device_name: [u16; 32],
    }

    #[repr(C)]
    #[derive(Clone, Copy, Default)]
    pub(crate) struct GetAdvancedColorInfo {
        pub(crate) header: DeviceInfoHeader,
        pub(crate) value: u32,
        pub(crate) color_encoding: u32,
        pub(crate) bits_per_color_channel: u32,
    }

    #[repr(C)]
    #[derive(Clone, Copy, Default)]
    pub(crate) struct GetAdvancedColorInfo2 {
        pub(crate) header: DeviceInfoHeader,
        pub(crate) value: u32,
        pub(crate) color_encoding: u32,
        pub(crate) bits_per_color_channel: u32,
        pub(crate) active_color_mode: u32,
    }

    #[repr(C)]
    #[derive(Clone, Copy, Default)]
    pub(crate) struct SdrWhiteLevel {
        pub(crate) header: DeviceInfoHeader,
        pub(crate) sdr_white_level: u32,
    }

    #[repr(C)]
    #[derive(Clone, Copy, Default)]
    pub(crate) struct PathSourceInfo {
        pub(crate) adapter_id: Luid,
        pub(crate) id: u32,
        pub(crate) mode_info_idx: u32,
        pub(crate) status_flags: u32,
    }

    #[repr(C)]
    #[derive(Clone, Copy, Default)]
    pub(crate) struct PathTargetInfo {
        pub(crate) adapter_id: Luid,
        pub(crate) id: u32,
        pub(crate) mode_info_idx: u32,
        pub(crate) output_technology: i32,
        pub(crate) rotation: u32,
        pub(crate) scaling: u32,
        pub(crate) refresh_numerator: u32,
        pub(crate) refresh_denominator: u32,
        pub(crate) scan_line_ordering: u32,
        pub(crate) target_available: i32,
        pub(crate) status_flags: u32,
    }

    #[repr(C)]
    #[derive(Clone, Copy, Default)]
    pub(crate) struct PathInfo {
        pub(crate) source_info: PathSourceInfo,
        pub(crate) target_info: PathTargetInfo,
        pub(crate) flags: u32,
    }

    #[repr(C)]
    #[derive(Clone, Copy, Default)]
    pub(crate) struct ModeInfo {
        pub(crate) words: [u64; 8],
    }

    pub(crate) fn nul_trimmed(text: &[u16]) -> &[u16] {
        let end = text.iter().position(|&ch| ch == 0).unwrap_or(text.len());
        &text[..end]
    }
}

pub(crate) fn is_hdr_color_info(flags: u32) -> bool {
    (flags & 0b1110) == 0b0010
}

pub(crate) fn is_hdr_color_info_v2(flags: u32, active_mode: u32) -> bool {
    (flags & 0b0010) != 0 && active_mode == 2
}

pub(crate) fn sdr_white_scale(sdr_white_level: u32) -> f32 {
    if sdr_white_level == 0 {
        1.0
    } else {
        (sdr_white_level as f32 / 1000.0).max(1.0)
    }
}

pub(crate) fn f16_to_f32(bits: u16) -> f32 {
    let sign = u32::from(bits >> 15);
    let exp = u32::from((bits >> 10) & 0x1f);
    let mant = u32::from(bits & 0x03ff);
    if exp == 0 {
        if mant == 0 {
            return f32::from_bits(sign << 31);
        }
        let value = (mant as f32) * f32::from_bits(0x3380_0000);
        return if sign != 0 { -value } else { value };
    }
    if exp == 31 {
        if mant == 0 {
            return f32::from_bits((sign << 31) | 0x7f80_0000);
        }
        return f32::NAN;
    }
    f32::from_bits((sign << 31) | ((exp + 112) << 23) | (mant << 13))
}

fn srgb_lut() -> &'static [u8; LUT_STEPS + 1] {
    static LUT: OnceLock<[u8; LUT_STEPS + 1]> = OnceLock::new();
    LUT.get_or_init(|| {
        let mut table = [0u8; LUT_STEPS + 1];
        for (index, slot) in table.iter_mut().enumerate() {
            let root = index as f64 / LUT_STEPS as f64;
            let linear = root * root;
            let encoded = if linear <= 0.003_130_8 {
                linear * 12.92
            } else {
                1.055 * linear.powf(1.0 / 2.4) - 0.055
            };
            *slot = (encoded.clamp(0.0, 1.0) * 255.0 + 0.5) as u8;
        }
        table
    })
}

fn linear_to_srgb_u8(value: f32) -> u8 {
    if value.is_nan() || value <= 0.0 {
        return 0;
    }
    if value <= 0.003_130_8 {
        return (value * (12.92 * 255.0) + 0.5) as u8;
    }
    if value >= 1.0 {
        return 255;
    }
    let index = ((value.sqrt() * LUT_STEPS as f32 + 0.5) as usize).min(LUT_STEPS);
    srgb_lut()[index]
}

fn sanitize_scrgb(value: f32) -> f32 {
    if value.is_nan() || value <= 0.0 {
        0.0
    } else if !value.is_finite() {
        MAX_SCRGB
    } else {
        value.min(MAX_SCRGB)
    }
}

pub(crate) fn tone_map_rgb([r, g, b]: [f32; 3], white_scale: f32) -> [u8; 3] {
    let inv_scale = if white_scale.is_finite() && white_scale > 0.0 { 1.0 / white_scale } else { 1.0 };
    let r = sanitize_scrgb(r) * inv_scale;
    let g = sanitize_scrgb(g) * inv_scale;
    let b = sanitize_scrgb(b) * inv_scale;
    let peak = r.max(g).max(b);
    if peak <= 1.0 {
        return [linear_to_srgb_u8(r), linear_to_srgb_u8(g), linear_to_srgb_u8(b)];
    }
    let ratio = 1.0 / peak;
    [
        linear_to_srgb_u8(r * ratio),
        linear_to_srgb_u8(g * ratio),
        linear_to_srgb_u8(b * ratio),
    ]
}

fn valid_fp16_view(view: Fp16View<'_>) -> Option<(usize, usize)> {
    if view.width == 0 || view.height == 0 {
        return None;
    }
    let row_start = view.x.checked_mul(8)?;
    let row_bytes = view.width.checked_mul(8)?;
    let row_end = row_start.checked_add(row_bytes)?;
    let last_row = view.y.checked_add(view.height - 1)?;
    let needed = last_row.checked_mul(view.row_pitch)?.checked_add(row_end)?;
    if view.row_pitch < row_end || view.bytes.len() < needed {
        return None;
    }
    Some((row_start, row_bytes))
}

fn rgb_l1_error(a: [u8; 3], b: &[u8]) -> u32 {
    u32::from(a[0].abs_diff(b[0])) + u32::from(a[1].abs_diff(b[1])) + u32::from(a[2].abs_diff(b[2]))
}

pub(crate) fn resolve_window_white_scale(
    view: Fp16View<'_>,
    monitor_white_scale: f32,
    reference: Option<(u32, u32, &[u8])>,
) -> f32 {
    if !monitor_white_scale.is_finite() || monitor_white_scale <= 1.002 {
        return 1.0;
    }
    let Some((row_start, row_bytes)) = valid_fp16_view(view) else {
        return monitor_white_scale;
    };
    let boosted = |bits: u16| (0x3c03..0x7c00).contains(&bits);
    for row in 0..view.height {
        let start = (view.y + row) * view.row_pitch + row_start;
        for pixel in view.bytes[start..start + row_bytes].as_chunks::<8>().0 {
            let r = u16::from_le_bytes([pixel[0], pixel[1]]);
            let g = u16::from_le_bytes([pixel[2], pixel[3]]);
            let b = u16::from_le_bytes([pixel[4], pixel[5]]);
            if boosted(r) || boosted(g) || boosted(b) {
                return monitor_white_scale;
            }
        }
    }
    let Some((ref_w, ref_h, ref_rgba)) = reference else {
        return monitor_white_scale;
    };
    let expected_ref = view.width.checked_mul(view.height).and_then(|px| px.checked_mul(4));
    if (ref_w as usize, ref_h as usize) != (view.width, view.height) || Some(ref_rgba.len()) != expected_ref {
        return monitor_white_scale;
    }
    let step_x = (view.width / 32).max(1);
    let step_y = (view.height / 32).max(1);
    let (mut boosted_votes, mut unboosted_votes) = (0u32, 0u32);
    let mut sy = 0;
    while sy < view.height {
        let fp16_row = (view.y + sy) * view.row_pitch + row_start;
        let ref_row = sy * view.width * 4;
        let mut sx = 0;
        while sx < view.width {
            let off = fp16_row + sx * 8;
            let rgb = [
                f16_to_f32(u16::from_le_bytes([view.bytes[off], view.bytes[off + 1]])),
                f16_to_f32(u16::from_le_bytes([view.bytes[off + 2], view.bytes[off + 3]])),
                f16_to_f32(u16::from_le_bytes([view.bytes[off + 4], view.bytes[off + 5]])),
            ];
            let peak = sanitize_scrgb(rgb[0]).max(sanitize_scrgb(rgb[1])).max(sanitize_scrgb(rgb[2]));
            if peak >= 0.001 {
                let ref_px = &ref_rgba[ref_row + sx * 4..ref_row + sx * 4 + 3];
                let err_boosted = rgb_l1_error(tone_map_rgb(rgb, monitor_white_scale), ref_px);
                let err_unboosted = rgb_l1_error(tone_map_rgb(rgb, 1.0), ref_px);
                if err_boosted != err_unboosted && err_boosted.min(err_unboosted) <= WINDOW_REF_OCCLUSION_LIMIT {
                    if err_boosted < err_unboosted {
                        boosted_votes += 1;
                    } else {
                        unboosted_votes += 1;
                    }
                }
            }
            sx += step_x;
        }
        sy += step_y;
    }
    if unboosted_votes > boosted_votes {
        1.0
    } else {
        monitor_white_scale
    }
}

pub(crate) fn scrgb_fp16_rect_to_rgba(view: Fp16View<'_>, white_scale: f32) -> Option<Vec<u8>> {
    let (row_start, row_bytes) = valid_fp16_view(view)?;
    let mut rgba = Vec::with_capacity(view.width.checked_mul(view.height)?.checked_mul(4)?);
    for row in 0..view.height {
        let start = (view.y + row) * view.row_pitch + row_start;
        for pixel in view.bytes[start..start + row_bytes].as_chunks::<8>().0 {
            let rb = u16::from_le_bytes([pixel[0], pixel[1]]);
            let gb = u16::from_le_bytes([pixel[2], pixel[3]]);
            let bb = u16::from_le_bytes([pixel[4], pixel[5]]);
            if (rb | gb | bb) == 0 {
                rgba.extend_from_slice(&[0, 0, 0, 255]);
            } else {
                let [sr, sg, sb] = tone_map_rgb([f16_to_f32(rb), f16_to_f32(gb), f16_to_f32(bb)], white_scale);
                rgba.extend_from_slice(&[sr, sg, sb, 255]);
            }
        }
    }
    Some(rgba)
}

pub(crate) fn scrgb_fp16_to_rgba(
    bytes: &[u8],
    width: usize,
    height: usize,
    row_pitch: usize,
    white_scale: f32,
) -> Option<Vec<u8>> {
    scrgb_fp16_rect_to_rgba(Fp16View { bytes, row_pitch, x: 0, y: 0, width, height }, white_scale)
}

pub(crate) fn pick_monitor<H, G, W>(
    hdr_white_scale: Option<f32>,
    exclusive_fullscreen: bool,
    hdr: H,
    gdi: G,
    wgc: W,
) -> Option<Vec<u8>>
where
    H: FnOnce(f32) -> Option<Vec<u8>>,
    G: FnOnce() -> Option<Vec<u8>>,
    W: FnOnce() -> Option<Vec<u8>>,
{
    hdr_white_scale.and_then(hdr).or_else(|| super::blank::pick(exclusive_fullscreen, gdi, wgc))
}

fn blit_rgba(
    canvas: &mut [u8],
    canvas_width: u32,
    (dst_x, dst_y): (u32, u32),
    patch: &[u8],
    (patch_width, patch_height): (u32, u32),
) -> bool {
    let (cw, pw, ph) = (canvas_width as usize, patch_width as usize, patch_height as usize);
    let Some(expected) = pw.checked_mul(ph).and_then(|px| px.checked_mul(4)) else {
        return false;
    };
    if pw == 0 || ph == 0 || patch.len() != expected {
        return false;
    }
    let dst_row = cw.saturating_mul(4);
    let patch_row = pw * 4;
    for row in 0..ph {
        let dst_start = (dst_y as usize + row).saturating_mul(dst_row) + dst_x as usize * 4;
        let Some(dst_slice) = canvas.get_mut(dst_start..dst_start + patch_row) else {
            return false;
        };
        let src_start = row * patch_row;
        dst_slice.copy_from_slice(&patch[src_start..src_start + patch_row]);
    }
    true
}

pub(crate) fn hdr_slices_in_area(
    (x, y, width, height): (i32, i32, u32, u32),
    monitors: &[MonitorHdrSlice],
) -> Vec<HdrAreaSlice> {
    if width == 0 || height == 0 {
        return Vec::new();
    }
    let (Some(rx1), Some(ry1)) = (x.checked_add_unsigned(width), y.checked_add_unsigned(height)) else {
        return Vec::new();
    };
    let mut slices = Vec::new();
    for monitor in monitors {
        let Some(white_scale) = monitor.white_scale else {
            continue;
        };
        let (mx0, my0, mx1, my1) = monitor.rect;
        let (ix0, iy0, ix1, iy1) = (x.max(mx0), y.max(my0), rx1.min(mx1), ry1.min(my1));
        if ix0 < ix1 && iy0 < iy1 {
            slices.push(HdrAreaSlice {
                rect: (ix0, iy0, (ix1 - ix0) as u32, (iy1 - iy0) as u32),
                white_scale,
            });
        }
    }
    slices
}

pub(crate) fn capture_area<G, H>(
    rect: (i32, i32, u32, u32),
    monitors: &[MonitorHdrSlice],
    mut gdi: G,
    mut hdr: H,
) -> Option<Vec<u8>>
where
    G: FnMut((i32, i32, u32, u32)) -> Option<Vec<u8>>,
    H: FnMut((i32, i32, u32, u32), f32) -> Option<Vec<u8>>,
{
    let (x, y, width, height) = rect;
    if width == 0 || height == 0 {
        return None;
    }
    let _ = (x.checked_add_unsigned(width)?, y.checked_add_unsigned(height)?);
    let hdr_slices = hdr_slices_in_area(rect, monitors);
    if hdr_slices.is_empty() {
        return gdi(rect);
    }
    if hdr_slices.len() == 1 && hdr_slices[0].rect == rect {
        return hdr(rect, hdr_slices[0].white_scale).or_else(|| gdi(rect));
    }
    let out_len = (width as usize).checked_mul(height as usize)?.checked_mul(4)?;
    let (mut canvas, had_base) = match gdi(rect) {
        Some(buf) if buf.len() == out_len => (buf, true),
        _ => {
            let mut blank = vec![0u8; out_len];
            for px in blank.as_chunks_mut::<4>().0 {
                px[3] = 255;
            }
            (blank, false)
        }
    };
    let mut any_hdr = false;
    for slice in hdr_slices {
        let (ix, iy, iw, ih) = slice.rect;
        let patched = hdr(slice.rect, slice.white_scale)
            .is_some_and(|patch| blit_rgba(&mut canvas, width, ((ix - x) as u32, (iy - y) as u32), &patch, (iw, ih)));
        any_hdr |= patched;
    }
    (had_base || any_hdr).then_some(canvas)
}
