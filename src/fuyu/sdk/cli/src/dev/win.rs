#![allow(unsafe_code)]

use std::io;
use std::sync::atomic::Ordering;

#[link(name = "kernel32")]
unsafe extern "system" {
    fn SetConsoleCtrlHandler(handler: extern "system" fn(u32) -> i32, add: i32) -> i32;
}

extern "system" fn stop(event: u32) -> i32 {
    if event > 1 {
        return 0;
    }
    super::STOP.store(true, Ordering::Relaxed);
    1
}

pub(super) struct Guard;

pub(super) fn install() -> io::Result<Guard> {
    if unsafe { SetConsoleCtrlHandler(stop, 1) } == 0 {
        return Err(io::Error::last_os_error());
    }
    Ok(Guard)
}

impl Drop for Guard {
    fn drop(&mut self) {
        unsafe { SetConsoleCtrlHandler(stop, 0) };
    }
}
