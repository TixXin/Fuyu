use std::ffi::c_void;

use app_system_base::{Error, OsResultExt, Result};
use fuyu_system_capture::screen::Rect;
use windows::{
    Win32::{
        Foundation::{HWND, LPARAM, RECT},
        Graphics::Dwm::{DWMWA_CLOAKED, DWMWA_EXTENDED_FRAME_BOUNDS, DwmGetWindowAttribute},
        UI::WindowsAndMessaging::{
            EnumWindows, GetWindowDisplayAffinity, GetWindowRect, IsIconic, IsWindow,
            IsWindowVisible, WDA_EXCLUDEFROMCAPTURE, WDA_NONE,
        },
    },
    core::BOOL,
};

use crate::screen::gdi::Physical;

pub fn id(window: HWND) -> String {
    (window.0 as usize).to_string()
}

pub fn parse(text: &str) -> Result<HWND> {
    let number: usize = text
        .parse()
        .map_err(|_| Error::invalid("not a window id"))?;
    let window = HWND(number as *mut c_void);
    if number == 0 || !unsafe { IsWindow(Some(window)) }.as_bool() {
        return Err(Error::gone("the window is closed"));
    }
    Ok(window)
}

pub fn outer(window: HWND) -> Option<RECT> {
    let mut found = RECT::default();
    unsafe { GetWindowRect(window, &mut found) }.ok()?;
    Some(found)
}

pub fn frame(window: HWND) -> Option<RECT> {
    let mut found = RECT::default();
    let size = size_of::<RECT>() as u32;
    unsafe {
        DwmGetWindowAttribute(
            window,
            DWMWA_EXTENDED_FRAME_BOUNDS,
            (&raw mut found).cast(),
            size,
        )
    }
    .ok()
    .map(|()| found)
    .or_else(|| outer(window))
}

pub fn rect(found: RECT) -> Option<Rect> {
    let width = found.right.checked_sub(found.left)?;
    let height = found.bottom.checked_sub(found.top)?;
    (width > 0 && height > 0).then_some(Rect::new(found.left, found.top, width, height))
}

pub fn minimized(window: HWND) -> bool {
    unsafe { IsIconic(window) }.as_bool()
}

fn cloaked(window: HWND) -> bool {
    let mut value = 0u32;
    let size = size_of::<u32>() as u32;
    unsafe { DwmGetWindowAttribute(window, DWMWA_CLOAKED, (&raw mut value).cast(), size) }.is_ok()
        && value != 0
}

pub fn barred(window: HWND) -> bool {
    let mut affinity = 0u32;
    unsafe { GetWindowDisplayAffinity(window, &mut affinity) }.is_ok() && affinity != WDA_NONE.0
}

fn left_out(window: HWND) -> bool {
    let mut affinity = 0u32;
    unsafe { GetWindowDisplayAffinity(window, &mut affinity) }.is_ok()
        && affinity == WDA_EXCLUDEFROMCAPTURE.0
}

unsafe extern "system" fn collect(window: HWND, data: LPARAM) -> BOOL {
    let list = unsafe { &mut *(data.0 as *mut Vec<HWND>) };
    list.push(window);
    BOOL(1)
}

pub fn list() -> Result<Vec<(String, Rect)>> {
    let _physical = Physical::enter();
    let mut windows: Vec<HWND> = Vec::new();
    unsafe { EnumWindows(Some(collect), LPARAM(&raw mut windows as isize)) }.os()?;
    let shown = windows.into_iter().filter(|&window| {
        unsafe { IsWindowVisible(window) }.as_bool()
            && !minimized(window)
            && !cloaked(window)
            && !left_out(window)
    });
    Ok(shown
        .filter_map(|window| Some((id(window), rect(frame(window)?)?)))
        .collect())
}
