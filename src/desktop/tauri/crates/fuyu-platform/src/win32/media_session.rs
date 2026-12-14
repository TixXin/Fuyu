use std::{thread, time::Duration};

use windows::{
    core::Interface,
    Foundation::{TimeSpan, TypedEventHandler},
    Media::{
        Control::{
            GlobalSystemMediaTransportControlsSession as MediaSession,
            GlobalSystemMediaTransportControlsSessionManager as MediaSessionManager,
            GlobalSystemMediaTransportControlsSessionPlaybackStatus as PlaybackStatus,
        },
        MediaPlaybackAutoRepeatMode as RepeatMode,
    },
    Storage::Streams::{DataReader, IInputStream, IRandomAccessStreamReference},
    Win32::UI::Input::KeyboardAndMouse::{
        keybd_event, KEYBD_EVENT_FLAGS, KEYEVENTF_KEYUP, VIRTUAL_KEY, VK_MEDIA_NEXT_TRACK,
        VK_MEDIA_PLAY_PAUSE, VK_MEDIA_PREV_TRACK,
    },
};

pub const WINDOWS_EPOCH_OFFSET_TICKS: i64 = 116_444_736_000_000_000;

#[derive(Debug, Clone)]
pub struct SmtcError {
    pub code: i32,
    pub message: String,
}

impl SmtcError {
    fn from_win(context: &str, error: windows::core::Error) -> Self {
        Self {
            code: error.code().0,
            message: format!("{context}: {error}"),
        }
    }
}

#[derive(Debug, Clone)]
pub struct SmtcPlaybackInfo {
    pub is_playing: bool,
    pub can_next: bool,
    pub can_previous: bool,
    pub can_seek: bool,
    pub can_shuffle: bool,
    pub can_repeat: bool,
    pub shuffle_active: Option<bool>,
    pub repeat_mode: &'static str,
    pub playback_rate: f64,
}

#[derive(Debug, Clone, Copy)]
pub struct SmtcTimeline {
    pub start_ms: i64,
    pub end_ms: i64,
    pub position_ms: i64,
    pub updated_ms: Option<i64>,
}

#[derive(Clone)]
pub struct SmtcThumbnail(IRandomAccessStreamReference);

impl SmtcThumbnail {
    pub fn read_bytes(&self, max_bytes: u64) -> Option<Vec<u8>> {
        let stream = pollster::block_on(self.0.OpenReadAsync().ok()?).ok()?;
        let size = stream.Size().ok()?;
        if size == 0 || size > max_bytes {
            return None;
        }
        let input: IInputStream = stream.cast().ok()?;
        let reader = DataReader::CreateDataReader(&input).ok()?;
        let loaded = pollster::block_on(reader.LoadAsync(size as u32).ok()?).ok()?;
        let mut buffer = vec![0u8; loaded as usize];
        reader.ReadBytes(&mut buffer).ok()?;
        (!buffer.is_empty()).then_some(buffer)
    }
}

pub struct SmtcProperties {
    pub title: Option<String>,
    pub artist: Option<String>,
    pub album_title: Option<String>,
    pub thumbnail: Option<SmtcThumbnail>,
    pub genres: Vec<String>,
}

pub struct SmtcSessionSubscription {
    session: MediaSession,
    properties_token: i64,
    playback_token: i64,
    timeline_token: i64,
}

impl Drop for SmtcSessionSubscription {
    fn drop(&mut self) {
        let _ = self.session.RemoveMediaPropertiesChanged(self.properties_token);
        let _ = self.session.RemovePlaybackInfoChanged(self.playback_token);
        let _ = self.session.RemoveTimelinePropertiesChanged(self.timeline_token);
    }
}

pub struct SmtcManagerSubscription {
    manager: MediaSessionManager,
    sessions_token: i64,
    current_token: i64,
}

impl Drop for SmtcManagerSubscription {
    fn drop(&mut self) {
        let _ = self.manager.RemoveSessionsChanged(self.sessions_token);
        let _ = self.manager.RemoveCurrentSessionChanged(self.current_token);
    }
}

#[derive(Clone)]
pub struct SmtcSession(MediaSession);

impl SmtcSession {
    pub fn id(&self) -> Option<String> {
        self.0
            .SourceAppUserModelId()
            .ok()
            .map(|value| value.to_string())
            .filter(|value| !value.is_empty())
    }

