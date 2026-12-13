use base64::{engine::general_purpose, Engine as _};
use image::{codecs::jpeg::JpegEncoder, imageops::FilterType};
use plugin_base::{host_service, ServeError};
use serde::Serialize;

use super::service::{self, MediaCommand, MediaState};

const MAX_COVER_DATA_URL_BYTES: usize = 512 * 1024;
const COVER_THUMB_MAX_SIDE: u32 = 256;
const COVER_JPEG_QUALITY: u8 = 75;

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub(crate) struct MediaSessionSummary {
    id: String,
    label: String,
    playing: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub(crate) struct MediaSessions {
    active_session_id: Option<String>,
    sessions: Vec<MediaSessionSummary>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub(crate) struct NowPlaying {
    available: bool,
    playing: bool,
    audible: bool,
    title: Option<String>,
    artist: Option<String>,
    album: Option<String>,
    source_app: Option<String>,
    source_frontmost: bool,
    #[cfg_attr(test, ts(type = "number"))]
    position_ms: i64,
    #[cfg_attr(test, ts(type = "number"))]
    duration_ms: i64,
    can_seek: bool,
    can_next: bool,
    can_previous: bool,
    #[cfg_attr(test, ts(type = "number"))]
    updated_at: i64,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(test, ts(optional))]
    cover_data_url: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(test, ts(optional))]
    active_session_id: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(test, ts(optional))]
    shuffle_active: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(test, ts(optional))]
    can_shuffle: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(test, ts(optional, type = "\"off\" | \"one\" | \"all\""))]
    repeat_mode: Option<&'static str>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(test, ts(optional))]
    can_repeat: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(test, ts(optional))]
    track_id: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(test, ts(optional))]
    sessions: Option<Vec<MediaSessionSummary>>,
}

pub(super) fn repeat_mode_of(mode: &str) -> Option<&'static str> {
    match mode {
        "none" | "off" => Some("off"),
        "track" | "one" => Some("one"),
        "list" | "all" => Some("all"),
        _ => None,
    }
}

pub(super) fn cover_data_url_of(thumbnail: Option<String>, include_cover: bool) -> Option<String> {
    if !include_cover {
        return None;
    }
    let url = thumbnail?;
    if !url.starts_with("data:image/") {
        return None;
    }
    if url.len() <= MAX_COVER_DATA_URL_BYTES {
        return Some(url);
    }
    let encoded = url.split_once(";base64,").map(|(_, data)| data)?;
    let raw = general_purpose::STANDARD.decode(encoded).ok()?;
    let decoded = image::load_from_memory(&raw).ok()?;
    let resized = decoded.resize(COVER_THUMB_MAX_SIDE, COVER_THUMB_MAX_SIDE, FilterType::Triangle).to_rgb8();
    let mut out = Vec::new();
    JpegEncoder::new_with_quality(&mut out, COVER_JPEG_QUALITY).encode_image(&resized).ok()?;
    let compact = format!("data:image/jpeg;base64,{}", general_purpose::STANDARD.encode(&out));
    (compact.len() <= MAX_COVER_DATA_URL_BYTES).then_some(compact)
}

fn sessions_of(state: &MediaState) -> Vec<MediaSessionSummary> {
    state
        .sessions
        .iter()
        .map(|session| MediaSessionSummary {
            id: session.id.clone(),
            label: session.label.clone(),
            playing: session.playing,
        })
        .collect()
}

fn from_state(state: MediaState, include_cover: bool) -> NowPlaying {
    let sessions = sessions_of(&state);
    let cover_data_url = cover_data_url_of(state.thumbnail, include_cover);
    let repeat_mode = repeat_mode_of(state.repeat_mode);
    NowPlaying {
        available: state.available,
        playing: state.playback_status == "playing",
        audible: state.audio_active,
        title: state.title,
        artist: state.artist,
        album: state.album,
        source_frontmost: false,
        source_app: state.source_app,
        position_ms: state.position_ms,
        duration_ms: state.duration_ms,
        can_seek: state.can_seek,
        can_next: state.can_next,
        can_previous: state.can_previous,
        updated_at: state.updated_at,
        cover_data_url,
        active_session_id: state.active_session_id,
        shuffle_active: state.shuffle_active,
        can_shuffle: Some(state.can_shuffle),
        repeat_mode,
        can_repeat: Some(state.can_repeat),
        track_id: state.track_id,
        sessions: Some(sessions),
    }
}

