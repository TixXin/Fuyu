use std::sync::{Mutex, MutexGuard, PoisonError};

use fuyu_api::{BoxFuture, Caller, Failure};

use super::{
    Artwork, Key, MediaSession, Playback, Press, Seek, Session, Sessions, SetRepeat, SetShuffle,
    Sounding, Target,
};

type Answer<'a, T> = BoxFuture<'a, Result<T, Failure>>;

/// What a plugin asked a [`FakeMediaSession`] to do.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Done {
    /// Play or pause this session.
    PlayPause(String),
    /// The next song of this session.
    Next(String),
    /// The previous song of this session.
    Previous(String),
    /// Jump within this session's song, to this many milliseconds.
    Seek(String, u64),
    /// Shuffle of this session.
    Shuffle(String, bool),
    /// Repeat of this session.
    Repeat(SetRepeat),
    /// A media key.
    Press(Key),
}

#[derive(Default)]
struct Held {
    sessions: Sessions,
    sounding: Vec<Sounding>,
    artwork: Option<Artwork>,
    done: Vec<Done>,
}

/// Players for plugin tests: nothing plays and nothing is controlled.
#[derive(Default)]
pub struct FakeMediaSession(Mutex<Held>);

impl FakeMediaSession {
    /// The players there are from here on.
    pub fn set(&self, sessions: Vec<Session>) {
        self.lock().sessions = Sessions {
            sessions,
            known: true,
        };
    }

    /// The system can no longer be asked.
    pub fn lose(&self) {
        self.lock().sessions = Sessions::default();
    }

    /// The programs that make sound without a session.
    pub fn set_sounding(&self, sounding: Vec<Sounding>) {
        self.lock().sounding = sounding;
    }

    /// The cover every session has from here on.
    pub fn set_artwork(&self, artwork: Option<Artwork>) {
        self.lock().artwork = artwork;
    }

    /// Everything asked for so far, in order.
    pub fn done(&self) -> Vec<Done> {
        self.lock().done.clone()
    }

    fn lock(&self) -> MutexGuard<'_, Held> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn with(
        &self,
        id: &str,
        change: impl FnOnce(&mut Session) -> Option<Done>,
    ) -> Result<(), Failure> {
        let mut held = self.lock();
        let found = held.sessions.sessions.iter_mut().find(|one| one.id == id);
        let session =
            found.ok_or_else(|| Failure::new(Failure::NOT_FOUND, "the player is gone"))?;
        let done = change(session).ok_or_else(|| {
            Failure::new(Failure::UNSUPPORTED, "the player does not take this button")
        })?;
        held.done.push(done);
        Ok(())
    }
}

fn ready<'a, T: Send + 'a>(result: Result<T, Failure>) -> Answer<'a, T> {
    Box::pin(async move { result })
}

impl MediaSession for FakeMediaSession {
    fn sessions(&self, _caller: Caller, _request: ()) -> Answer<'_, Sessions> {
        ready(Ok(self.lock().sessions.clone()))
    }

    fn sounding(&self, _caller: Caller, _request: ()) -> Answer<'_, Vec<Sounding>> {
        ready(Ok(self.lock().sounding.clone()))
    }

    fn artwork(&self, _caller: Caller, request: Target) -> Answer<'_, Option<Artwork>> {
        let held = self.lock();
        let there = held
            .sessions
            .sessions
            .iter()
            .any(|one| one.id == request.id);
        let artwork = held.artwork.clone();
        ready(if there {
            Ok(artwork)
        } else {
            Err(Failure::new(Failure::NOT_FOUND, "the player is gone"))
        })
    }

    fn play_pause(&self, _caller: Caller, request: Target) -> Answer<'_, ()> {
        ready(self.with(&request.id, |session| {
            if !session.can.play_pause {
                return None;
            }
            session.playback = match session.playback {
                Playback::Playing => Playback::Paused,
                Playback::Paused | Playback::Stopped => Playback::Playing,
            };
            Some(Done::PlayPause(request.id.clone()))
        }))
    }

    fn next(&self, _caller: Caller, request: Target) -> Answer<'_, ()> {
        ready(self.with(&request.id, |session| {
            session.can.next.then(|| Done::Next(request.id.clone()))
        }))
    }

    fn previous(&self, _caller: Caller, request: Target) -> Answer<'_, ()> {
        ready(self.with(&request.id, |session| {
            session
                .can
                .previous
                .then(|| Done::Previous(request.id.clone()))
        }))
    }

    fn seek(&self, _caller: Caller, request: Seek) -> Answer<'_, ()> {
        ready(self.with(&request.id, |session| {
            let can = session.can.seek;
            can.then(|| Done::Seek(request.id.clone(), request.position_ms))
        }))
    }

    fn shuffle(&self, _caller: Caller, request: SetShuffle) -> Answer<'_, ()> {
        ready(self.with(&request.id, |session| {
            session
                .can
                .shuffle
                .then(|| Done::Shuffle(request.id.clone(), request.on))
        }))
    }

    fn repeat(&self, _caller: Caller, request: SetRepeat) -> Answer<'_, ()> {
        ready(self.with(&request.id, |session| {
            session.can.repeat.then(|| Done::Repeat(request.clone()))
        }))
    }

    fn press(&self, _caller: Caller, request: Press) -> Answer<'_, ()> {
        self.lock().done.push(Done::Press(request.key));
        ready(Ok(()))
    }
}