    pub fn is_playing(&self) -> bool {
        self.0
            .GetPlaybackInfo()
            .and_then(|info| info.PlaybackStatus())
            .is_ok_and(|status| status == PlaybackStatus::Playing)
    }

    pub fn playback_info(&self) -> Result<SmtcPlaybackInfo, SmtcError> {
        let playback_info = self
            .0
            .GetPlaybackInfo()
            .map_err(|error| SmtcError::from_win("Failed to read Windows media playback information", error))?;
        let playback_status = playback_info
            .PlaybackStatus()
            .map_err(|error| SmtcError::from_win("Failed to read Windows media playback status", error))?;
        let is_playing = playback_status == PlaybackStatus::Playing;
        let controls = playback_info.Controls().ok();
        let can_next = controls
            .as_ref()
            .and_then(|controls| controls.IsNextEnabled().ok())
            .unwrap_or(false);
        let can_previous = controls
            .as_ref()
            .and_then(|controls| controls.IsPreviousEnabled().ok())
            .unwrap_or(false);
        let can_seek = controls
            .as_ref()
            .and_then(|controls| controls.IsPlaybackPositionEnabled().ok())
            .unwrap_or(false);
        let can_shuffle = controls
            .as_ref()
            .and_then(|controls| controls.IsShuffleEnabled().ok())
            .unwrap_or(false);
        let can_repeat = controls
            .as_ref()
            .and_then(|controls| controls.IsRepeatEnabled().ok())
            .unwrap_or(false);
        let shuffle_active = playback_info
            .IsShuffleActive()
            .ok()
            .and_then(|value| value.Value().ok());
        let repeat_mode = playback_info
            .AutoRepeatMode()
            .ok()
            .and_then(|value| value.Value().ok())
            .map(repeat_mode_label)
            .unwrap_or("unknown");
        let playback_rate = playback_info
            .PlaybackRate()
            .ok()
            .and_then(|value| value.Value().ok())
            .unwrap_or(1.0);
        Ok(SmtcPlaybackInfo {
            is_playing,
            can_next,
            can_previous,
            can_seek,
            can_shuffle,
            can_repeat,
            shuffle_active,
            repeat_mode,
            playback_rate,
        })
    }

    pub fn timeline(&self) -> Option<SmtcTimeline> {
        let timeline = self.0.GetTimelineProperties().ok()?;
        let start_ms = timeline.StartTime().map(ticks_to_ms).unwrap_or(0);
        let end_ms = timeline.EndTime().map(ticks_to_ms).unwrap_or(0);
        let position_ms = timeline.Position().map(ticks_to_ms).unwrap_or(0);
        let updated_ms = timeline
            .LastUpdatedTime()
            .ok()
            .map(|time| (time.UniversalTime - WINDOWS_EPOCH_OFFSET_TICKS) / 10_000)
            .filter(|updated| *updated > 0);
        Some(SmtcTimeline {
            start_ms,
            end_ms,
            position_ms,
            updated_ms,
        })
    }

    pub fn start_time_ms(&self) -> i64 {
        self.0
            .GetTimelineProperties()
            .ok()
            .and_then(|timeline| timeline.StartTime().ok())
            .map(ticks_to_ms)
            .unwrap_or(0)
    }

    pub fn properties(&self) -> Option<SmtcProperties> {
        let operation = self.0.TryGetMediaPropertiesAsync().ok()?;
        let properties = pollster::block_on(operation).ok()?;
        let title = properties.Title().ok().map(|value| value.to_string());
        let artist = properties.Artist().ok().map(|value| value.to_string());
        let album_title = properties.AlbumTitle().ok().map(|value| value.to_string());
        let thumbnail = properties.Thumbnail().ok().map(SmtcThumbnail);
        let genres = properties
            .Genres()
            .ok()
            .map(|list| list.into_iter().map(|genre| genre.to_string()).collect())
            .unwrap_or_default();
        Some(SmtcProperties {
            title,
            artist,
            album_title,
            thumbnail,
            genres,
        })
    }

    pub fn title_and_artist(&self) -> Option<(String, String)> {
        let operation = self.0.TryGetMediaPropertiesAsync().ok()?;
        let properties = pollster::block_on(operation).ok()?;
        let title = properties
            .Title()
            .map(|value| value.to_string())
            .unwrap_or_default();
        let artist = properties
            .Artist()
            .map(|value| value.to_string())
            .unwrap_or_default();
        Some((title, artist))
    }

