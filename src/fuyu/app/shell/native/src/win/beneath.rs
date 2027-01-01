use windows::Win32::{
    Foundation::{HWND, RECT},
    Graphics::Dwm::{DWMWA_EXTENDED_FRAME_BOUNDS, DwmGetWindowAttribute},
    UI::WindowsAndMessaging::*,
};

use super::order;
use crate::screen::Pixels;

fn handle(id: u64) -> HWND {
    HWND(id as usize as *mut _)
}

#[must_use]
pub fn window_at(id: u64) -> Option<Pixels> {
    let window = handle(id);
    let shown = unsafe { IsWindow(Some(window)).as_bool() && IsWindowVisible(window).as_bool() && !IsIconic(window).as_bool() };
    if !shown || order::is_cloaked(window) {
        return None;
    }
    let mut area = RECT::default();
    let read = unsafe { DwmGetWindowAttribute(window, DWMWA_EXTENDED_FRAME_BOUNDS, (&raw mut area).cast(), size_of::<RECT>() as u32) };
    if read.is_ok() { Some(area.into()) } else { order::frame(window) }
}

pub(super) fn sit_over(window: HWND, id: u64) {
    let before = unsafe { GetWindow(handle(id), GW_HWNDPREV) }.ok().filter(|found| !found.is_invalid());
    if before == Some(window) {
        return;
    }
    let after = before.filter(|before| !order::is_topmost(*before) || order::is_topmost(handle(id))).unwrap_or(HWND_TOP);
    let put = |after: HWND| drop(unsafe { SetWindowPos(window, Some(after), 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE) });
    put(after);
    if after == HWND_TOP && unsafe { GetWindow(window, GW_HWNDNEXT) }.ok() != Some(handle(id)) {
        put(HWND_TOPMOST);
        put(HWND_NOTOPMOST);
    }
}
