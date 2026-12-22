use serde::Serialize;
use std::time::{SystemTime, UNIX_EPOCH};

pub const AUDIO_ACTIVE_THRESHOLD: f32 = 0.002;
pub const AUDIO_SILENCE_HOLD_MS: i64 = 1_000;

pub fn is_audio_peak_active(peak: f32) -> bool {
    peak.is_finite() && peak >= AUDIO_ACTIVE_THRESHOLD
}

pub fn effective_output_peak(
    raw_peak: f32,
    muted: bool,
    volume: Option<f32>,
    output_running: bool,
) -> f32 {
    if !raw_peak.is_finite() || raw_peak <= 0.0 || muted || !output_running {
        return 0.0;
    }
    if let Some(level) = volume {
        if !level.is_finite() || level <= 0.0 {
            return 0.0;
        }
    }
    raw_peak.clamp(0.0, 1.0)
}

#[derive(Debug)]
pub struct SilenceGate {
    quiet_since_ms: Option<i64>,
    silent: bool,
}

impl Default for SilenceGate {
    fn default() -> Self {
        Self::new()
    }
}

impl SilenceGate {
    pub const fn new() -> Self {
        Self {
            quiet_since_ms: None,
            silent: true,
        }
    }

    pub fn is_silent(&self) -> bool {
        self.silent
    }

    pub fn sample(&mut self, raw_peak: f32, now_ms: i64) -> AudioLevel {
        let clean_peak = if raw_peak.is_finite() && raw_peak > 0.0 {
            raw_peak.clamp(0.0, 1.0)
        } else {
            0.0
        };
        if is_audio_peak_active(clean_peak) {
            self.quiet_since_ms = None;
            self.silent = false;
            return AudioLevel {
                active: true,
                peak: clean_peak,
                updated_at: now_ms,
            };
        }
        let since = *self.quiet_since_ms.get_or_insert(now_ms);
        if now_ms.saturating_sub(since) >= AUDIO_SILENCE_HOLD_MS {
            self.silent = true;
            AudioLevel {
                active: false,
                peak: 0.0,
                updated_at: now_ms,
            }
        } else {
            self.silent = false;
            AudioLevel {
                active: false,
                peak: clean_peak,
                updated_at: now_ms,
            }
        }
    }
}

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
    pub playback_rate: f64,
    pub can_seek: bool,
    pub can_next: bool,
    pub can_previous: bool,
    pub can_play_pause: bool,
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
            playback_rate: 1.0,
            can_seek: false,
            can_next: false,
            can_previous: false,
            can_play_pause: true,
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

#[cfg(test)]
mod tests {
    use super::{
        effective_output_peak, is_audio_peak_active, SilenceGate, AUDIO_ACTIVE_THRESHOLD,
        AUDIO_SILENCE_HOLD_MS,
    };

    #[test]
    fn near_silent_peaks_muted_devices_and_stopped_outputs_evaluate_below_threshold() {
        assert!((0.0005..=0.01).contains(&AUDIO_ACTIVE_THRESHOLD));
        assert_eq!(AUDIO_SILENCE_HOLD_MS, 1_000);
        assert!(!is_audio_peak_active(0.0));
        assert!(!is_audio_peak_active(AUDIO_ACTIVE_THRESHOLD * 0.5));
        assert!(is_audio_peak_active(AUDIO_ACTIVE_THRESHOLD));

        assert_eq!(effective_output_peak(0.4, true, Some(0.8), true), 0.0);
        assert_eq!(effective_output_peak(0.4, false, Some(0.0), true), 0.0);
        assert_eq!(effective_output_peak(0.4, false, Some(0.5), false), 0.0);
        assert_eq!(effective_output_peak(0.4, false, Some(0.5), true), 0.4);
        assert_eq!(effective_output_peak(0.4, false, None, true), 0.4);
    }

    #[test]
    fn silence_gate_waits_one_second_of_near_silence_and_recovers_immediately_on_sound() {
        let mut gate = SilenceGate::new();
        let loud = gate.sample(0.25, 1_000);
        assert!(loud.active);
        assert!(!gate.is_silent());
        assert_eq!(loud.peak, 0.25);

        let quiet_peak = AUDIO_ACTIVE_THRESHOLD * 0.25;
        let start_quiet = gate.sample(quiet_peak, 1_200);
        assert!(!start_quiet.active);
        assert!(!gate.is_silent());
        assert_eq!(start_quiet.peak, quiet_peak);

        let almost_held = gate.sample(quiet_peak, 1_200 + AUDIO_SILENCE_HOLD_MS - 1);
        assert!(!almost_held.active);
        assert!(!gate.is_silent());
        assert_eq!(almost_held.peak, quiet_peak);

        let silenced = gate.sample(quiet_peak, 1_200 + AUDIO_SILENCE_HOLD_MS);
        assert!(!silenced.active);
        assert!(gate.is_silent());
        assert_eq!(silenced.peak, 0.0);

        let recovered = gate.sample(AUDIO_ACTIVE_THRESHOLD, 1_200 + AUDIO_SILENCE_HOLD_MS + 50);
        assert!(recovered.active);
        assert!(!gate.is_silent());
        assert_eq!(recovered.peak, AUDIO_ACTIVE_THRESHOLD);
    }
}
