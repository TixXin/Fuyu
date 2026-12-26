pub mod arrange;
pub mod cards;
pub mod edit;
pub mod fit;
pub mod frame;
pub mod ground;
pub mod old;
pub mod plan;
pub mod resize;
pub mod settings;

#[cfg(test)]
mod tests;

pub const STEP: f64 = 16.0;
pub const MARGIN: f64 = 16.0;
pub const GAP: f64 = 16.0;
pub const NEAR: f64 = 8.0;
pub const INSET: f64 = 32.0;
pub const NARROWEST: f64 = 128.0;
pub const WIDEST: f64 = 960.0;
pub const SHORTEST: f64 = 96.0;
pub const TALLEST: f64 = 720.0;
pub const SLOP: f64 = 4.0;
pub const MOST: usize = 48;
pub const COVERED: f64 = 0.92;