fn switched_on() -> Result<(), ServeError> {
    if super::is_enabled() {
        Ok(())
    } else {
        Err(ServeError::new("inactive", "The music plugin is switched off."))
    }
}

fn session_id_of(session_id: Option<String>, method: &str) -> Result<Option<String>, ServeError> {
    match session_id {
        None => Ok(None),
        Some(value) => {
            let trimmed = value.trim();
            if trimmed.is_empty() || trimmed.len() > 256 {
                return Err(ServeError::bad_params(method, "sessionId must be a non-empty string up to 256 characters"));
            }
            Ok(Some(trimmed.to_owned()))
        }
    }
}

fn with_frontmost(state: MediaState, include_cover: bool) -> NowPlaying {
    let mut now = from_state(state, include_cover);
    now.source_frontmost = now.source_app.as_deref().is_some_and(super::source_app::is_frontmost);
    now
}

fn answer(state: Result<MediaState, String>, include_cover: bool) -> Result<NowPlaying, ServeError> {
    state.map(|item| with_frontmost(item, include_cover)).map_err(|error| ServeError::new("failed", error))
}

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
    use super::{cover_data_url_of, from_state, repeat_mode_of, session_id_of, MAX_COVER_DATA_URL_BYTES};
    use crate::media_control::state::{MediaSessionInfo, MediaState};

    #[test]
    fn repeat_mode_and_session_id_normalize_safely() {
        assert_eq!(repeat_mode_of("none"), Some("off"));
        assert_eq!(repeat_mode_of("track"), Some("one"));
        assert_eq!(repeat_mode_of("list"), Some("all"));
        assert_eq!(repeat_mode_of("unknown"), None);
        assert_eq!(session_id_of(None, "media.next").ok(), Some(None));
        assert_eq!(session_id_of(Some(" spotify ".into()), "media.next").ok(), Some(Some("spotify".into())));
        assert_eq!(session_id_of(Some("  ".into()), "media.next").err().map(|e| e.code).as_deref(), Some("bad-params"));
    }

    #[test]
    fn cover_data_url_honors_include_cover_and_size_limit() {
        let small = "data:image/png;base64,AA==".to_string();
        assert_eq!(cover_data_url_of(Some(small.clone()), true), Some(small.clone()));
        assert_eq!(cover_data_url_of(Some(small), false), None);
        assert_eq!(cover_data_url_of(Some("https://example.com/a.png".into()), true), None);
        let huge_invalid = format!("data:image/png;base64,{}", "A".repeat(MAX_COVER_DATA_URL_BYTES + 16));
        assert_eq!(cover_data_url_of(Some(huge_invalid), true), None);
    }

    #[test]
    fn now_playing_carries_rich_fields_and_registers_all_host_methods() {
        let mut state = MediaState::empty();
        state.available = true;
        state.playback_status = "playing";
        state.thumbnail = Some("data:image/jpeg;base64,AA==".into());
        state.active_session_id = Some("s1".into());
        state.shuffle_active = Some(true);
        state.can_shuffle = true;
        state.repeat_mode = "track";
        state.can_repeat = true;
        state.track_id = Some("track-9".into());
        state.sessions = vec![MediaSessionInfo { id: "s1".into(), label: "Spotify".into(), playing: true }];
        let now = from_state(state, true);
        let json = serde_json::to_value(&now).expect("json");
        assert_eq!(json["coverDataUrl"], "data:image/jpeg;base64,AA==");
        assert_eq!(json["activeSessionId"], "s1");
        assert_eq!(json["shuffleActive"], true);
        assert_eq!(json["canShuffle"], true);
        assert_eq!(json["repeatMode"], "one");
        assert_eq!(json["canRepeat"], true);
        assert_eq!(json["trackId"], "track-9");
        assert_eq!(json["sessions"][0]["id"], "s1");

        let serve = plugin_base::Serve::registered().unwrap_or_default();
        let names = serve.names();
        for method in ["media.nowPlaying", "media.sessions", "media.playPause", "media.next", "media.previous", "media.seek"] {
            assert!(names.contains(&method), "{method} is not registered");
        }
    }
}
