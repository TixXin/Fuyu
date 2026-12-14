use std::{
    sync::{mpsc, Mutex, OnceLock, PoisonError},
    thread,
    time::{Duration, Instant},
};

use base64::Engine;
use fuyu_platform::win32::{
    audio::CachedRenderAudio,
    com::ComApartment,
    media_session::{SmtcManager, SmtcSession, SmtcThumbnail},
};

use super::{
    audio::{read_master_volume, read_system_audio_peak},
    audio_fallback::{
        discover_fallback_sessions_with_devices, state_from_fallback, FallbackMediaSession,
    },
    cache::{FallbackCache, FallbackQuery, MetadataCache},
    players::{
        custom_players_snapshot, friendly_app_label, normalize_metadata_track, CustomMediaPlayer,
    },
    reconnect::{ManagerSlot, MediaCallError},
    state::{
        current_unix_millis, is_audio_peak_active, MediaCommand, MediaSessionInfo, MediaState,
        SilenceGate,
    },
    timeline_clock::{self, track_key, Published},
};

pub(super) const MAX_THUMBNAIL_BYTES: u64 = 4_000_000;

pub(super) type CachedThumbnail = (String, Option<String>);

pub(super) static THUMBNAIL_CACHE: OnceLock<Mutex<Option<CachedThumbnail>>> = OnceLock::new();

const MEDIA_CALL_TIMEOUT: Duration = Duration::from_secs(3);

#[derive(Default)]
pub(super) struct MediaWorkerState {
    manager: ManagerSlot<SmtcManager>,
    metadata_cache: MetadataCache<Metadata>,
    fallback_cache: FallbackCache<FallbackMediaSession, Vec<CustomMediaPlayer>>,
    pub(super) audio: Option<CachedRenderAudio>,
    pub(super) silence_gate: SilenceGate,
}

impl MediaWorkerState {
    pub(super) fn manager(&mut self) -> Result<SmtcManager, MediaCallError> {
        self.manager.get_or_connect(
            Instant::now(),
            || MediaCallError::plain("Windows media session manager is retrying."),
            request_manager,
        )
    }

    pub(super) fn invalidate_manager(&mut self) -> bool {
        self.metadata_cache.clear();
        self.manager.invalidate(Instant::now())
    }

    pub(super) fn invalidate_on_disconnect(&mut self, error: &MediaCallError) {
        if error.disconnected {
            self.invalidate_manager();
        }
    }
}

type MediaJob = Box<dyn FnOnce(&mut MediaWorkerState) + Send + 'static>;

static MEDIA_WORKER: Mutex<Option<mpsc::Sender<MediaJob>>> = Mutex::new(None);

fn spawn_media_worker() -> Result<mpsc::Sender<MediaJob>, String> {
    let (tx, rx) = mpsc::channel::<MediaJob>();
    thread::Builder::new()
        .name("media-com-worker".into())
        .spawn(move || {
            let Ok(_apartment) = ComApartment::multithreaded() else {
                return;
            };
            let mut state = MediaWorkerState::default();
            while let Ok(job) = rx.recv() {
                let _ = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                    job(&mut state);
                }));
            }
            drop(state);
        })
        .map_err(|error| format!("Could not start the Windows media control thread: {error}"))?;
    Ok(tx)
}

pub(super) fn on_media_thread<T, F>(operation: F) -> Result<T, String>
where
    T: Send + 'static,
    F: FnOnce(&mut MediaWorkerState) -> Result<T, String> + Send + 'static,
{
    let (reply_tx, reply_rx) = mpsc::channel();
    let job: MediaJob = Box::new(move |state| {
        let _ = reply_tx.send(operation(state));
    });
    let mut guard = MEDIA_WORKER.lock().unwrap_or_else(PoisonError::into_inner);
    let mut pending = Some(job);
    if let Some(worker) = guard.as_ref() {
        match worker.send(pending.take().unwrap_or_else(|| Box::new(|_| {}))) {
            Ok(()) => {}
            Err(error) => {
                pending = Some(error.0);
                *guard = None;
            }
        }
    }
    if let Some(job) = pending {
        let worker = spawn_media_worker()?;
        worker
            .send(job)
            .map_err(|_| "The Windows media control thread exited immediately.".to_string())?;
        *guard = Some(worker);
    }
    drop(guard);
    match reply_rx.recv_timeout(MEDIA_CALL_TIMEOUT) {
        Ok(result) => result,
        Err(mpsc::RecvTimeoutError::Timeout) => {
            *MEDIA_WORKER.lock().unwrap_or_else(PoisonError::into_inner) = None;
            Err("The Windows media control call timed out.".to_string())
        }
        Err(mpsc::RecvTimeoutError::Disconnected) => {
            *MEDIA_WORKER.lock().unwrap_or_else(PoisonError::into_inner) = None;
            Err("The Windows media control thread panicked.".to_string())
        }
    }
}

