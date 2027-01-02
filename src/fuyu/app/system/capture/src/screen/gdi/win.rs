use std::ffi::c_void;

use app_system_base::{Error, Result};
use fuyu_system_capture::screen::Rect;
use windows::Win32::{
    Graphics::Gdi::{
        BI_RGB, BITMAPINFO, BITMAPINFOHEADER, BLACKNESS, BitBlt, CAPTUREBLT,
        CreateCompatibleBitmap, CreateCompatibleDC, DIB_RGB_COLORS, DeleteDC, DeleteObject, GetDC,
        GetDIBits, HBITMAP, HDC, HGDIOBJ, PatBlt, ReleaseDC, SRCCOPY, SelectObject,
    },
    UI::HiDpi::{
        DPI_AWARENESS_CONTEXT, DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2,
        SetThreadDpiAwarenessContext,
    },
};

use crate::screen::shot::Picture;

pub struct Physical(DPI_AWARENESS_CONTEXT);

impl Physical {
    pub fn enter() -> Self {
        let before =
            unsafe { SetThreadDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2) };
        Self(before)
    }
}

impl Drop for Physical {
    fn drop(&mut self) {
        if !self.0.0.is_null() {
            unsafe { SetThreadDpiAwarenessContext(self.0) };
        }
    }
}

struct ScreenDc(HDC);

impl Drop for ScreenDc {
    fn drop(&mut self) {
        unsafe { ReleaseDC(None, self.0) };
    }
}

struct MemoryDc(HDC);

impl Drop for MemoryDc {
    fn drop(&mut self) {
        let _ = unsafe { DeleteDC(self.0) };
    }
}

struct Bitmap(HBITMAP);

impl Drop for Bitmap {
    fn drop(&mut self) {
        let _ = unsafe { DeleteObject(HGDIOBJ(self.0.0)) };
    }
}

fn refused() -> Error {
    Error::failed("the screen could not be read")
}

pub fn grab(area: Rect) -> Result<Picture> {
    let (width, height) = (area.width.max(0) as usize, area.height.max(0) as usize);
    if width == 0 || height == 0 {
        return Err(Error::invalid("the rectangle is empty"));
    }
    let _physical = Physical::enter();
    let screen = ScreenDc(unsafe { GetDC(None) });
    if screen.0.is_invalid() {
        return Err(refused());
    }
    let memory = MemoryDc(unsafe { CreateCompatibleDC(Some(screen.0)) });
    let bitmap = Bitmap(unsafe { CreateCompatibleBitmap(screen.0, area.width, area.height) });
    if memory.0.is_invalid() || bitmap.0.is_invalid() {
        return Err(refused());
    }
    let copied = unsafe {
        let before = SelectObject(memory.0, HGDIOBJ(bitmap.0.0));
        let _ = PatBlt(memory.0, 0, 0, area.width, area.height, BLACKNESS);
        let copied = BitBlt(
            memory.0,
            0,
            0,
            area.width,
            area.height,
            Some(screen.0),
            area.x,
            area.y,
            SRCCOPY | CAPTUREBLT,
        );
        SelectObject(memory.0, before);
        copied
    };
    copied.map_err(|_| refused())?;
    let mut rgba = vec![0u8; width * height * 4];
    let mut header = BITMAPINFO {
        bmiHeader: BITMAPINFOHEADER {
            biSize: size_of::<BITMAPINFOHEADER>() as u32,
            biWidth: area.width,
            biHeight: -area.height,
            biPlanes: 1,
            biBitCount: 32,
            biCompression: BI_RGB.0,
            ..Default::default()
        },
        ..Default::default()
    };
    let rows = unsafe {
        GetDIBits(
            memory.0,
            bitmap.0,
            0,
            area.height as u32,
            Some(rgba.as_mut_ptr().cast::<c_void>()),
            &mut header,
            DIB_RGB_COLORS,
        )
    };
    if rows != area.height {
        return Err(refused());
    }
    for dot in rgba.as_chunks_mut::<4>().0 {
        dot.swap(0, 2);
        dot[3] = 255;
    }
    Ok(Picture {
        width: width as u32,
        height: height as u32,
        rgba: rgba.into(),
    })
}
