pub const CREATE_NO_WINDOW: u32 = 0x0800_0000;

#[cfg(windows)]
pub use std::os::windows::process::CommandExt;

#[cfg(not(windows))]
pub trait CommandExt {
    fn creation_flags(&mut self, _flags: u32) -> &mut Self;
}

#[cfg(not(windows))]
impl CommandExt for std::process::Command {
    fn creation_flags(&mut self, _flags: u32) -> &mut Self {
        self
    }
}
