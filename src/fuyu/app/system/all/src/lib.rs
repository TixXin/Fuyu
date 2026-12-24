mod data;
mod desktop;
mod input;
mod integration;
mod machine;
mod net;
mod screen;
mod sound;
mod timer;
mod trace;

pub use data::data;
pub use desktop::desktop;
pub use app_system_net::{Hosts, Local, Reach};
pub use app_system_input::hotkey::{OnShortcut, Shortcut, Shortcuts, Unheld};
pub use input::{input, shortcuts};
pub use integration::integration;
pub use machine::machine;
pub use net::net;
pub use screen::screen;
pub use sound::sound;
pub use timer::timer;

#[cfg(test)]
mod base_tests;
#[cfg(test)]
mod tests;
