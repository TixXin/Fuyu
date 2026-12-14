use std::{thread, time::Duration};

use fuyu_platform::win32::media_session::{send_media_key, MediaKey};

use super::{
    audio::{read_system_audio_peak, set_master_volume, AUDIO_ACTIVE_THRESHOLD},
    audio_fallback::{
        discover_fallback_sessions_with_devices, list_candidates as fallback_candidates,
    },
    players::CustomMediaPlayer,
    reconnect::MediaCallError,
    session::{
        list_sessions, on_media_thread, read_media_state, read_media_state_from_manager,
        run_session_command, session_by_id, target_session,
    },
    state::current_unix_millis,
    timeline_clock,
};
pub use super::state::{AudioLevel, MediaCommand, MediaState};

pub fn list_candidates() -> Vec<CustomMediaPlayer> {
    on_media_thread(|state| {
        let devices = state.audio.as_ref().map(|cached| cached.devices());
        Ok(fallback_candidates(devices))
    })
    .unwrap_or_default()
}

pub fn get_state(target: Option<String>) -> Result<MediaState, String> {
    on_media_thread(move |state| read_media_state(state, target.as_deref()))
}

pub fn get_audio_level() -> Result<AudioLevel, String> {
    on_media_thread(|state| {
        let peak = read_system_audio_peak(&mut state.audio)?;
        Ok(AudioLevel {
            active: peak > AUDIO_ACTIVE_THRESHOLD,
            peak,
            updated_at: current_unix_millis(),
        })
    })
}

pub fn run_command(
    command: MediaCommand,
    target: Option<String>,
) -> Result<MediaState, String> {
    on_media_thread(move |state| {
        let is_track_skip = matches!(command, MediaCommand::Next | MediaCommand::Previous);
        if let Some(id) = target.as_deref() {
            let manager = state.manager().map_err(|error| error.message)?;
            let selected = match session_by_id(&manager, id) {
                Ok(session) => session,
                Err(error) => {
                    state.invalidate_on_disconnect(&error);
                    return Err(error.message);
                }
            };
            if let Some(session) = selected {
                let accepted = match run_session_command(&session, command) {
                    Ok(accepted) => accepted,
                    Err(error) => {
                        state.invalidate_on_disconnect(&error);
                        return Err(error.message);
                    }
                };
                if accepted {
                    if is_track_skip {
                        super::events::bump_metadata_epoch();
                    }
                    thread::sleep(Duration::from_millis(40));
                    return read_media_state_from_manager(state, &manager, Some(id)).map_err(
                        |error| {
                            state.invalidate_on_disconnect(&error);
                            error.message
                        },
                    );
                }
                return Err("The selected media source did not accept the command.".to_string());
            }
            let fallbacks = discover_fallback_sessions_with_devices(
                state.audio.as_ref().map(|cached| cached.devices()),
                &list_sessions(&manager),
                current_unix_millis(),
            );
            if fallbacks.iter().any(|entry| entry.id == id) {
                let key_command = command.media_key().ok_or_else(|| {
                    "This player cannot change shuffle or repeat from Fuyu.".to_string()
                })?;
                send_media_key(key_command);
                thread::sleep(Duration::from_millis(80));
                return read_media_state_from_manager(state, &manager, Some(id)).map_err(|error| {
                    state.invalidate_on_disconnect(&error);
                    error.message
                });
            }
            return Err("The selected media source is no longer available.".to_string());
        }

        if let Ok(manager) = state.manager() {
            match target_session(&manager) {
                Ok(Some(session)) => match run_session_command(&session, command) {
                    Ok(true) => {
                        if is_track_skip {
                            super::events::bump_metadata_epoch();
                        }
                        thread::sleep(Duration::from_millis(40));
                        return read_media_state_from_manager(state, &manager, None).map_err(
                            |error| {
                                state.invalidate_on_disconnect(&error);
                                error.message
                            },
                        );
                    }
                    Ok(false) => {}
                    Err(error) => state.invalidate_on_disconnect(&error),
                },
                Ok(None) => {}
                Err(error) => state.invalidate_on_disconnect(&error),
            }
        }

        if let Some(key_command) = command.media_key() {
            send_media_key(key_command);
            if is_track_skip {
                super::events::bump_metadata_epoch();
            }
            thread::sleep(Duration::from_millis(80));
        }
        read_media_state(state, None)
    })
}

pub fn seek(position_ms: i64, target: Option<String>) -> Result<MediaState, String> {
    on_media_thread(move |state| {
        let manager = state.manager().map_err(|error| error.message)?;
        let session = match target.as_deref() {
            Some(id) => match session_by_id(&manager, id) {
                Ok(Some(session)) => session,
                Ok(None) => {
                    return Err("The selected media source is no longer available.".to_string())
                }
                Err(error) => {
                    state.invalidate_on_disconnect(&error);
                    return Err(error.message);
                }
            },
            None => match target_session(&manager) {
                Ok(Some(session)) => session,
                Ok(None) => return Err("No media is currently playing.".to_string()),
                Err(error) => {
                    state.invalidate_on_disconnect(&error);
                    return Err(error.message);
                }
            },
        };

        let start_ms = session.start_time_ms();
        let ticks = (start_ms + position_ms.max(0)).saturating_mul(10_000);
        let accepted = match session.seek_ticks(ticks) {
            Ok(accepted) => accepted,
            Err(error) => {
                let error = MediaCallError::from_smtc(error);
                state.invalidate_on_disconnect(&error);
                return Err(error.message);
            }
        };
        if accepted {
            timeline_clock::seeked(
                session.id().as_deref(),
                position_ms.max(0),
                current_unix_millis(),
            );
            thread::sleep(Duration::from_millis(40));
            read_media_state_from_manager(state, &manager, target.as_deref()).map_err(|error| {
                state.invalidate_on_disconnect(&error);
                error.message
            })
        } else {
            Err("The media source did not accept the seek.".to_string())
        }
    })
}

pub fn set_volume(level: f32) -> Result<MediaState, String> {
    on_media_thread(move |state| {
        set_master_volume(&mut state.audio, level)?;
        read_media_state(state, None)
    })
}

trait ToMediaKey {
    fn media_key(self) -> Option<MediaKey>;
}

impl ToMediaKey for MediaCommand {
    fn media_key(self) -> Option<MediaKey> {
        match self {
            MediaCommand::PlayPause => Some(MediaKey::PlayPause),
            MediaCommand::Next => Some(MediaKey::NextTrack),
            MediaCommand::Previous => Some(MediaKey::PreviousTrack),
            MediaCommand::ToggleShuffle | MediaCommand::CycleRepeat => None,
        }
    }
}
