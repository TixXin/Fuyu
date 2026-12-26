use std::{
    collections::BTreeSet,
    hash::{DefaultHasher, Hash, Hasher},
};

use fuyu_system_sound::media_session::{Playback, Session, Sessions};

use super::{Found, Players, Signal, Trouble, names::Names, sounding::Own, timeline::Clock};

#[derive(Debug, Default)]
pub(super) struct Stale {
    pub(super) everything: bool,
    pub(super) sessions: bool,
    songs: BTreeSet<u64>,
    playing: BTreeSet<u64>,
    pub(super) lost: bool,
}

impl Stale {
    pub(super) fn everything() -> Self {
        Self {
            everything: true,
            ..Self::default()
        }
    }

    pub(super) fn sessions() -> Self {
        Self {
            sessions: true,
            ..Self::default()
        }
    }

    pub(super) fn add(&mut self, signal: Signal) {
        match signal {
            Signal::Sessions => self.sessions = true,
            Signal::Song(key) => {
                self.songs.insert(key);
            }
            Signal::Playing(key) => {
                self.playing.insert(key);
            }
            Signal::Lost => self.lost = true,
        }
    }

    pub(super) fn is_empty(&self) -> bool {
        !self.everything
            && !self.sessions
            && !self.lost
            && self.songs.is_empty()
            && self.playing.is_empty()
    }
}

#[derive(Default)]
struct Entry {
    key: u64,
    session: Session,
    clock: Clock,
    picture: Option<u64>,
}

pub(super) struct Board {
    own: Own,
    names: Names,
    entries: Vec<Entry>,
}

impl Board {
    pub(super) fn new(own: Own, names: Names) -> Self {
        Self {
            own,
            names,
            entries: Vec::new(),
        }
    }

    pub(super) fn names(&self) -> &Names {
        &self.names
    }

    pub(super) fn key(&self, id: &str) -> Option<u64> {
        let entry = self.entries.iter().find(|entry| entry.session.id == id)?;
        Some(entry.key)
    }

    pub(super) fn session(&self, id: &str) -> Option<&Session> {
        let entry = self.entries.iter().find(|entry| entry.session.id == id)?;
        Some(&entry.session)
    }

    pub(super) fn sessions(&self) -> Sessions {
        Sessions::new()
            .with_sessions(self
                .entries
                .iter()
                .map(|entry| entry.session.clone())
                .collect())
            .with_known(true)
    }

    pub(super) fn refresh(
        &mut self,
        players: &mut dyn Players,
        stale: &Stale,
        now: i64,
        mut version: impl FnMut() -> u32,
    ) -> Result<(), Trouble> {
        let mut renewed = BTreeSet::new();
        if stale.everything || stale.sessions || self.names_someone_else(stale) {
            renewed = self.take_list(players)?;
        }
        for entry in &mut self.entries {
            let renewed = renewed.contains(&entry.key);
            let told = stale.songs.contains(&entry.key);
            let read_song = stale.everything || renewed || told;
            let mut new_song = false;
            if read_song {
                new_song = entry.read_song(players, told, &mut version)?;
                self.names.remember(&entry.session.id, &entry.session.track);
            }
            if read_song || stale.playing.contains(&entry.key) {
                entry.read_playing(players, new_song, now)?;
            }
        }
        Ok(())
    }

    fn names_someone_else(&self, stale: &Stale) -> bool {
        stale
            .songs
            .iter()
            .chain(&stale.playing)
            .any(|key| !self.entries.iter().any(|entry| entry.key == *key))
    }

    fn take_list(&mut self, players: &mut dyn Players) -> Result<BTreeSet<u64>, Trouble> {
        let mut found: Vec<Found> = players.list()?;
        found.retain(|one| !self.own.is(&one.app));
        let ids = self.names.assign(&found, |key| {
            players.song(key).map(|song| song.track).unwrap_or_default()
        });
        let mut before = std::mem::take(&mut self.entries);
        let mut renewed = BTreeSet::new();
        for (one, id) in found.into_iter().zip(ids) {
            let mut entry = before
                .iter()
                .position(|entry| entry.session.id == id)
                .map(|index| before.swap_remove(index))
                .unwrap_or_default();
            if entry.session.id.is_empty() || entry.key != one.key {
                renewed.insert(one.key);
            }
            entry.key = one.key;
            entry.session.id = id;
            entry.session.app = one.app;
            entry.session.current = one.current;
            self.entries.push(entry);
        }
        Ok(renewed)
    }
}

impl Entry {
    fn read_song(
        &mut self,
        players: &mut dyn Players,
        told: bool,
        version: &mut impl FnMut() -> u32,
    ) -> Result<bool, Trouble> {
        let song = match players.song(self.key) {
            Ok(song) => song,
            Err(Trouble::Refused(_)) => return Ok(false),
            Err(lost) => return Err(lost),
        };
        let another = song.track != self.session.track;
        if !song.artwork {
            self.picture = None;
            self.session.artwork_version = 0;
        } else if another || !self.session.artwork {
            self.picture = None;
            self.session.artwork_version = version();
        } else if told {
            let picture = match players.picture(self.key) {
                Ok(picture) => picture.map(|bytes| fingerprint(&bytes)),
                Err(Trouble::Refused(_)) => None,
                Err(lost) => return Err(lost),
            };
            if picture.is_some() && picture != self.picture {
                self.picture = picture;
                self.session.artwork_version = version();
            }
        }
        self.session.artwork = song.artwork;
        self.session.track = song.track;
        Ok(another)
    }

    fn read_playing(
        &mut self,
        players: &mut dyn Players,
        new_song: bool,
        now: i64,
    ) -> Result<(), Trouble> {
        let playing = match players.playing(self.key) {
            Ok(playing) => playing,
            Err(Trouble::Refused(_)) => return Ok(()),
            Err(lost) => return Err(lost),
        };
        self.session.playback = playing.playback;
        self.session.can = playing.can;
        self.session.shuffle = playing.shuffle;
        self.session.repeat = playing.repeat;
        self.session.timeline = self.clock.hear(
            playing.timeline,
            playing.playback == Playback::Playing,
            playing.rate,
            new_song,
            now,
        );
        Ok(())
    }
}

fn fingerprint(bytes: &[u8]) -> u64 {
    let mut hasher = DefaultHasher::new();
    bytes.hash(&mut hasher);
    hasher.finish()
}