    pub fn play_pause(&self) -> Result<bool, SmtcError> {
        let status = self
            .0
            .GetPlaybackInfo()
            .and_then(|info| info.PlaybackStatus())
            .map_err(|error| SmtcError::from_win("Failed to read the active media playback state", error))?;
        if status == PlaybackStatus::Playing {
            let operation = self
                .0
                .TryPauseAsync()
                .map_err(|error| SmtcError::from_win("Failed to request media pause", error))?;
            pollster::block_on(operation)
                .map_err(|error| SmtcError::from_win("Failed to pause media", error))
        } else {
            let operation = self
                .0
                .TryPlayAsync()
                .map_err(|error| SmtcError::from_win("Failed to request media playback", error))?;
            pollster::block_on(operation)
                .map_err(|error| SmtcError::from_win("Failed to play media", error))
        }
    }

    pub fn skip_next(&self) -> Result<bool, SmtcError> {
        let operation = self
            .0
            .TrySkipNextAsync()
            .map_err(|error| SmtcError::from_win("Failed to request the next track", error))?;
        pollster::block_on(operation)
            .map_err(|error| SmtcError::from_win("Failed to change to the next track", error))
    }

    pub fn skip_previous(&self) -> Result<bool, SmtcError> {
        let operation = self
            .0
            .TrySkipPreviousAsync()
            .map_err(|error| SmtcError::from_win("Failed to request the previous track", error))?;
        pollster::block_on(operation)
            .map_err(|error| SmtcError::from_win("Failed to change to the previous track", error))
    }

    pub fn toggle_shuffle(&self) -> Result<bool, SmtcError> {
        let current = self
            .0
            .GetPlaybackInfo()
            .ok()
            .and_then(|info| info.IsShuffleActive().ok())
            .and_then(|value| value.Value().ok())
            .unwrap_or(false);
        let operation = self
            .0
            .TryChangeShuffleActiveAsync(!current)
            .map_err(|error| SmtcError::from_win("Failed to request shuffle", error))?;
        pollster::block_on(operation)
            .map_err(|error| SmtcError::from_win("Failed to change shuffle", error))
    }

    pub fn cycle_repeat(&self) -> Result<bool, SmtcError> {
        let current = self
            .0
            .GetPlaybackInfo()
            .ok()
            .and_then(|info| info.AutoRepeatMode().ok())
            .and_then(|value| value.Value().ok())
            .unwrap_or(RepeatMode::None);
        let next = match current {
            RepeatMode::None => RepeatMode::List,
            RepeatMode::List => RepeatMode::Track,
            _ => RepeatMode::None,
        };
        let operation = self
            .0
            .TryChangeAutoRepeatModeAsync(next)
            .map_err(|error| SmtcError::from_win("Failed to request repeat mode", error))?;
        pollster::block_on(operation)
            .map_err(|error| SmtcError::from_win("Failed to change repeat mode", error))
    }

    pub fn seek_ticks(&self, ticks: i64) -> Result<bool, SmtcError> {
        let operation = self
            .0
            .TryChangePlaybackPositionAsync(ticks)
            .map_err(|error| SmtcError::from_win("Failed to request the seek", error))?;
        pollster::block_on(operation)
            .map_err(|error| SmtcError::from_win("Failed to complete the seek", error))
    }

    pub fn subscribe<F1, F2, F3>(
        &self,
        on_properties: F1,
        on_playback: F2,
        on_timeline: F3,
    ) -> Result<SmtcSessionSubscription, SmtcError>
    where
        F1: Fn() + Send + Sync + 'static,
        F2: Fn() + Send + Sync + 'static,
        F3: Fn() + Send + Sync + 'static,
    {
        let properties_token = self
            .0
            .MediaPropertiesChanged(&TypedEventHandler::new(move |_, _| {
                on_properties();
                Ok(())
            }))
            .map_err(|error| SmtcError::from_win("Failed to subscribe to Windows media sessions", error))?;
        let playback_token = match self
            .0
            .PlaybackInfoChanged(&TypedEventHandler::new(move |_, _| {
                on_playback();
                Ok(())
            })) {
            Ok(token) => token,
            Err(error) => {
                let _ = self.0.RemoveMediaPropertiesChanged(properties_token);
                return Err(SmtcError::from_win("Failed to subscribe to Windows media sessions", error));
            }
        };
        let timeline_token = match self
            .0
            .TimelinePropertiesChanged(&TypedEventHandler::new(move |_, _| {
                on_timeline();
                Ok(())
            })) {
            Ok(token) => token,
            Err(error) => {
                let _ = self.0.RemoveMediaPropertiesChanged(properties_token);
                let _ = self.0.RemovePlaybackInfoChanged(playback_token);
                return Err(SmtcError::from_win("Failed to subscribe to Windows media sessions", error));
            }
        };
        Ok(SmtcSessionSubscription {
            session: self.0.clone(),
            properties_token,
            playback_token,
            timeline_token,
        })
    }
}

