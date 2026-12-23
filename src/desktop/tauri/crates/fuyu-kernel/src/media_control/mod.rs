#[cfg(target_os = "macos")]
mod adapter_macos;
#[cfg(any(target_os = "macos", test))]
mod adapter_messages;
#[cfg(target_os = "macos")]
mod applescript_macos;
#[cfg(windows)]
mod audio;
#[cfg(windows)]
mod audio_fallback;
pub mod background;
pub mod cache;
pub mod commands;
#[cfg(any(debug_assertions, test))]
pub mod dev_override;
#[cfg_attr(target_os = "macos", path = "events_macos.rs")]
pub mod events;
pub mod host;
pub mod players;
#[cfg(windows)]
mod reconnect;
#[cfg_attr(target_os = "macos", path = "service_macos.rs")]
pub mod service;
#[cfg(windows)]
mod session;
pub mod source_app;
pub mod state;
pub mod timeline_clock;

use std::{
    path::{Path, PathBuf},
    sync::Arc,
};

use crate::{builtins::BuiltinRegistry, events::EventSink};

pub use players::CustomMediaPlayer;
pub use source_app::MediaSourceApp;
pub use state::{AudioLevel, MediaCommand, MediaSessionInfo, MediaState};

pub const PLUGIN_ID: &str = "music";
pub const MEDIA_SESSION_CHANGED_EVENT: &str = "media-session-changed";
pub const MEDIA_CHANGED_HOST_EVENT: &str = "media.changed";

pub fn is_enabled() -> bool {
    crate::builtins::global().is_enabled(PLUGIN_ID)
}

pub fn is_enabled_in(builtins: &BuiltinRegistry) -> bool {
    builtins.is_enabled(PLUGIN_ID)
}

pub fn init(home: Option<&Path>, resource_dir: Option<PathBuf>, events: Arc<dyn EventSink>) {
    if let Some(home) = home {
        players::init_custom_players(home);
    }
    #[cfg(target_os = "macos")]
    adapter_macos::set_resource_dir(resource_dir);
    #[cfg(not(target_os = "macos"))]
    let _ = resource_dir;
    background::register(events);
}

pub fn pause_if_playing() {
    if !is_enabled() {
        return;
    }
    if let Ok(state) = service::get_state(None) {
        if state.available && state.playback_status == "playing" {
            let _ = service::run_command(MediaCommand::PlayPause, None);
        }
    }
}

pub fn switched_on_in(builtins: &BuiltinRegistry) -> Result<(), String> {
    if is_enabled_in(builtins) {
        Ok(())
    } else {
        Err("Music is switched off in Fuyu.".to_string())
    }
}

pub fn read_media_state_in(
    builtins: &BuiltinRegistry,
    target: Option<String>,
) -> Result<MediaState, String> {
    if !is_enabled_in(builtins) {
        return Ok(MediaState::empty());
    }
    #[cfg(debug_assertions)]
    if let Some(state) = dev_override::get_state() {
        return Ok(state);
    }
    service::get_state(target)
}

pub fn read_audio_level_in(builtins: &BuiltinRegistry) -> Result<AudioLevel, String> {
    if !is_enabled_in(builtins) {
        return Ok(AudioLevel::silent());
    }
    #[cfg(debug_assertions)]
    if let Some(level) = dev_override::get_audio_level() {
        return Ok(level);
    }
    service::get_audio_level()
}

pub fn execute_media_command_in(
    builtins: &BuiltinRegistry,
    command: MediaCommand,
    target: Option<String>,
) -> Result<MediaState, String> {
    switched_on_in(builtins)?;
    #[cfg(debug_assertions)]
    if let Some(state) = dev_override::run_command(command) {
        return Ok(state);
    }
    service::run_command(command, target)
}

pub fn seek_media_in(
    builtins: &BuiltinRegistry,
    position_ms: i64,
    target: Option<String>,
) -> Result<MediaState, String> {
    switched_on_in(builtins)?;
    #[cfg(debug_assertions)]
    if let Some(state) = dev_override::seek(position_ms) {
        return Ok(state);
    }
    service::seek(position_ms, target)
}

pub fn set_media_volume_in(
    builtins: &BuiltinRegistry,
    level: f32,
) -> Result<MediaState, String> {
    switched_on_in(builtins)?;
    #[cfg(debug_assertions)]
    if let Some(state) = dev_override::set_volume(level) {
        return Ok(state);
    }
    service::set_volume(level)
}

pub fn read_source_app_in(builtins: &BuiltinRegistry, source: &str, with_icon: bool) -> MediaSourceApp {
    if !is_enabled_in(builtins) {
        return MediaSourceApp::default();
    }
    source_app::describe(source, with_icon)
}

pub fn is_source_frontmost_in(builtins: &BuiltinRegistry, source: &str) -> bool {
    if !is_enabled_in(builtins) {
        return false;
    }
    source_app::is_frontmost(source.trim())
}
