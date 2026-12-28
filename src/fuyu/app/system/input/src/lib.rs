pub mod clipboard;
pub mod drag;
pub mod hotkey;
pub mod keyboard;
pub mod paste;
pub mod pointer;
pub mod selection;
pub mod wheel;

#[cfg(all(test, windows))]
#[path = "../../../tests/desktop/win.rs"]
mod desktop;
