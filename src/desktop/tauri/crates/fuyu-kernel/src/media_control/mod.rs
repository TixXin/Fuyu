pub mod cache;
#[cfg(any(debug_assertions, test))]
pub mod dev_override;
pub mod host;
pub mod players;
pub mod source_app;
pub mod state;
pub mod timeline_clock;

pub const PLUGIN_ID: &str = "music";
pub const MEDIA_SESSION_CHANGED_EVENT: &str = "media-session-changed";
pub const MEDIA_CHANGED_HOST_EVENT: &str = "media.changed";

pub fn is_enabled() -> bool {
    crate::builtins::global().is_enabled(PLUGIN_ID)
}
