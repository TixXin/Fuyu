#[cfg(windows)]
mod audio;
#[cfg(windows)]
mod audio_source;
pub mod commands;
pub mod delivery;
pub mod early_stop;
pub mod format;
pub mod gif;
pub mod mixer;
pub mod pacing;
#[cfg_attr(target_os = "macos", path = "session_macos.rs")]
pub mod session;
pub mod state;
pub mod stereo;
#[cfg(test)]
mod tests;
pub mod timeline;
#[cfg_attr(target_os = "macos", path = "trim_macos.rs")]
mod trim;

use fuyu_base::user_error::UserError;

pub fn failed(error: impl std::fmt::Display) -> UserError {
    UserError::new("recording.failed", "The recording failed.").detail(error)
}
