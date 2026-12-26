//! `media/v1`: the song that plays, as the music plugin sees it: one player picked out of all that
//! are there, with its proper name and a cleaned up title. The raw sessions are `media-session/v1`.

use fuyu_api::service;
use serde::{Deserialize, Serialize};

/// The service name.
pub const SERVICE: &str = "media/v1";
/// How long a cover is lent by [`Media::cover`].
pub const COVER_SECONDS: u32 = 3_600;

/// A player.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
#[non_exhaustive]
pub struct Player {
    /// Names it in the calls below, for as long as it is there.
    pub id: String,
    /// Its name, in the language of the user.
    pub name: String,
    /// The program: an application id or program file on Windows, a bundle id on a Mac.
    pub app: String,
    /// It is a browser.
    pub browser: bool,
    /// It plays.
    pub playing: bool,
}

impl Player {
    pub fn new() -> Self {
        Self::default()
    }
}

fuyu_api::setters!(Player {
    with_id => id: String,
    with_name => name: String,
    with_app => app: String,
    with_browser => browser: bool,
    with_playing => playing: bool,
});

/// A song.
#[derive(Debug, Clone, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
#[non_exhaustive]
pub struct Song {
    /// The title.
    pub title: String,
    /// The artist; empty when unknown.
    pub artist: String,
    /// The album; empty when unknown.
    pub album: String,
    /// How long it is; 0 when unknown.
    pub duration_ms: u64,
    /// The player's own number of the song, when it tells one.
    pub track: Option<String>,
}

impl Song {
    pub fn new() -> Self {
        Self::default()
    }
}

fuyu_api::setters!(Song {
    with_title => title: String,
    with_artist => artist: String,
    with_album => album: String,
    with_duration_ms => duration_ms: u64,
    with_track => track: Option<String>,
});

/// Where a position comes from.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
#[non_exhaustive]
pub enum Clock {
    /// The player tells it.
    #[default]
    Player,
    /// The player tells none; the plugin counts from when the song began.
    Counted,
    #[serde(other)]
    Unknown,
}

/// Where the song is. At a later moment it is at `position + (moment - at) * rate` while playing.
#[derive(Debug, Clone, Copy, Default, PartialEq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
#[non_exhaustive]
pub struct Place {
    /// Milliseconds from the start of the song.
    pub position_ms: u64,
    /// When it was there, milliseconds since the Unix epoch.
    pub at_ms: i64,
    /// How fast it plays; 1 is normal.
    pub rate: f64,
    /// Where this comes from.
    pub clock: Clock,
    /// Of a [`Clock::Counted`] one: the plugin saw the song begin, or was told the position since.
    /// While it is false the position may be far off.
    pub from_start: bool,
}

impl Place {
    pub fn new() -> Self {
        Self::default()
    }
}

fuyu_api::setters!(Place {
    with_position_ms => position_ms: u64,
    with_at_ms => at_ms: i64,
    with_rate => rate: f64,
    with_clock => clock: Clock,
    with_from_start => from_start: bool,
});

impl Place {
    /// The position at a moment, within a song of `duration_ms`; 0 for an unknown length.
    pub fn at(&self, now_ms: i64, playing: bool, duration_ms: u64) -> u64 {
        let gone = if playing {
            now_ms.saturating_sub(self.at_ms).max(0)
        } else {
            0
        };
        let moved = (gone as f64 * self.rate.max(0.0)) as u64;
        let position = self.position_ms.saturating_add(moved);
        if duration_ms == 0 {
            position
        } else {
            position.min(duration_ms)
        }
    }
}

/// Which buttons work.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
#[non_exhaustive]
pub struct Can {
    /// Play and pause.
    pub play_pause: bool,
    /// The next song.
    pub next: bool,
    /// The previous song.
    pub previous: bool,
    /// Jump within the song.
    pub seek: bool,
}

impl Can {
    pub fn new() -> Self {
        Self::default()
    }
}

fuyu_api::setters!(Can {
    with_play_pause => play_pause: bool,
    with_next => next: bool,
    with_previous => previous: bool,
    with_seek => seek: bool,
});

/// What is playing.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
#[non_exhaustive]
pub struct Now {
    /// The player shown; none when there is no player.
    pub player: Option<Player>,
    /// The song; none when the player does not tell one.
    pub song: Option<Song>,
    /// Where the song is.
    pub place: Place,
    /// Which buttons work.
    pub can: Can,
    /// There is a cover to ask for.
    pub cover: bool,
}

impl Now {
    pub fn new() -> Self {
        Self::default()
    }
}

fuyu_api::setters!(Now {
    with_player => player: Option<Player>,
    with_song => song: Option<Song>,
    with_place => place: Place,
    with_can => can: Can,
    with_cover => cover: bool,
});

/// Which player; the one shown when empty.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
#[non_exhaustive]
pub struct Target {
    /// The player. It fails with `not-found` when that one is gone, and never controls another.
    pub player: Option<String>,
}

impl Target {
    pub fn new() -> Self {
        Self::default()
    }
}

fuyu_api::setters!(Target { with_player => player: Option<String> });

/// Jump within the song.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
#[non_exhaustive]
pub struct Seek {
    /// The player; the one shown when empty.
    pub player: Option<String>,
    /// Milliseconds from the start of the song.
    pub position_ms: u64,
}

impl Seek {
    pub fn new(position_ms: u64) -> Self {
        Self { position_ms, ..Self::default() }
    }
}

fuyu_api::setters!(Seek { with_player => player: Option<String> });

/// The cover of a song, lent to the caller for [`COVER_SECONDS`].
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
#[non_exhaustive]
pub struct Cover {
    /// The picture in `blob/v1`.
    pub blob: u64,
}

impl Cover {
    pub const fn new(blob: u64) -> Self {
        Self { blob }
    }
}

service! {
    /// What is playing, and the buttons for it.
    pub trait Media as MediaV1 = "media/v1" {
        /// What is playing.
        async fn now(()) -> Now;
        /// Every player there is.
        async fn players(()) -> Vec<Player>, items;
        /// Play or pause.
        async fn play_pause(Target) -> ();
        /// The next song.
        async fn next(Target) -> ();
        /// The previous song.
        async fn previous(Target) -> ();
        /// Jump within the song.
        async fn seek(Seek) -> ();
        /// Say where the song is, for a player whose place is [`Clock::Counted`]. Nothing is sent
        /// to the player. Fails with `unsupported` when the player tells its position itself.
        async fn align(Seek) -> ();
        /// The cover of the song that plays; none when it has none.
        async fn cover(()) -> Option<Cover>;
        /// What is playing, sent again on another song, play, pause and a jump, not as time passes.
        state now -> Now;
    }
}
