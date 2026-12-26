mod line;
#[cfg(target_os = "macos")]
mod mac;
#[cfg(windows)]
mod win;

#[cfg(not(windows))]
mod park;

pub(crate) use line::Line;
#[cfg(target_os = "macos")]
pub(crate) use mac::of;
#[cfg(not(windows))]
use park::{Bell, settle, sleep};
#[cfg(windows)]
pub(crate) use win::of;
#[cfg(windows)]
use win::{Bell, settle, sleep};

#[cfg(not(any(windows, target_os = "macos")))]
pub(crate) fn of(_: &str, _: u32) -> app_system_base::Result<image::RgbaImage> {
    Err(app_system_base::Error::unsupported(
        "this system has no icons to give",
    ))
}
