mod service;

#[cfg(windows)]
mod win;
#[cfg(windows)]
pub use win::{is_held_over, start};

#[cfg(target_os = "macos")]
mod mac;
#[cfg(target_os = "macos")]
pub use mac::{is_held_over, start};

use std::path::PathBuf;

use app_system_base::{Error, Result};

pub use service::{Carry, DragService};

pub type Done = Box<dyn FnOnce(bool)>;

pub fn there(files: Vec<String>) -> Result<Vec<PathBuf>> {
    if files.is_empty() {
        return Err(Error::invalid("there is no file to drag"));
    }
    let files: Vec<_> = files.into_iter().map(PathBuf::from).collect();
    if files.iter().any(|file| !file.is_absolute() || file.metadata().is_err()) {
        return Err(Error::invalid("every file to drag needs a full path and has to exist"));
    }
    Ok(files)
}

#[cfg(test)]
mod tests;
