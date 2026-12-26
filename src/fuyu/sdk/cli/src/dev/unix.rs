#![allow(unsafe_code)]

use std::io;
use std::sync::atomic::Ordering;

unsafe extern "C" {
    fn signal(number: i32, handler: usize) -> usize;
}

extern "C" fn stop(_: i32) {
    super::STOP.store(true, Ordering::Relaxed);
}

pub(super) struct Guard(Vec<(i32, usize)>);

pub(super) fn install() -> io::Result<Guard> {
    let mut guard = Guard(Vec::new());
    for number in [2, 15, 1] {
        let previous = unsafe { signal(number, stop as *const () as usize) };
        if previous == usize::MAX {
            return Err(io::Error::last_os_error());
        }
        guard.0.push((number, previous));
    }
    Ok(guard)
}

impl Drop for Guard {
    fn drop(&mut self) {
        for &(number, handler) in &self.0 {
            unsafe { signal(number, handler) };
        }
    }
}
