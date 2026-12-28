pub mod clipboard;
pub mod drag;
pub mod hotkey;
pub mod paste;
pub mod selection;
pub mod wheel;

#[cfg(all(test, windows))]
#[path = "../../../tests/desktop/win.rs"]
mod desktop;
