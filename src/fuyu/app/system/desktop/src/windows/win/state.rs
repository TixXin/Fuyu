use std::{thread, time::Duration};

use app_system_base::{Error, Result};
use fuyu_system_desktop::windows::WindowState;
use windows::Win32::{
    Foundation::HWND,
    UI::WindowsAndMessaging::{
        GWL_STYLE, GetWindowLongPtrW, IsIconic, IsWindow, IsWindowVisible, IsZoomed,
        SHOW_WINDOW_CMD, SW_MAXIMIZE, SW_MINIMIZE, ShowWindow, WS_MAXIMIZEBOX, WS_MINIMIZEBOX,
    },
};

use super::place::{reachable, restore};

const TRIES: usize = 20;
const SETTLE: Duration = Duration::from_millis(15);

pub(super) fn set_state(window: HWND, state: WindowState) -> Result<()> {
    reachable(window)?;
    if !unsafe { IsWindowVisible(window) }.as_bool() {
        return Err(Error::failed("the program does not show that window"));
    }
    let minimized = || unsafe { IsIconic(window) }.as_bool();
    match state {
        WindowState::Restored => restore(window),
        WindowState::Minimized => show(window, SW_MINIMIZE, WS_MINIMIZEBOX.0, minimized),
        WindowState::Maximized => show(window, SW_MAXIMIZE, WS_MAXIMIZEBOX.0, || {
            !minimized() && unsafe { IsZoomed(window) }.as_bool()
        }),
        _ => Err(Error::unsupported("Windows cannot do that to a window")),
    }
}

fn show(window: HWND, how: SHOW_WINDOW_CMD, button: u32, done: impl Fn() -> bool) -> Result<()> {
    if done() {
        return Ok(());
    }
    if unsafe { GetWindowLongPtrW(window, GWL_STYLE) } as u32 & button == 0 {
        return Err(Error::failed("the window has no button for that"));
    }
    let _ = unsafe { ShowWindow(window, how) };
    for _ in 0..TRIES {
        if done() {
            return Ok(());
        }
        thread::sleep(SETTLE);
    }
    if unsafe { IsWindow(Some(window)) }.as_bool() {
        Err(Error::failed("the program did not change its window"))
    } else {
        Err(Error::gone("the window closed"))
    }
}
