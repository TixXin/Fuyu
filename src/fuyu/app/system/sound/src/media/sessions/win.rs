use std::{
    result::Result as Answer,
    sync::{
        Arc,
        atomic::{AtomicU64, Ordering},
        mpsc,
    },
    time::Duration,
};

use app_system_base::os_error;
use fuyu_system_sound::media_session::{Can, MAX_ARTWORK, Playback, Repeat, Track};
use windows::{
    Foundation::{TimeSpan, TypedEventHandler},
    Media::{
        Control::{
            GlobalSystemMediaTransportControlsSession as Session,
            GlobalSystemMediaTransportControlsSessionManager as Manager,
            GlobalSystemMediaTransportControlsSessionMediaProperties as Properties,
            GlobalSystemMediaTransportControlsSessionPlaybackStatus as Status,
        },
        MediaPlaybackAutoRepeatMode as RepeatMode,
    },
    Storage::Streams::{Buffer, DataReader, IRandomAccessStreamReference, InputStreamOptions},
    Win32::Foundation::ERROR_TIMEOUT,
    core::{Error, HRESULT, HSTRING, Result},
};

use super::{Act, Found, Hear, Players, Playing, Reported, Signal, Song, Trouble, number};

const EPOCH_TICKS: i64 = 116_444_736_000_000_000;
const TICKS_PER_MS: i64 = 10_000;
const CONNECT: Duration = Duration::from_secs(2);
const READ_SONG: Duration = Duration::from_millis(800);
const READ_PICTURE: Duration = Duration::from_millis(1_200);
const CONTROL: Duration = Duration::from_millis(2_500);
const DISCONNECTED: [u32; 11] = [
    0x8001_0108,
    0x8007_06BA,
    0x8007_06BE,
    0x8007_06BF,
    0x8001_0105,
    0x8001_0007,
    0x8001_0012,
    0x8007_0426,
    0x8007_045B,
    0x8000_0013,
    0x8004_01FD,
];

struct Passed<T>(T);

unsafe impl<T> Send for Passed<T> {}

type Done<T> = Box<dyn FnOnce(Result<T>) + Send>;

fn wait<T: 'static>(limit: Duration, ask: impl FnOnce(Done<T>) -> Result<()>) -> Result<T> {
    let (give, take) = mpsc::channel();
    ask(Box::new(move |answer| {
        let _ = give.send(Passed(answer));
    }))?;
    take.recv_timeout(limit).map_or_else(
        |_| Err(Error::from(HRESULT::from_win32(ERROR_TIMEOUT.0))),
        |answer| answer.0,
    )
}

fn trouble(error: Error) -> Trouble {
    if DISCONNECTED.contains(&(error.code().0 as u32)) {
        Trouble::Lost(error.message())
    } else {
        Trouble::Refused(os_error(error))
    }
}

struct Watched {
    key: u64,
    session: Session,
    playback: Playback,
    song: Option<i64>,
    playing: Option<i64>,
    timeline: Option<i64>,
}

impl Watched {
    fn new(key: u64, session: Session, hear: &Hear) -> Self {
        let tell = |signal: Signal| {
            let hear = Arc::clone(hear);
            move || hear(signal)
        };
        let (song, playing, timeline) = (
            tell(Signal::Song(key)),
            tell(Signal::Playing(key)),
            tell(Signal::Playing(key)),
        );
        Self {
            key,
            playback: Playback::default(),
            song: session
                .MediaPropertiesChanged(&TypedEventHandler::new(move |_, _| {
                    song();
                    Ok(())
                }))
                .ok(),
            playing: session
                .PlaybackInfoChanged(&TypedEventHandler::new(move |_, _| {
                    playing();
                    Ok(())
                }))
                .ok(),
            timeline: session
                .TimelinePropertiesChanged(&TypedEventHandler::new(move |_, _| {
                    timeline();
                    Ok(())
                }))
                .ok(),
            session,
        }
    }

    fn properties(&self) -> Result<Properties> {
        let asked = self.session.TryGetMediaPropertiesAsync()?;
        wait(READ_SONG, |done| asked.when(done))
    }

    fn thumbnail(&self) -> Result<Option<IRandomAccessStreamReference>> {
        Ok(self.properties()?.Thumbnail().ok())
    }
}

impl Drop for Watched {
    fn drop(&mut self) {
        if let Some(token) = self.song {
            let _ = self.session.RemoveMediaPropertiesChanged(token);
        }
        if let Some(token) = self.playing {
            let _ = self.session.RemovePlaybackInfoChanged(token);
        }
        if let Some(token) = self.timeline {
            let _ = self.session.RemoveTimelinePropertiesChanged(token);
        }
    }
}

struct Connection {
    manager: Manager,
    sessions: i64,
    current: i64,
}

