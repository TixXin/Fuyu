use super::front::FrontApp;

#[cfg(any(target_os = "macos", test))]
pub(crate) mod mac;
#[cfg(any(windows, test))]
pub(crate) mod windows;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Fullscreen {
    pub somewhere: bool,
    pub here: bool,
}

#[derive(Debug, Default, PartialEq, Eq)]
pub struct SceneSample {
    pub fullscreen: Fullscreen,
    pub front: Option<FrontApp>,
    pub front_full: Option<bool>,
}
