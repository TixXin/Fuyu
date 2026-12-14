use plugin_base::{host_service, ServeError};

pub(crate) use fuyu_kernel::media_control::host::{MediaSessions, NowPlaying};
use fuyu_kernel::media_control::host::{answer, session_id_of, sessions_of, switched_on};

use super::service::{self, MediaCommand};

fn command(command: MediaCommand, session_id: Option<String>, method: &str) -> Result<NowPlaying, ServeError> {
    let target = session_id_of(session_id, method)?;
    switched_on()?;
    answer(service::run_command(command, target), false)
}

#[host_service("media.nowPlaying")]
fn now_playing_for_host(session_id: Option<String>, include_cover: Option<bool>) -> Result<NowPlaying, ServeError> {
    let target = session_id_of(session_id, "media.nowPlaying")?;
    switched_on()?;
    answer(service::get_state(target), include_cover.unwrap_or(true))
}

#[host_service("media.sessions")]
fn sessions_for_host() -> Result<MediaSessions, ServeError> {
    switched_on()?;
    let state = service::get_state(None).map_err(|error| ServeError::new("failed", error))?;
    Ok(MediaSessions {
        active_session_id: state.active_session_id.clone(),
        sessions: sessions_of(&state),
    })
}

#[host_service("media.playPause")]
fn play_pause_for_host(session_id: Option<String>) -> Result<NowPlaying, ServeError> {
    command(MediaCommand::PlayPause, session_id, "media.playPause")
}

#[host_service("media.next")]
fn next_for_host(session_id: Option<String>) -> Result<NowPlaying, ServeError> {
    command(MediaCommand::Next, session_id, "media.next")
}

#[host_service("media.previous")]
fn previous_for_host(session_id: Option<String>) -> Result<NowPlaying, ServeError> {
    command(MediaCommand::Previous, session_id, "media.previous")
}

#[host_service("media.seek")]
fn seek_for_host(position_ms: i64, session_id: Option<String>) -> Result<NowPlaying, ServeError> {
    if position_ms < 0 {
        return Err(ServeError::bad_params("media.seek", "positionMs must be a whole number of milliseconds from 0"));
    }
    let target = session_id_of(session_id, "media.seek")?;
    switched_on()?;
    answer(service::seek(position_ms, target), false)
}

#[cfg(test)]
mod tests {
    #[test]
    fn registers_all_media_host_methods() {
        let serve = plugin_base::Serve::registered().unwrap_or_default();
        let names = serve.names();
        for method in ["media.nowPlaying", "media.sessions", "media.playPause", "media.next", "media.previous", "media.seek"] {
            assert!(names.contains(&method), "{method} is not registered");
        }
    }
}