pub(super) fn request_manager() -> Result<SmtcManager, MediaCallError> {
    SmtcManager::request().map_err(MediaCallError::from_smtc)
}

pub(super) fn resolve_session(
    manager: &SmtcManager,
    target: Option<&str>,
) -> Result<Option<SmtcSession>, MediaCallError> {
    if let Some(id) = target.filter(|id| !id.is_empty()) {
        if let Some(session) = session_by_id(manager, id)? {
            return Ok(Some(session));
        }
    }
    target_session(manager)
}

pub(super) fn session_by_id(
    manager: &SmtcManager,
    id: &str,
) -> Result<Option<SmtcSession>, MediaCallError> {
    for session in manager.sessions().map_err(MediaCallError::from_smtc)? {
        if session.id().as_deref() == Some(id) {
            return Ok(Some(session));
        }
    }
    Ok(None)
}

pub(super) fn target_session(manager: &SmtcManager) -> Result<Option<SmtcSession>, MediaCallError> {
    let current_session = manager.current_session();
    if current_session.as_ref().is_some_and(SmtcSession::is_playing) {
        return Ok(current_session);
    }
    let sessions = manager.sessions().map_err(MediaCallError::from_smtc)?;
    let mut first_session = None;
    for session in sessions {
        if first_session.is_none() {
            first_session = Some(session.clone());
        }
        if session.is_playing() {
            return Ok(Some(session));
        }
    }
    Ok(current_session.or(first_session))
}

pub(super) fn list_sessions(manager: &SmtcManager) -> Vec<MediaSessionInfo> {
    let mut entries = Vec::new();
    let Ok(sessions) = manager.sessions() else {
        return entries;
    };
    for session in sessions {
        let Some(id) = session.id() else {
            continue;
        };
        if entries
            .iter()
            .any(|entry: &MediaSessionInfo| entry.id == id)
        {
            continue;
        }
        entries.push(MediaSessionInfo {
            label: friendly_app_label(&id),
            id,
            playing: session.is_playing(),
        });
    }
    entries
}

pub(super) fn run_session_command(
    session: &SmtcSession,
    command: MediaCommand,
) -> Result<bool, MediaCallError> {
    let result = match command {
        MediaCommand::PlayPause => session.play_pause(),
        MediaCommand::Next => session.skip_next(),
        MediaCommand::Previous => session.skip_previous(),
        MediaCommand::ToggleShuffle => session.toggle_shuffle(),
        MediaCommand::CycleRepeat => session.cycle_repeat(),
    };
    result.map_err(MediaCallError::from_smtc)
}

pub(super) fn read_media_state(
    state: &mut MediaWorkerState,
    target: Option<&str>,
) -> Result<MediaState, String> {
    let manager = match state.manager() {
        Ok(manager) => manager,
        Err(_) => return read_media_state_without_session(state),
    };
    match read_media_state_from_manager(state, &manager, target) {
        Ok(media_state) => Ok(media_state),
        Err(error) => {
            if let Some(Ok(fresh)) = (error.disconnected && state.invalidate_manager())
                .then(|| state.manager())
            {
                match read_media_state_from_manager(state, &fresh, target) {
                    Ok(media_state) => return Ok(media_state),
                    Err(retry_error) => state.invalidate_on_disconnect(&retry_error),
                }
            }
            read_media_state_without_session(state)
        }
    }
}

