use std::{thread, time::Duration};

use windows::Win32::{
    Foundation::{LPARAM, WPARAM},
    System::{Power::SetSuspendState, Shutdown::LockWorkStation},
    UI::WindowsAndMessaging::{PostMessageW, HWND_BROADCAST, SC_MONITORPOWER, WM_SYSCOMMAND},
};

const SLEEP_DELAY: Duration = Duration::from_millis(500);
const MONITOR_OFF: isize = 2;

pub(crate) fn lock_screen() -> Result<(), String> {
    unsafe { LockWorkStation() }.map_err(|error| format!("Windows could not lock the screen: {error}"))
}

pub(crate) fn sleep() -> Result<(), String> {
    thread::spawn(|| {
        thread::sleep(SLEEP_DELAY);
        let _ = unsafe { SetSuspendState(false, false, false) };
    });
    Ok(())
}

pub(crate) fn display_off() -> Result<(), String> {
    unsafe { PostMessageW(Some(HWND_BROADCAST), WM_SYSCOMMAND, WPARAM(SC_MONITORPOWER as usize), LPARAM(MONITOR_OFF)) }
        .map_err(|error| format!("Windows could not turn the screens off: {error}"))
}
