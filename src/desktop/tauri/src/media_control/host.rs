use plugin_base::{host_service, ServeError};

use fuyu_kernel::{
    builtins,
    media_control::{
        host::{command_in, now_playing_in, seek_in, sessions_in, MediaSessions, NowPlaying},
        MediaCommand,
    },
};

#[host_service("media.nowPlaying")]
fn now_playing_for_host(
    session_id: Option<String>,
    include_cover: Option<bool>,
) -> Result<NowPlaying, ServeError> {
    now_playing_in(builtins::global(), session_id, include_cover)
}

#[host_service("media.sessions")]
fn sessions_for_host() -> Result<MediaSessions, ServeError> {
    sessions_in(builtins::global())
}

#[host_service("media.playPause")]
fn play_pause_for_host(session_id: Option<String>) -> Result<NowPlaying, ServeError> {
    command_in(builtins::global(), MediaCommand::PlayPause, session_id, "media.playPause")
}

#[host_service("media.next")]
fn next_for_host(session_id: Option<String>) -> Result<NowPlaying, ServeError> {
    command_in(builtins::global(), MediaCommand::Next, session_id, "media.next")
}

#[host_service("media.previous")]
fn previous_for_host(session_id: Option<String>) -> Result<NowPlaying, ServeError> {
    command_in(builtins::global(), MediaCommand::Previous, session_id, "media.previous")
}

#[host_service("media.seek")]
fn seek_for_host(position_ms: i64, session_id: Option<String>) -> Result<NowPlaying, ServeError> {
    seek_in(builtins::global(), position_ms, session_id)
}

#[cfg(test)]
mod tests {
    #[test]
    fn registers_all_media_host_methods() {
        let serve = plugin_base::Serve::registered().unwrap_or_default();
        let names = serve.names();
        for method in [
            "media.nowPlaying",
            "media.sessions",
            "media.playPause",
            "media.next",
            "media.previous",
            "media.seek",
        ] {
            assert!(names.contains(&method), "{method} is not registered");
        }
    }
}