pub(super) fn read_media_state_from_manager(
    state: &mut MediaWorkerState,
    manager: &SmtcManager,
    target: Option<&str>,
) -> Result<MediaState, MediaCallError> {
    let now_ms = current_unix_millis();
    let audio_peak = read_system_audio_peak(&mut state.audio).unwrap_or(0.0);
    let audio_active = is_audio_peak_active(audio_peak);
    let volume = read_master_volume(&mut state.audio).unwrap_or(-1.0);
    let smtc_sessions = list_sessions(manager);
    let resolved = resolve_session(manager, target)?;
    let smtc_playing = resolved.as_ref().is_some_and(SmtcSession::is_playing);
    let target_id = target.filter(|id| !id.is_empty());
    let target_needs_fallback =
        target_id.is_some_and(|id| !smtc_sessions.iter().any(|session| session.id == id));
    let query = FallbackQuery {
        smtc_playing,
        target_needs_fallback,
        audio_active,
        config_key: custom_players_snapshot(),
        now_ms,
    };
    let devices_ref = state.audio.as_ref().map(|cached| cached.devices());
    let fallback_sessions = state.fallback_cache.resolve(
        query,
        |entry| entry.playing,
        || discover_fallback_sessions_with_devices(devices_ref, &smtc_sessions, now_ms),
    );

    let mut sessions = smtc_sessions;
    for entry in &fallback_sessions {
        if !sessions.iter().any(|existing| existing.id == entry.id) {
            sessions.push(MediaSessionInfo {
                id: entry.id.clone(),
                label: entry.label.clone(),
                playing: entry.playing,
            });
        }
    }

    if let Some(target_id) = target_id {
        if let Some(fallback) = fallback_sessions.iter().find(|entry| entry.id == target_id) {
            return Ok(state_from_fallback(fallback, sessions, volume, now_ms));
        }
    }

    if !smtc_playing {
        if let Some(playing_fallback) = fallback_sessions.iter().find(|entry| entry.playing) {
            return Ok(state_from_fallback(playing_fallback, sessions, volume, now_ms));
        }
    }

    let Some(session) = resolved else {
        if let Some(fallback) = fallback_sessions.first() {
            return Ok(state_from_fallback(fallback, sessions, volume, now_ms));
        }
        return Ok(MediaState {
            available: false,
            audio_active,
            audio_peak,
            playback_status: if audio_active {
                "playing"
            } else {
                "unavailable"
            },
            volume,
            sessions,
            ..MediaState::empty()
        });
    };

    let source_app = session.id();
    let info = session.playback_info().map_err(MediaCallError::from_smtc)?;

    let epoch = super::events::metadata_epoch();
    let events_on = super::events::running();
    let Metadata {
        title,
        artist,
        album,
        thumbnail,
        track_id,
    } = if let Some(cached) =
        state
            .metadata_cache
            .get(source_app.as_deref(), epoch, events_on, now_ms)
    {
        cached
    } else {
        let fresh = read_metadata(&session, source_app.as_deref());
        state.metadata_cache.put(
            source_app.as_deref(),
            epoch,
            now_ms,
            fresh.title.is_some(),
            fresh.thumbnail.is_some(),
            fresh.clone(),
        );
        fresh
    };

    let (position_ms, duration_ms) =
        read_timeline(&session, info.is_playing, info.playback_rate, |duration_ms| {
            (
                source_app.clone().unwrap_or_default(),
                track_key(
                    title.as_deref(),
                    artist.as_deref(),
                    album.as_deref(),
                    duration_ms,
                ),
            )
        });

    Ok(MediaState {
        available: true,
        audio_active,
        audio_peak,
        playback_status: if info.is_playing { "playing" } else { "paused" },
        title,
        artist,
        album,
        thumbnail,
        track_id,
        position_ms,
        duration_ms,
        can_seek: info.can_seek,
        can_next: info.can_next,
        can_previous: info.can_previous,
        shuffle_active: info.shuffle_active,
        can_shuffle: info.can_shuffle,
        repeat_mode: info.repeat_mode,
        can_repeat: info.can_repeat,
        volume,
        active_session_id: source_app.clone(),
        source_app,
        sessions,
        updated_at: now_ms,
    })
}

pub(super) fn read_media_state_without_session(
    state: &mut MediaWorkerState,
) -> Result<MediaState, String> {
    let now_ms = current_unix_millis();
    let audio_peak = read_system_audio_peak(&mut state.audio).unwrap_or(0.0);
    let audio_active = is_audio_peak_active(audio_peak);
    let volume = read_master_volume(&mut state.audio).unwrap_or(-1.0);
    let query = FallbackQuery {
        smtc_playing: false,
        target_needs_fallback: false,
        audio_active,
        config_key: custom_players_snapshot(),
        now_ms,
    };
    let devices_ref = state.audio.as_ref().map(|cached| cached.devices());
    let fallback_sessions = state.fallback_cache.resolve(
        query,
        |entry| entry.playing,
        || discover_fallback_sessions_with_devices(devices_ref, &[], now_ms),
    );
    if let Some(fallback) = fallback_sessions
        .iter()
        .find(|entry| entry.playing)
        .or_else(|| fallback_sessions.first())
    {
        let sessions = fallback_sessions
            .iter()
            .map(|entry| MediaSessionInfo {
                id: entry.id.clone(),
                label: entry.label.clone(),
                playing: entry.playing,
            })
            .collect();
        return Ok(state_from_fallback(fallback, sessions, volume, now_ms));
    }

    Ok(MediaState {
        available: false,
        audio_active,
        audio_peak,
        playback_status: if audio_active {
            "playing"
        } else {
            "unavailable"
        },
        volume,
        ..MediaState::empty()
    })
}

