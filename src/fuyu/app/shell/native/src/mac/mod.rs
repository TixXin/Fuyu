mod comfort;
mod dock;
mod front;
mod fullscreen;
mod glass;
mod panel;
mod screens;
mod signals;
mod space;

pub use comfort::comfort;
pub use dock::{in_dock, to_front};
pub use front::front;
pub use fullscreen::covered;
pub use panel::Panel;
pub use screens::{cursor, front_spot, left_button_down, screens, shift_down};
pub use signals::Signals;

#[must_use]
pub fn taskbars() -> Vec<crate::Taskbar> {
    Vec::new()
}
