use serde::Serialize;
use std::{
    sync::{Mutex, PoisonError},
    time::Instant,
};
use tauri::{AppHandle, Emitter};

use super::events::MEDIA_SESSION_CHANGED_EVENT;
use super::state::{current_unix_millis, AudioLevel, MediaCommand, MediaSessionInfo, MediaState};

pub(crate) const LAB_SESSION_ID: &str = "island-lab";
pub(crate) const LAB_SOURCE_APP: &str = "island-lab";
const MEDIA_CHANGED_HOST_EVENT: &str = "media.changed";

#[derive(Debug, Clone)]
pub(crate) struct DevMediaInput {
    pub title: String,
    pub artist: Option<String>,
    pub album: Option<String>,
    pub thumbnail: Option<String>,
    pub track_id: Option<String>,
    pub playing: bool,
    pub position_ms: i64,
    pub duration_ms: i64,
    pub volume: f32,
    pub audio_peak: f32,
    pub source_app: String,
    pub source_label: String,
    pub shuffle_active: Option<bool>,
    pub repeat_mode: &'static str,
}

#[derive(Debug, Clone)]
struct DevMedia {
    input: DevMediaInput,
    anchored_at: Instant,
}

#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
struct SessionChange {
    kind: &'static str,
    at: i64,
    session_id: Option<String>,
}

static OVERRIDE: Mutex<Option<DevMedia>> = Mutex::new(None);

impl DevMedia {
    fn current_position_at(&self, now: Instant) -> i64 {
        let limit = self.input.duration_ms.max(0);
        if !self.input.playing {
            return self.input.position_ms.clamp(0, limit);
        }
        let elapsed = i64::try_from(now.saturating_duration_since(self.anchored_at).as_millis()).unwrap_or(i64::MAX);
        self.input.position_ms.saturating_add(elapsed).clamp(0, limit)
    }

    fn snapshot_at(&self, now: Instant) -> MediaState {
        let position_ms = self.current_position_at(now);
        let playing = self.input.playing && (self.input.duration_ms <= 0 || position_ms < self.input.duration_ms);
        let peak = if playing { self.input.audio_peak.clamp(0.0, 1.0) } else { 0.0 };
        MediaState {
            available: true,
            audio_active: playing,
            audio_peak: peak,
            playback_status: if playing { "playing" } else { "paused" },
            title: Some(self.input.title.clone()),
            artist: self.input.artist.clone(),
            album: self.input.album.clone(),
            thumbnail: self.input.thumbnail.clone(),
            track_id: self.input.track_id.clone(),
            position_ms,
            duration_ms: self.input.duration_ms.max(0),
            can_seek: self.input.duration_ms > 0,
            can_next: true,
            can_previous: true,
            shuffle_active: self.input.shuffle_active,
            can_shuffle: true,
            repeat_mode: self.input.repeat_mode,
            can_repeat: true,
            volume: self.input.volume.clamp(0.0, 1.0),
            source_app: Some(self.input.source_app.clone()),
            active_session_id: Some(LAB_SESSION_ID.to_string()),
            sessions: vec![MediaSessionInfo {
                id: LAB_SESSION_ID.to_string(),
                label: self.input.source_label.clone(),
                playing,
            }],
            updated_at: current_unix_millis(),
        }
    }

    fn audio_level_at(&self, now: Instant) -> AudioLevel {
        let position_ms = self.current_position_at(now);
        let playing = self.input.playing && (self.input.duration_ms <= 0 || position_ms < self.input.duration_ms);
        AudioLevel {
            active: playing,
            peak: if playing { self.input.audio_peak.clamp(0.0, 1.0) } else { 0.0 },
            updated_at: current_unix_millis(),
        }
    }

    fn apply_command(&mut self, command: MediaCommand, now: Instant) {
        let current = self.current_position_at(now);
        match command {
            MediaCommand::PlayPause => {
                self.input.position_ms = current;
                self.input.playing = !self.input.playing;
                self.anchored_at = now;
            }
            MediaCommand::Next => {
                self.input.position_ms = 0;
                self.input.playing = true;
                self.anchored_at = now;
            }
            MediaCommand::Previous => {
                self.input.position_ms = 0;
                self.anchored_at = now;
            }
            MediaCommand::ToggleShuffle => {
                self.input.shuffle_active = Some(!self.input.shuffle_active.unwrap_or(false));
            }
            MediaCommand::CycleRepeat => {
                self.input.repeat_mode = match self.input.repeat_mode {
                    "none" => "list",
                    "list" => "track",
                    _ => "none",
                };
            }
        }
    }

    fn seek(&mut self, position_ms: i64, now: Instant) {
        self.input.position_ms = position_ms.clamp(0, self.input.duration_ms.max(0));
        self.anchored_at = now;
    }

    fn set_volume(&mut self, level: f32) {
        self.input.volume = level.clamp(0.0, 1.0);
    }
}