pub(super) fn read_timeline(
    session: &SmtcSession,
    is_playing: bool,
    playback_rate: f64,
    identify: impl FnOnce(i64) -> (String, String),
) -> (i64, i64) {
    let Some(timeline) = session.timeline() else {
        return (0, 0);
    };
    let duration = (timeline.end_ms - timeline.start_ms).max(0);
    if duration == 0 {
        return (0, 0);
    }
    let published = Published {
        position_ms: (timeline.position_ms - timeline.start_ms).clamp(0, duration),
        updated_ms: timeline.updated_ms,
        rate: playback_rate,
        duration_ms: duration,
    };
    let (session_key, track) = identify(duration);
    let elapsed = timeline_clock::sample(
        &session_key,
        &track,
        published,
        is_playing,
        current_unix_millis(),
    );
    (elapsed, duration)
}

#[derive(Clone, Default)]
pub(super) struct Metadata {
    pub(super) title: Option<String>,
    pub(super) artist: Option<String>,
    pub(super) album: Option<String>,
    pub(super) thumbnail: Option<String>,
    pub(super) track_id: Option<String>,
}

pub(super) fn player_track_id(genres: impl IntoIterator<Item = String>) -> Option<String> {
    genres
        .into_iter()
        .map(|genre| genre.trim().to_string())
        .find(|genre| {
            genre
                .strip_prefix("NCM-")
                .or_else(|| genre.strip_prefix("QQ-"))
                .is_some_and(|id| !id.is_empty() && id.chars().all(|c| c.is_ascii_alphanumeric()))
        })
}

pub(super) fn read_metadata(session: &SmtcSession, source_app: Option<&str>) -> Metadata {
    let Some(properties) = session.properties() else {
        return Metadata::default();
    };

    let raw_title = non_empty(properties.title);
    let raw_artist = non_empty(properties.artist);
    let (title, artist) = normalize_metadata_track(raw_title, raw_artist, source_app);
    let album = non_empty(properties.album_title);
    let thumb_ref = properties.thumbnail;
    let thumbnail = cached_thumbnail(
        source_app,
        title.as_deref(),
        artist.as_deref(),
        move || thumb_ref,
    );
    let track_id = player_track_id(properties.genres);

    Metadata {
        title,
        artist,
        album,
        thumbnail,
        track_id,
    }
}

pub(super) fn cached_thumbnail(
    source_app: Option<&str>,
    title: Option<&str>,
    artist: Option<&str>,
    read_reference: impl FnOnce() -> Option<SmtcThumbnail>,
) -> Option<String> {
    let key = format!(
        "{}|{}|{}",
        source_app.unwrap_or_default(),
        title.unwrap_or_default(),
        artist.unwrap_or_default()
    );
    let cache = THUMBNAIL_CACHE.get_or_init(|| Mutex::new(None));

    if let Ok(guard) = cache.lock() {
        if let Some((cached_key, cached_value)) = guard.as_ref() {
            if *cached_key == key {
                return cached_value.clone();
            }
        }
    }

    let value = read_reference().and_then(|reference| read_thumbnail(&reference));

    if let Ok(mut guard) = cache.lock() {
        *guard = Some((key, value.clone()));
    }

    value
}

pub(super) fn read_thumbnail(reference: &SmtcThumbnail) -> Option<String> {
    let buffer = reference.read_bytes(MAX_THUMBNAIL_BYTES)?;
    let mime = detect_image_mime(&buffer);
    let encoded = base64::engine::general_purpose::STANDARD.encode(&buffer);
    Some(format!("data:{mime};base64,{encoded}"))
}

pub(super) fn detect_image_mime(bytes: &[u8]) -> &'static str {
    if bytes.starts_with(&[0xFF, 0xD8, 0xFF]) {
        "image/jpeg"
    } else if bytes.starts_with(&[0x89, 0x50, 0x4E, 0x47]) {
        "image/png"
    } else if bytes.starts_with(b"GIF8") {
        "image/gif"
    } else if bytes.len() >= 12 && &bytes[0..4] == b"RIFF" && &bytes[8..12] == b"WEBP" {
        "image/webp"
    } else if bytes.starts_with(&[0x42, 0x4D]) {
        "image/bmp"
    } else {
        "image/jpeg"
    }
}

pub(super) fn non_empty(value: Option<String>) -> Option<String> {
    value
        .map(|value| value.trim().to_string())
        .filter(|value| !value.is_empty())
}

#[cfg(test)]
mod tests {
    use super::player_track_id;

    #[test]
    fn a_player_plugin_names_the_song_among_the_genres() {
        let genres =
            |list: &[&str]| list.iter().map(|genre| genre.to_string()).collect::<Vec<_>>();
        assert_eq!(
            player_track_id(genres(&["流行", "NCM-487885426"])).as_deref(),
            Some("NCM-487885426")
        );
        assert_eq!(
            player_track_id(genres(&["QQ-002Abc"])).as_deref(),
            Some("QQ-002Abc")
        );
        assert_eq!(
            player_track_id(genres(&["Pop", "NCM-", "NCM-12 34"])),
            None
        );
        assert_eq!(player_track_id(Vec::new()), None);
    }
}
