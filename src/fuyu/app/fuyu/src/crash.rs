use std::path::PathBuf;

use crate::journal;

#[cfg_attr(windows, path = "crash/win.rs")]
#[cfg_attr(target_os = "macos", path = "crash/mac.rs")]
mod os;

#[allow(dead_code)]
pub mod view;

pub const PANIC: u8 = 101;

pub fn arm(log: PathBuf) {
    std::panic::set_hook(Box::new(move |about| {
        let thread = std::thread::current();
        journal::last_words(&log, &format!("panic on {}: {about}", thread.name().unwrap_or("a thread without a name")));
        os::leave(PANIC);
    }));
    os::arm();
}

#[cfg(test)]
#[path = "crash/tests.rs"]
mod tests;
