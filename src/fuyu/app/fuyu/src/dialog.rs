pub mod files;

#[cfg_attr(windows, path = "dialog/win.rs")]
#[cfg_attr(target_os = "macos", path = "dialog/mac.rs")]
mod os;

pub use os::{ask, retry, tell};
