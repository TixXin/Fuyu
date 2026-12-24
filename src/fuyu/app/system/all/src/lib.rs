mod blob;
mod clipboard;
mod data;
mod desktop;
mod fs;
mod input;
mod integration;
mod machine;
mod net;
mod paste;
mod relay;
mod screen;
mod secrets;
mod sound;
mod timer;
mod trace;

pub use app_system_input::hotkey::{OnShortcut, Shortcut, Shortcuts, Unheld};
pub use app_system_input::paste::Leave;
pub use app_system_relay::{Relay, Setup as RelaySetup};
pub use app_system_sound::audio::Audio;
pub use blob::blob;
pub use clipboard::clipboard;
pub use data::data;
pub use app_system_desktop::windows::Covering;
pub use desktop::{desktop, desktop_with};
pub use fs::fs;
pub use input::{input, shortcuts};
pub use integration::integration;
pub use machine::machine;
pub use net::net;
pub use paste::paste;
pub use relay::relay;
pub use screen::{screen, screen_keeping};
pub use secrets::secrets;
pub use sound::sound;
pub use timer::timer;

#[cfg(test)]
mod base_tests;
#[cfg(test)]
mod tests;
