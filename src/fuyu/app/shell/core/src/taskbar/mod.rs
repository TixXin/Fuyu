mod bar;
mod room;
mod strip;

pub use bar::{Bar, Edge, Part};
pub use room::{Span, arrange, free, gap, tray_start};
pub use strip::{
    LEAVES_AFTER_MS, LOOK_AGAIN_MS, SLOT_WIDTH_RANGE, Seat, State, TaskbarSettings, Want, seat,
};

#[cfg(test)]
mod tests;
