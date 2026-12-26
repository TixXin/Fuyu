pub mod edge;
pub mod glide;
pub mod grid;
pub mod layout;
pub mod old;
pub mod plan;
pub mod size;
pub mod target;

#[cfg(test)]
mod tests;

pub const HOLD_MS: f64 = 500.0;
pub const SLOP: f64 = 4.0;
pub const UNDO_MOST: usize = 32;
