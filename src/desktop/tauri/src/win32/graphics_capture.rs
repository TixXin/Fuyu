use std::time::Duration;

use windows::Win32::Foundation::HWND;

pub(crate) use fuyu_platform::win32::graphics_capture::{grab_screen, grab_window};
use fuyu_platform::win32::graphics_capture::{
    grab_screen_hdr_with, grab_window_hdr_with, RawHdrStream,
};

pub(crate) struct HdrAreaStream(RawHdrStream);

impl HdrAreaStream {
    pub(crate) fn open(rect: (i32, i32, u32, u32)) -> Option<Self> {
        RawHdrStream::open(rect).map(Self)
    }

    pub(crate) fn grab(&mut self, white_scale: f32, wait: Duration) -> Option<Vec<u8>> {
        self.0.grab_with(white_scale.to_bits(), wait, |bytes, pitch, width, height| {
            crate::screenshot::hdr::scrgb_fp16_to_rgba(bytes, width as usize, height as usize, pitch, white_scale)
        })
    }
}

pub(crate) fn grab_screen_hdr(
    rect: (i32, i32, u32, u32),
    white_scale: f32,
    wait: Duration,
) -> Option<Vec<u8>> {
    grab_screen_hdr_with(rect, wait, |bytes, pitch, width, height| {
        crate::screenshot::hdr::scrgb_fp16_to_rgba(bytes, width as usize, height as usize, pitch, white_scale)
    })
}

pub(crate) fn grab_window_hdr(
    hwnd: HWND,
    white_scale: f32,
    reference: Option<(u32, u32, &[u8])>,
    wait: Duration,
) -> Option<(u32, u32, Vec<u8>)> {
    grab_window_hdr_with(hwnd, wait, |bytes, pitch, (crop_x, crop_y, crop_w, crop_h)| {
        let view = crate::screenshot::hdr::Fp16View {
            bytes,
            row_pitch: pitch,
            x: crop_x as usize,
            y: crop_y as usize,
            width: crop_w as usize,
            height: crop_h as usize,
        };
        let scale = crate::screenshot::hdr::resolve_window_white_scale(view, white_scale, reference);
        crate::screenshot::hdr::scrgb_fp16_rect_to_rgba(view, scale)
    })
}
