pub mod accessibility;
pub mod apps;
pub mod permission;
pub mod windows;

#[cfg(all(test, windows))]
#[path = "../../../tests/desktop/win.rs"]
mod desktop;
