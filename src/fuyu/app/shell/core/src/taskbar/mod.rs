mod bar;
mod room;
mod slots;
mod strip;

pub use bar::{Bar, Edge, Part};
pub use room::{Span, arrange, free, gap, tray_start};
pub use slots::Slots;
pub use strip::{
    LEAVES_AFTER_MS, LOOK_AGAIN_MS, SLOT_WIDTH_RANGE, Seat, State, Target, TaskbarSettings, Want,
    seat, seat_on_bar, select_bars,
};

#[cfg(test)]
mod tests;
