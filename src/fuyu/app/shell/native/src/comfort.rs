#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Comfort {
    pub less_motion: bool,
    pub less_see_through: bool,
    pub more_contrast: bool,
    pub accent: Option<u32>,
}