impl Connection {
    fn open(hear: &Hear) -> Result<Self> {
        let asked = Manager::RequestAsync()?;
        let manager = wait(CONNECT, |done| asked.when(done))?;
        let (one, other) = (Arc::clone(hear), Arc::clone(hear));
        let sessions = manager.SessionsChanged(&TypedEventHandler::new(move |_, _| {
            one(Signal::Sessions);
            Ok(())
        }))?;
        let current = manager.CurrentSessionChanged(&TypedEventHandler::new(move |_, _| {
            other(Signal::Sessions);
            Ok(())
        }));
        match current {
            Ok(current) => Ok(Self {
                manager,
                sessions,
                current,
            }),
            Err(error) => {
                let _ = manager.RemoveSessionsChanged(sessions);
                Err(error)
            }
        }
    }
}

impl Drop for Connection {
    fn drop(&mut self) {
        let _ = self.manager.RemoveSessionsChanged(self.sessions);
        let _ = self.manager.RemoveCurrentSessionChanged(self.current);
    }
}

pub(super) struct Sessions {
    watched: Vec<Watched>,
    connection: Connection,
    hear: Hear,
    keys: Arc<AtomicU64>,
}

impl Sessions {
    pub(super) fn open(hear: Hear, keys: Arc<AtomicU64>) -> Answer<Self, Trouble> {
        let connection = Connection::open(&hear).map_err(trouble)?;
        Ok(Self {
            watched: Vec::new(),
            connection,
            hear,
            keys,
        })
    }

    fn find(&mut self, key: u64) -> Answer<&mut Watched, Trouble> {
        self.watched
            .iter_mut()
            .find(|one| one.key == key)
            .ok_or_else(|| {
                Trouble::Refused(app_system_base::Error::not_found("the player is gone"))
            })
    }

    fn read(&mut self) -> Result<Vec<Found>> {
        let all = self.connection.manager.GetSessions()?;
        let current = self.connection.manager.GetCurrentSession().ok();
        let mut before = std::mem::take(&mut self.watched);
        let mut found = Vec::new();
        for index in 0..all.Size()? {
            let session = all.GetAt(index)?;
            let app = session
                .SourceAppUserModelId()
                .map(|app| app.to_string())
                .unwrap_or_default();
            let kept = before.iter().position(|one| one.session == session);
            let watched = match kept {
                Some(index) => before.swap_remove(index),
                None => {
                    let key = self.keys.fetch_add(1, Ordering::SeqCst);
                    Watched::new(key, session, &self.hear)
                }
            };
            found.push(Found {
                key: watched.key,
                app,
                current: current.as_ref() == Some(&watched.session),
            });
            self.watched.push(watched);
        }
        if !found.iter().any(|one| one.current)
            && let Some(app) = current.and_then(|one| one.SourceAppUserModelId().ok())
            && let Some(first) = found.iter_mut().find(|one| app == one.app.as_str())
        {
            first.current = true;
        }
        Ok(found)
    }
}

impl Players for Sessions {
    fn list(&mut self) -> Answer<Vec<Found>, Trouble> {
        self.read().map_err(|error| Trouble::Lost(error.message()))
    }

    fn song(&mut self, key: u64) -> Answer<Song, Trouble> {
        let told = self.find(key)?.properties().map_err(trouble)?;
        let genres = told
            .Genres()
            .map(|genres| genres.into_iter().map(|one| one.to_string()).collect())
            .unwrap_or_else(|_| Vec::new());
        Ok(Song {
            track: Track::new()
                .with_title(text(told.Title()))
                .with_artist(text(told.Artist()))
                .with_album(text(told.AlbumTitle()))
                .with_id(number::song_number(genres)),
            artwork: told.Thumbnail().is_ok(),
        })
    }

    fn playing(&mut self, key: u64) -> Answer<Playing, Trouble> {
        let watched = self.find(key)?;
        let info = watched.session.GetPlaybackInfo().map_err(trouble)?;
        watched.playback = match info.PlaybackStatus().map_err(trouble)? {
            Status::Playing => Playback::Playing,
            Status::Paused => Playback::Paused,
            Status::Changing => watched.playback,
            _ => Playback::Stopped,
        };
        let can = info.Controls().map_or_else(
            |_| Can::default(),
            |takes| Can::new()
                .with_play_pause([
                    takes.IsPlayPauseToggleEnabled(),
                    takes.IsPlayEnabled(),
                    takes.IsPauseEnabled(),
                ]
                .into_iter()
                .any(yes))
                .with_next(yes(takes.IsNextEnabled()))
                .with_previous(yes(takes.IsPreviousEnabled()))
                .with_seek(yes(takes.IsPlaybackPositionEnabled()))
                .with_shuffle(yes(takes.IsShuffleEnabled()))
                .with_repeat(yes(takes.IsRepeatEnabled())),
        );
        let repeat = info.AutoRepeatMode().and_then(|mode| mode.Value()).ok();
        let rate = info
            .PlaybackRate()
            .and_then(|rate| rate.Value())
            .unwrap_or(1.0);
        Ok(Playing {
            playback: effective_playback(watched.playback, rate),
            can,
            shuffle: info.IsShuffleActive().and_then(|on| on.Value()).ok(),
            repeat: repeat.and_then(|mode| match mode {
                RepeatMode::None => Some(Repeat::Off),
                RepeatMode::Track => Some(Repeat::One),
                RepeatMode::List => Some(Repeat::All),
                _ => None,
            }),
            rate,
            timeline: timeline(&watched.session),
        })
    }