#[derive(Clone)]
pub struct SmtcManager(MediaSessionManager);

impl SmtcManager {
    pub fn request() -> Result<Self, SmtcError> {
        let operation = MediaSessionManager::RequestAsync().map_err(|error| {
            SmtcError::from_win("Failed to request the Windows media session manager", error)
        })?;
        let manager = pollster::block_on(operation).map_err(|error| {
            SmtcError::from_win("Failed to open the Windows media session manager", error)
        })?;
        Ok(Self(manager))
    }

    pub fn current_session(&self) -> Option<SmtcSession> {
        self.0.GetCurrentSession().ok().map(SmtcSession)
    }

    pub fn sessions(&self) -> Result<Vec<SmtcSession>, SmtcError> {
        let sessions = self
            .0
            .GetSessions()
            .map_err(|error| SmtcError::from_win("Failed to enumerate Windows media sessions", error))?;
        let count = sessions
            .Size()
            .map_err(|error| SmtcError::from_win("Failed to count Windows media sessions", error))?;
        let mut out = Vec::with_capacity(count as usize);
        for index in 0..count {
            let session = sessions
                .GetAt(index)
                .map_err(|error| SmtcError::from_win("Failed to read a Windows media session", error))?;
            out.push(SmtcSession(session));
        }
        Ok(out)
    }

    pub fn check_sessions(&self) -> Result<(), SmtcError> {
        self.0
            .GetSessions()
            .map(|_| ())
            .map_err(|error| SmtcError::from_win("Windows media session manager disconnected", error))
    }

    pub fn watch<F1, F2>(
        &self,
        on_sessions_changed: F1,
        on_current_changed: F2,
    ) -> Result<SmtcManagerSubscription, SmtcError>
    where
        F1: Fn() + Send + Sync + 'static,
        F2: Fn() + Send + Sync + 'static,
    {
        let sessions_token = self
            .0
            .SessionsChanged(&TypedEventHandler::new(move |_, _| {
                on_sessions_changed();
                Ok(())
            }))
            .map_err(|error| SmtcError::from_win("Failed to watch the media sessions", error))?;
        let current_token = match self
            .0
            .CurrentSessionChanged(&TypedEventHandler::new(move |_, _| {
                on_current_changed();
                Ok(())
            })) {
            Ok(token) => token,
            Err(error) => {
                let _ = self.0.RemoveSessionsChanged(sessions_token);
                return Err(SmtcError::from_win("Failed to watch the current media session", error));
            }
        };
        Ok(SmtcManagerSubscription {
            manager: self.0.clone(),
            sessions_token,
            current_token,
        })
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MediaKey {
    PlayPause,
    NextTrack,
    PreviousTrack,
}

pub fn send_media_key(key: MediaKey) {
    let vk: VIRTUAL_KEY = match key {
        MediaKey::PlayPause => VK_MEDIA_PLAY_PAUSE,
        MediaKey::NextTrack => VK_MEDIA_NEXT_TRACK,
        MediaKey::PreviousTrack => VK_MEDIA_PREV_TRACK,
    };
    unsafe { keybd_event(vk.0 as u8, 0, KEYBD_EVENT_FLAGS(0), 0) };
    thread::sleep(Duration::from_millis(80));
    unsafe { keybd_event(vk.0 as u8, 0, KEYEVENTF_KEYUP, 0) };
}

fn repeat_mode_label(mode: RepeatMode) -> &'static str {
    match mode {
        RepeatMode::None => "none",
        RepeatMode::Track => "track",
        RepeatMode::List => "list",
        _ => "unknown",
    }
}

fn ticks_to_ms(span: TimeSpan) -> i64 {
    span.Duration / 10_000
}
