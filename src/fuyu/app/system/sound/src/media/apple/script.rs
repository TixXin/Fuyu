use std::{result::Result as Answer, sync::Arc, time::Duration};

use app_system_base::{Error, clock::wall_ms};
use fuyu_system_sound::media_session::{Can, Playback, Track};

use super::{
    super::{Act, Found, Players, Playing, Reported, Song, Trouble},
    Tools, child,
};

const ANSWER: Duration = Duration::from_millis(1_200);
const NOT_ALLOWED: &str = "-1743";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Player {
    Music,
    Spotify,
}

impl Player {
    const ALL: [Self; 2] = [Self::Music, Self::Spotify];

    fn name(self) -> &'static str {
        match self {
            Self::Music => "Music",
            Self::Spotify => "Spotify",
        }
    }

    fn app(self) -> &'static str {
        match self {
            Self::Music => "com.apple.Music",
            Self::Spotify => "com.spotify.client",
        }
    }

    fn key(self) -> u64 {
        match self {
            Self::Music => u64::MAX,
            Self::Spotify => u64::MAX - 1,
        }
    }

    fn duration_ms(self, told: f64) -> u64 {
        match self {
            Self::Music => (told * 1000.0) as u64,
            Self::Spotify => told as u64,
        }
    }

    fn question(self) -> String {
        let name = self.name();
        format!(
            "if application \"{name}\" is running then\n\
             tell application \"{name}\"\n\
             if player state is stopped then return \"\"\n\
             set t to current track\n\
             return (player state as text) & tab & (name of t) & tab & (artist of t) & tab & \
             (album of t) & tab & (duration of t) & tab & (player position)\n\
             end tell\n\
             end if\n\
             return \"\""
        )
    }
}

#[derive(Debug, Clone, PartialEq)]
pub(super) struct Told {
    pub(super) player: Player,
    pub(super) track: Track,
    pub(super) playing: bool,
    pub(super) timeline: Reported,
}

pub(super) fn parse(player: Player, answer: &str, now: i64) -> Option<Told> {
    let parts: Vec<&str> = answer.trim_end_matches(['\r', '\n']).split('\t').collect();
    let [state, title, artist, album, duration, position] = parts.as_slice() else {
        return None;
    };
    let number = |text: &str| {
        let number = text.trim().replace(',', ".").parse::<f64>().ok();
        number
            .filter(|number| number.is_finite() && *number >= 0.0)
            .unwrap_or_default()
    };
    if title.trim().is_empty() {
        return None;
    }
    Some(Told {
        player,
        track: Track::new()
            .with_title(title.trim().to_owned())
            .with_artist(artist.trim().to_owned())
            .with_album(album.trim().to_owned())
            .with_id(None),
        playing: state.trim() == "playing",
        timeline: Reported {
            position_ms: (number(position) * 1000.0) as u64,
            duration_ms: player.duration_ms(number(duration)),
            at_ms: Some(now),
        },
    })
}

pub(super) struct Scripts {
    tools: Arc<dyn Tools>,
    told: Vec<Told>,
}

impl Scripts {
    pub(super) fn new(tools: Arc<dyn Tools>) -> Self {
        Self {
            tools,
            told: Vec::new(),
        }
    }

    fn find(&self, key: u64) -> Answer<&Told, Trouble> {
        self.told
            .iter()
            .find(|told| told.player.key() == key)
            .ok_or_else(|| Trouble::Refused(Error::not_found("the player is gone")))
    }
}

impl Players for Scripts {
    fn list(&mut self) -> Answer<Vec<Found>, Trouble> {
        self.told.clear();
        let mut denied = None;
        for player in Player::ALL {
            match child::run(self.tools.script(&player.question()), ANSWER) {
                Ok(answer) => self.told.extend(parse(player, &answer, wall_ms())),
                Err(message) if message.contains(NOT_ALLOWED) => {
                    denied.get_or_insert(message);
                }
                Err(_) => {}
            }
        }
        if self.told.is_empty()
            && let Some(message) = denied
        {
            return Err(Trouble::Lost(message));
        }
        let playing = self.told.iter().position(|told| told.playing).unwrap_or(0);
        let found = self.told.iter().enumerate().map(|(index, told)| Found {
            key: told.player.key(),
            app: told.player.app().to_owned(),
            current: index == playing,
        });
        Ok(found.collect())
    }

    fn song(&mut self, key: u64) -> Answer<Song, Trouble> {
        let told = self.find(key)?;
        Ok(Song {
            track: told.track.clone(),
            artwork: false,
        })
    }

    fn playing(&mut self, key: u64) -> Answer<Playing, Trouble> {
        let told = self.find(key)?;
        Ok(Playing {
            playback: if told.playing {
                Playback::Playing
            } else {
                Playback::Paused
            },
            can: Can::new()
                .with_play_pause(true)
                .with_next(true)
                .with_previous(true)
                .with_seek(told.timeline.duration_ms > 0)
                .with_shuffle(false)
                .with_repeat(false),
            shuffle: None,
            repeat: None,
            rate: 1.0,
            timeline: Some(told.timeline),
        })
    }

    fn picture(&mut self, _: u64) -> Answer<Option<Vec<u8>>, Trouble> {
        Ok(None)
    }

    fn act(&mut self, key: u64, act: Act) -> Answer<bool, Trouble> {
        let name = self.find(key)?.player.name();
        let verb = match act {
            Act::PlayPause => "playpause".to_owned(),
            Act::Next => "next track".to_owned(),
            Act::Previous => "previous track".to_owned(),
            Act::Seek(to) => format!("set player position to {:.3}", to as f64 / 1000.0),
            Act::Shuffle(_) | Act::Repeat(_) => return Ok(false),
        };
        let told = self
            .tools
            .script(&format!("tell application \"{name}\" to {verb}"));
        child::run(told, ANSWER)
            .map(|_| true)
            .map_err(|message| {
                if message.contains(NOT_ALLOWED) {
                    Trouble::Refused(Error::os_permission("automation", message))
                } else {
                    Trouble::Refused(Error::failed(message))
                }
            })
    }

    fn silent(&self) -> bool {
        true
    }
}