    fn picture(&mut self, key: u64) -> Answer<Option<Vec<u8>>, Trouble> {
        let watched = self.find(key)?;
        let Some(picture) = watched.thumbnail().map_err(trouble)? else {
            return Ok(None);
        };
        read_picture(&picture).map_err(trouble)
    }

    fn act(&mut self, key: u64, act: Act) -> Answer<bool, Trouble> {
        let session = &self.find(key)?.session;
        control(session, act).map_err(trouble)
    }
}

fn effective_playback(playback: Playback, rate: f64) -> Playback {
    if playback == Playback::Playing && rate == 0.0 {
        Playback::Paused
    } else {
        playback
    }
}

fn yes(answer: Result<bool>) -> bool {
    answer.unwrap_or(false)
}

fn text(told: Result<HSTRING>) -> String {
    told.map(|text| text.to_string().trim().to_owned())
        .unwrap_or_default()
}

fn ms(span: Result<TimeSpan>) -> i64 {
    span.map_or(0, |span| span.Duration / TICKS_PER_MS)
}

fn timeline(session: &Session) -> Option<Reported> {
    let told = session.GetTimelineProperties().ok()?;
    let start = ms(told.StartTime());
    let duration = (ms(told.EndTime()) - start).max(0);
    let position = (ms(told.Position()) - start).max(0);
    if duration == 0 && position == 0 {
        return None;
    }
    Some(Reported {
        position_ms: if duration > 0 {
            position.min(duration)
        } else {
            position
        } as u64,
        duration_ms: duration as u64,
        at_ms: told
            .LastUpdatedTime()
            .ok()
            .map(|at| (at.UniversalTime - EPOCH_TICKS) / TICKS_PER_MS)
            .filter(|at| *at > 0),
    })
}

fn read_picture(picture: &IRandomAccessStreamReference) -> Result<Option<Vec<u8>>> {
    let asked = picture.OpenReadAsync()?;
    let stream = wait(READ_PICTURE, |done| asked.when(done))?;
    let size = stream.Size()?;
    if size == 0 || size > MAX_ARTWORK {
        return Ok(None);
    }
    let mut bytes = Vec::with_capacity(size as usize);
    while (bytes.len() as u64) < size {
        let left = (size - bytes.len() as u64) as u32;
        let asked = stream.ReadAsync(&Buffer::Create(left)?, left, InputStreamOptions::None)?;
        let read = wait(READ_PICTURE, |done| asked.when(done))?;
        let length = read.Length()? as usize;
        if length == 0 {
            return Ok(None);
        }
        let mut part = vec![0; length];
        DataReader::FromBuffer(&read)?.ReadBytes(&mut part)?;
        bytes.append(&mut part);
    }
    Ok(Some(bytes))
}

fn control(session: &Session, act: Act) -> Result<bool> {
    let asked = match act {
        Act::PlayPause => {
            let info = session.GetPlaybackInfo()?;
            let takes = info.Controls()?;
            if info.PlaybackStatus()? == Status::Playing {
                if yes(takes.IsPauseEnabled()) {
                    session.TryPauseAsync()?
                } else {
                    session.TryTogglePlayPauseAsync()?
                }
            } else if yes(takes.IsPlayEnabled()) {
                session.TryPlayAsync()?
            } else {
                session.TryTogglePlayPauseAsync()?
            }
        }
        Act::Next => session.TrySkipNextAsync()?,
        Act::Previous => session.TrySkipPreviousAsync()?,
        Act::Seek(to) => {
            let start = session
                .GetTimelineProperties()
                .and_then(|told| told.StartTime())
                .map_or(0, |start| start.Duration);
            let to = i64::try_from(to).unwrap_or(i64::MAX);
            let ticks = to.saturating_mul(TICKS_PER_MS).saturating_add(start);
            session.TryChangePlaybackPositionAsync(ticks)?
        }
        Act::Shuffle(on) => session.TryChangeShuffleActiveAsync(on)?,
        Act::Repeat(repeat) => session.TryChangeAutoRepeatModeAsync(match repeat {
            Repeat::Off => RepeatMode::None,
            Repeat::One => RepeatMode::Track,
            Repeat::All => RepeatMode::List,
        })?,
    };
    wait(CONTROL, |done| asked.when(done))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn zero_playback_rate_pauses_a_playing_session_while_buffering() {
        assert_eq!(effective_playback(Playback::Playing, 0.0), Playback::Paused);
        assert_eq!(effective_playback(Playback::Playing, 1.0), Playback::Playing);
        assert_eq!(effective_playback(Playback::Playing, 1.5), Playback::Playing);
        assert_eq!(effective_playback(Playback::Paused, 0.0), Playback::Paused);
        assert_eq!(effective_playback(Playback::Stopped, 0.0), Playback::Stopped);
    }
}
