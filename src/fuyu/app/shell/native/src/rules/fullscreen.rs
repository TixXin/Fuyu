#[cfg(any(target_os = "macos", test))]
pub(crate) mod mac;
#[cfg(any(windows, test))]
pub(crate) mod windows;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Fullscreen {
    pub somewhere: bool,
    pub here: bool,
}