pub(crate) fn set(input: Option<DevMediaInput>) {
    *OVERRIDE.lock().unwrap_or_else(PoisonError::into_inner) = input.map(|mut input| {
        input.duration_ms = input.duration_ms.max(0);
        input.position_ms = input.position_ms.clamp(0, input.duration_ms);
        input.volume = input.volume.clamp(0.0, 1.0);
        input.audio_peak = input.audio_peak.clamp(0.0, 1.0);
        DevMedia { input, anchored_at: Instant::now() }
    });
}

pub(crate) fn emit_change(app: &AppHandle, kind: &'static str) {
    let change = SessionChange { kind, at: current_unix_millis(), session_id: None };
    if let Ok(data) = serde_json::to_value(&change) {
        crate::plugin_kernel::emit_to_host(MEDIA_CHANGED_HOST_EVENT, data);
    }
    let _ = app.emit(MEDIA_SESSION_CHANGED_EVENT, change);
}

pub(super) fn get_state() -> Option<MediaState> {
    let guard = OVERRIDE.lock().unwrap_or_else(PoisonError::into_inner);
    guard.as_ref().map(|media| media.snapshot_at(Instant::now()))
}

pub(super) fn get_audio_level() -> Option<AudioLevel> {
    let guard = OVERRIDE.lock().unwrap_or_else(PoisonError::into_inner);
    guard.as_ref().map(|media| media.audio_level_at(Instant::now()))
}

pub(super) fn run_command(command: MediaCommand) -> Option<MediaState> {
    let mut guard = OVERRIDE.lock().unwrap_or_else(PoisonError::into_inner);
    let media = guard.as_mut()?;
    let now = Instant::now();
    media.apply_command(command, now);
    Some(media.snapshot_at(now))
}

pub(super) fn seek(position_ms: i64) -> Option<MediaState> {
    let mut guard = OVERRIDE.lock().unwrap_or_else(PoisonError::into_inner);
    let media = guard.as_mut()?;
    let now = Instant::now();
    media.seek(position_ms, now);
    Some(media.snapshot_at(now))
}

pub(super) fn set_volume(level: f32) -> Option<MediaState> {
    let mut guard = OVERRIDE.lock().unwrap_or_else(PoisonError::into_inner);
    let media = guard.as_mut()?;
    media.set_volume(level);
    Some(media.snapshot_at(Instant::now()))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;

    fn sample(playing: bool) -> DevMediaInput {
        DevMediaInput {
            title: "安和桥".into(),
            artist: Some("宋冬野".into()),
            album: Some("安和桥北".into()),
            thumbnail: None,
            track_id: Some("lab-1".into()),
            playing,
            position_ms: 10_000,
            duration_ms: 60_000,
            volume: 0.7,
            audio_peak: 0.5,
            source_app: LAB_SOURCE_APP.into(),
            source_label: "实验台音乐".into(),
            shuffle_active: Some(false),
            repeat_mode: "none",
        }
    }

    #[test]
    fn simulated_media_advances_while_playing_and_handles_commands() {
        let start = Instant::now();
        let mut media = DevMedia { input: sample(true), anchored_at: start };
        let later = start + Duration::from_secs(5);
        let state = media.snapshot_at(later);
        assert_eq!(state.playback_status, "playing");
        assert_eq!(state.position_ms, 15_000);
        assert!(state.audio_active);
        assert_eq!(media.audio_level_at(later).peak, 0.5);

        media.apply_command(MediaCommand::PlayPause, later);
        let paused = media.snapshot_at(later + Duration::from_secs(4));
        assert_eq!(paused.playback_status, "paused");
        assert_eq!(paused.position_ms, 15_000);
        assert!(!paused.audio_active);
        assert_eq!(media.audio_level_at(later + Duration::from_secs(4)).peak, 0.0);

        media.seek(99_000, later);
        assert_eq!(media.snapshot_at(later).position_ms, 60_000);

        media.apply_command(MediaCommand::ToggleShuffle, later);
        assert_eq!(media.snapshot_at(later).shuffle_active, Some(true));
        media.apply_command(MediaCommand::CycleRepeat, later);
        assert_eq!(media.snapshot_at(later).repeat_mode, "list");
        media.apply_command(MediaCommand::CycleRepeat, later);
        assert_eq!(media.snapshot_at(later).repeat_mode, "track");
        media.apply_command(MediaCommand::CycleRepeat, later);
        assert_eq!(media.snapshot_at(later).repeat_mode, "none");

        media.set_volume(1.5);
        assert_eq!(media.snapshot_at(later).volume, 1.0);
    }

    #[test]
    fn dev_media_override_sets_and_clears() {
        set(Some(sample(false)));
        let state = get_state().expect("override active");
        assert_eq!(state.title.as_deref(), Some("安和桥"));
        assert_eq!(state.playback_status, "paused");
        set(None);
        assert!(get_state().is_none());
    }
}
