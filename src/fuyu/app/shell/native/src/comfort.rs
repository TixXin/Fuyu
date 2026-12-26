#[cfg(windows)]
mod win;
#[cfg(windows)]
pub use win::low_power;

#[cfg(target_os = "macos")]
mod mac;
#[cfg(target_os = "macos")]
pub use mac::low_power;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Comfort {
    pub less_motion: bool,
    pub less_see_through: bool,
    pub more_contrast: bool,
    pub accent: Option<u32>,
}
