use std::{ffi::c_void, marker::PhantomData, mem::size_of, thread, time::Duration};

use app_system_base::{Error, Result};
use image::RgbaImage;
use windows::{
    Win32::{
        Foundation::{LPARAM, SIZE, WPARAM},
        Graphics::Gdi::{
            BI_RGB, BITMAP, BITMAPINFO, BITMAPINFOHEADER, CreateCompatibleDC, DIB_RGB_COLORS,
            DeleteDC, DeleteObject, GetDIBits, GetObjectW, HBITMAP, HGDIOBJ,
        },
        System::{
            Com::{
                COINIT_APARTMENTTHREADED, COINIT_DISABLE_OLE1DDE, CoInitializeEx, CoUninitialize,
            },
            Threading::GetCurrentThreadId,
        },
        UI::{
            Shell::{IShellItemImageFactory, SHCreateItemFromParsingName, SIIGBF_ICONONLY},
            WindowsAndMessaging::{
                DispatchMessageW, GetMessageW, MSG, PM_NOREMOVE, PM_REMOVE, PeekMessageW,
                PostThreadMessageW, TranslateMessage, WM_APP,
            },
        },
    },
    core::{HRESULT, PCWSTR},
};

const E_PENDING: HRESULT = HRESULT(0x8000_000A_u32 as i32);
const PENDING_TRIES: u32 = 200;
const PENDING_WAIT: Duration = Duration::from_millis(10);

pub(crate) struct Apartment(bool, PhantomData<*const ()>);

impl Apartment {
    fn enter() -> Self {
        let entered =
            unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED | COINIT_DISABLE_OLE1DDE) };
        Self(entered.is_ok(), PhantomData)
    }
}

impl Drop for Apartment {
    fn drop(&mut self) {
        if self.0 {
            unsafe { CoUninitialize() };
        }
    }
}

pub(crate) struct Bell(u32);

impl Bell {
    pub(crate) fn ring(&self) {
        let _ = unsafe { PostThreadMessageW(self.0, WM_APP, WPARAM(0), LPARAM(0)) };
    }
}

pub(crate) fn settle() -> (Apartment, Bell) {
    let mut message = MSG::default();
    let _ = unsafe { PeekMessageW(&mut message, None, WM_APP, WM_APP, PM_NOREMOVE) };
    (Apartment::enter(), Bell(unsafe { GetCurrentThreadId() }))
}

pub(crate) fn sleep() {
    let mut message = MSG::default();
    while unsafe { GetMessageW(&mut message, None, 0, 0) }.0 > 0 {
        if message.hwnd.is_invalid() && message.message == WM_APP {
            return;
        }
        dispatch(&message);
    }
}

fn dispatch(message: &MSG) {
    let _ = unsafe { TranslateMessage(message) };
    unsafe { DispatchMessageW(message) };
}

fn when_ready(item: &IShellItemImageFactory, size: SIZE) -> windows::core::Result<HBITMAP> {
    let mut tries = 0;
    loop {
        let got = unsafe { item.GetImage(size, SIIGBF_ICONONLY) };
        let pending = matches!(&got, Err(error) if error.code() == E_PENDING);
        if !pending || tries == PENDING_TRIES {
            return got;
        }
        tries += 1;
        let mut message = MSG::default();
        while unsafe { PeekMessageW(&mut message, None, 0, 0, PM_REMOVE) }.as_bool() {
            dispatch(&message);
        }
        thread::sleep(PENDING_WAIT);
    }
}

struct Bitmap(HBITMAP);

impl Drop for Bitmap {
    fn drop(&mut self) {
        let _ = unsafe { DeleteObject(HGDIOBJ(self.0.0)) };
    }
}

pub(crate) fn of(name: &str, side: u32) -> Result<RgbaImage> {
    let wide: Vec<u16> = name.replace('/', r"\").encode_utf16().chain([0]).collect();
    let item: IShellItemImageFactory =
        unsafe { SHCreateItemFromParsingName(PCWSTR(wide.as_ptr()), None) }
            .map_err(|error| Error::not_found(format!("{name}: {}", error.message())))?;
    let size = SIZE {
        cx: side as i32,
        cy: side as i32,
    };
    let bitmap = when_ready(&item, size)
        .map(Bitmap)
        .map_err(|error| Error::failed(format!("{name} has no icon: {}", error.message())))?;
    pixels(&bitmap).ok_or_else(|| Error::failed(format!("the icon of {name} could not be read")))
}

fn pixels(bitmap: &Bitmap) -> Option<RgbaImage> {
    let mut found = BITMAP::default();
    let written = unsafe {
        GetObjectW(
            HGDIOBJ(bitmap.0.0),
            size_of::<BITMAP>() as i32,
            Some(&mut found as *mut BITMAP as *mut c_void),
        )
    };
    let width = u32::try_from(found.bmWidth).ok()?;
    let height = found.bmHeight.unsigned_abs();
    if written == 0 || width == 0 || height == 0 || width > 1024 || height > 1024 {
        return None;
    }
    let mut pixels = vec![0u8; width as usize * height as usize * 4];
    let mut header = BITMAPINFO {
        bmiHeader: BITMAPINFOHEADER {
            biSize: size_of::<BITMAPINFOHEADER>() as u32,
            biWidth: width as i32,
            biHeight: -(height as i32),
            biPlanes: 1,
            biBitCount: 32,
            biCompression: BI_RGB.0,
            ..Default::default()
        },
        ..Default::default()
    };
    let dc = unsafe { CreateCompatibleDC(None) };
    if dc.is_invalid() {
        return None;
    }
    let rows = unsafe {
        GetDIBits(
            dc,
            bitmap.0,
            0,
            height,
            Some(pixels.as_mut_ptr() as *mut c_void),
            &mut header,
            DIB_RGB_COLORS,
        )
    };
    let _ = unsafe { DeleteDC(dc) };
    if rows != height as i32 {
        return None;
    }
    straighten(&mut pixels);
    RgbaImage::from_raw(width, height, pixels)
}

fn straighten(bgra: &mut [u8]) {
    let pixels = bgra.as_chunks_mut::<4>().0;
    let opaque = pixels.iter().all(|pixel| pixel[3] == 0);
    for pixel in pixels {
        pixel.swap(0, 2);
        let alpha = u16::from(pixel[3]);
        if opaque {
            pixel[3] = 255;
        } else if alpha > 0 && alpha < 255 {
            for channel in &mut pixel[..3] {
                *channel = ((u16::from(*channel) * 255 + alpha / 2) / alpha).min(255) as u8;
            }
        }
    }
}
