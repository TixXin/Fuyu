use std::time::Duration;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Glide {
    pub left: f64,
    pub top: f64,
    pub right: f64,
    pub bottom: f64,
    pub length: Duration,
    pub curve: [f32; 4],
}
