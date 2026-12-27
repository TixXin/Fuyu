use fuyu_contracts_media::media::Can;
use fuyu_system_sound::media_session::{Playback, Session, Timeline};

use crate::players::{Custom, is_browser, name, names_process};
use crate::sounds::Sounds;
use crate::titles::{clean, parse};

pub const SOUND: &str = "sound:";

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub enum Route {
    Session(String),
    Keys,
    #[default]
    Nothing,
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Source {
    pub id: String,
    pub app: String,
    pub name: String,
    pub browser: bool,
    pub playing: bool,
    pub title: String,
    pub artist: String,
    pub album: String,
    pub track: Option<String>,
    pub timeline: Option<Timeline>,
    pub can: Can,
    pub artwork: Option<u32>,
    pub route: Route,
}

impl Source {
    pub fn song(&self) -> String {
        if self.title.is_empty() {
            return String::new();
        }
        format!("{}\u{1f}{}\u{1f}{}\u{1f}{}", self.title, self.artist, self.album, self.track.as_deref().unwrap_or_default())
    }

    pub fn cover_key(&self) -> Option<String> {
        self.artwork.map(|version| format!("{}\u{1f}{version}\u{1f}{}", self.id, self.song()))
    }

    fn of_session(session: &Session, custom: &[Custom], locale: &str) -> Self {
        let app = session.app.as_str();
        let name = name(app, custom, locale);
        let track = clean(&session.track.title, &session.track.artist, app, &name);
        let can = session.can;
        Self {
            id: session.id.clone(),
            app: app.to_owned(),
            browser: is_browser(app),
            playing: session.playback == Playback::Playing,
            title: track.title,
            artist: track.artist,
            album: session.track.album.trim().to_owned(),
            track: session.track.id.clone(),
            timeline: session.timeline,
            can: Can::new().with_play_pause(can.play_pause).with_next(can.next).with_previous(can.previous).with_seek(can.seek),
            artwork: session.artwork.then_some(session.artwork_version),
            route: Route::Session(session.id.clone()),
            name,
        }
    }
}

pub fn sources(sessions: &[Session], sounds: &Sounds, custom: &[Custom], locale: &str) -> Vec<Source> {
    let mut found: Vec<Source> = sessions.iter().map(|session| Source::of_session(session, custom, locale)).collect();
    let alone = sessions.is_empty() && sounds.players.len() == 1;
    for sound in &sounds.players {
        let name = name(&sound.app, custom, locale);
        if sessions.iter().any(|session| names_process(&session.app, &sound.app)) || found.iter().any(|source| source.name == name) {
            continue;
        }
        let track = parse(&sound.window, &sound.app, &name).unwrap_or_default();
        found.push(Source {
            id: format!("{SOUND}{}", sound.app.to_ascii_lowercase()),
            app: sound.app.clone(),
            name,
            playing: sound.audible,
            title: track.title,
            artist: track.artist,
            can: Can::new().with_play_pause(alone).with_next(alone).with_previous(alone).with_seek(false),
            route: if alone { Route::Keys } else { Route::Nothing },
            ..Source::default()
        });
    }
    found
}
