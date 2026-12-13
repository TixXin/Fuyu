use serde::Serialize;
use std::time::{SystemTime, UNIX_EPOCH};

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct MediaSessionInfo {
    pub id: String,
    pub label: String,
    pub playing: bool,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct MediaState {
    pub available: bool,
    pub audio_active: bool,
    pub audio_peak: f32,
    pub playback_status: &'static str,
    pub title: Option<String>,
    pub artist: Option<String>,
    pub album: Option<String>,
    pub thumbnail: Option<String>,
    pub track_id: Option<String>,
    pub position_ms: i64,
    pub duration_ms: i64,
    pub can_seek: bool,
    pub can_next: bool,
    pub can_previous: bool,
    pub shuffle_active: Option<bool>,
    pub can_shuffle: bool,
    pub repeat_mode: &'static str,
    pub can_repeat: bool,
    pub volume: f32,
    pub source_app: Option<String>,
    pub active_session_id: Option<String>,
    pub sessions: Vec<MediaSessionInfo>,
    pub updated_at: i64,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AudioLevel {
    pub active: bool,
    pub peak: f32,
    pub updated_at: i64,
}

#[derive(Clone, Copy)]
pub enum MediaCommand {
    PlayPause,
    Next,
    Previous,
    ToggleShuffle,
    CycleRepeat,
}

impl MediaState {
    pub fn empty() -> Self {
        MediaState {
            available: false,
            audio_active: false,
            audio_peak: 0.0,
            playback_status: "unavailable",
            title: None,
            artist: None,
            album: None,
            thumbnail: None,
            track_id: None,
            position_ms: 0,
            duration_ms: 0,
            can_seek: false,
            can_next: false,
            can_previous: false,
            shuffle_active: None,
            can_shuffle: false,
            repeat_mode: "unknown",
            can_repeat: false,
            volume: -1.0,
            source_app: None,
            active_session_id: None,
            sessions: Vec::new(),
            updated_at: current_unix_millis(),
        }
    }
}

impl AudioLevel {
    pub fn silent() -> Self {
        AudioLevel { active: false, peak: 0.0, updated_at: current_unix_millis() }
    }
}

pub fn current_unix_millis() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|duration| duration.as_millis() as i64)
        .unwrap_or_default()
}
