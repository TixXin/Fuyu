//! `media-session/v1`: what the players on this computer are playing, and the buttons to control it.
//!
//! [`MediaSessionV1::sessions`] is sent when something happened: another song, play, pause, a jump.
//! While a song simply plays on nothing is sent; work out the position from [`Timeline`].

mod fake;

use fuyu_api::service;
use serde::{Deserialize, Serialize};

pub use fake::{Done, FakeMediaSession};

/// The service name.
pub const SERVICE: &str = "media-session/v1";
/// The largest cover, in bytes.
pub const MAX_ARTWORK: u64 = 4 * 1024 * 1024;

/// Whether a player plays.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Playback {
    /// Playing.
    Playing,
    /// Paused.
    Paused,
    /// Stopped, or the player does not say.
    #[default]
    Stopped,
}

/// What a player plays, as the player tells it.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct Track {
    /// The title; some players put the artist in here too.
    pub title: String,
    /// The artist.
    pub artist: String,
    /// The album.
    pub album: String,
    /// The player's own number of the song, when it tells one.
    pub id: Option<String>,
}

/// Where the song is. At a later moment it is at `position + (moment - at) * rate` while playing.
#[derive(Debug, Clone, Copy, Default, PartialEq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct Timeline {
    /// Milliseconds from the start of the song.
    pub position_ms: u64,
    /// When it was there, milliseconds since the Unix epoch.
    pub at_ms: i64,
    /// How long the song is; 0 when unknown.
    pub duration_ms: u64,
    /// How fast it plays; 1 is normal.
    pub rate: f64,
}

/// What a player takes. A button for anything else should be greyed out.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct Can {
    /// Play and pause.
    pub play_pause: bool,
    /// The next song.
    pub next: bool,
    /// The previous song.
    pub previous: bool,
    /// Jump within the song.
    pub seek: bool,
    /// Turn shuffle on and off.
    pub shuffle: bool,
    /// Change what is repeated.
    pub repeat: bool,
}

/// What starts over at the end.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Repeat {
    /// Nothing.
    #[default]
    Off,
    /// The song.
    One,
    /// The list.
    All,
}

/// One player.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct Session {
    /// Names it in the calls below, for as long as it is there.
    pub id: String,
    /// The program as the system names it: an application id or program file on Windows, a bundle id
    /// on a Mac. Empty when the system does not tell; control such a session with care.
    pub app: String,
    /// The system would send the media keys to this one.
    pub current: bool,
    /// Whether it plays.
    pub playback: Playback,
    /// The song.
    pub track: Track,
    /// Where the song is; none when the player does not tell.
    pub timeline: Option<Timeline>,
    /// Which buttons work.
    pub can: Can,
    /// Whether shuffle is on; none when the player does not tell.
    pub shuffle: Option<bool>,
    /// What is repeated; none when the player does not tell.
    pub repeat: Option<Repeat>,
    /// It has a cover to ask for.
    pub artwork: bool,
    /// Another number whenever the cover is another picture, also while the song stays the same: ask
    /// for it again then. 0 without a cover.
    pub artwork_version: u32,
}

/// Every player there is.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct Sessions {
    /// The players, in the order of the system.
    pub sessions: Vec<Session>,
    /// False while the system could not be asked. The list is empty then, which does not mean that
    /// the players are gone.
    pub known: bool,
}

/// A program that makes sound and has no session. Its window title often holds the song.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct Sounding {
    /// The process, as `windows/v1` names it.
    pub pid: u32,
    /// The program file, such as `cloudmusic.exe`, or the bundle id on a Mac.
    pub program: String,
    /// It made a sound within the last seconds; otherwise it only holds an output open.
    pub audible: bool,
}

/// Which player to control.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Target {
    /// The session. It fails with `not-found` when that one is gone, and never controls another.
    pub id: String,
}

/// Jump within the song.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct Seek {
    /// The session.
    pub id: String,
    /// Milliseconds from the start of the song.
    pub position_ms: u64,
}

/// Turn shuffle on or off.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct SetShuffle {
    /// The session.
    pub id: String,
    /// Whether it is on.
    pub on: bool,
}

/// Change what is repeated.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct SetRepeat {
    /// The session.
    pub id: String,
    /// What to repeat.
    pub repeat: Repeat,
}

/// A media key. It goes to whichever player the system picks.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Key {
    /// Play or pause.
    PlayPause,
    /// The next song.
    Next,
    /// The previous song.
    Previous,
}

/// Press a media key.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct Press {
    /// The key.
    pub key: Key,
}

/// The cover of a song.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Artwork {
    /// The picture in `blob/v1`, yours to release. Asking again for the same song answers a new one.
    pub blob: u64,
    /// Its size in bytes, at most [`MAX_ARTWORK`].
    pub size: u64,
}

service! {
    /// Read and control the players on this computer. A call the player refuses fails with
    /// `unsupported`.
    pub trait MediaSession as MediaSessionV1 = "media-session/v1" {
        /// Every player now.
        async fn sessions(()) -> Sessions;
        /// Programs that make sound and have no session. Ask only when it matters, it takes a look
        /// at every sound output.
        async fn sounding(()) -> Vec<Sounding>;
        /// The cover of the song a session plays; none when it has none.
        async fn artwork(Target) -> Option<Artwork>;
        /// Play or pause.
        async fn play_pause(Target) -> ();
        /// The next song.
        async fn next(Target) -> ();
        /// The previous song.
        async fn previous(Target) -> ();
        /// Jump within the song.
        async fn seek(Seek) -> ();
        /// Turn shuffle on or off.
        async fn shuffle(SetShuffle) -> ();
        /// Change what is repeated.
        async fn repeat(SetRepeat) -> ();
        /// Press a media key, for a player without a session.
        async fn press(Press) -> ();
        /// Every player, sent again whenever something about one changed.
        state sessions -> Sessions;
    }
}
