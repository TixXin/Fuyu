//! `lyrics/v1`: the words of a song with their times, from the lyrics plugin.

use fuyu_api::service;
use serde::{Deserialize, Serialize};

pub use crate::media::Song;

/// The service name.
pub const SERVICE: &str = "lyrics/v1";

/// Look for the words of a song.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Lookup {
    /// The song; a title is needed.
    pub song: Song,
    /// The program that plays it, as `media/v1` names it; empty when unknown.
    pub app: String,
    /// Do not go online, whatever the user's settings say. The settings alone decide otherwise.
    pub offline: bool,
}

/// One word, or one part of a word that is sung on its own.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct Word {
    /// The letters, with the space behind them.
    pub text: String,
    /// When it begins, milliseconds from the start of the song.
    pub from_ms: u64,
    /// When it ends.
    pub until_ms: u64,
}

/// One line.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct Line {
    /// When it begins, milliseconds from the start of the song.
    pub from_ms: u64,
    /// When it ends; none when only the next line ends it.
    pub until_ms: Option<u64>,
    /// The words.
    pub text: String,
    /// The same words with their times; empty when only the line has one.
    pub words: Vec<Word>,
    /// A translation.
    pub translation: String,
}

/// The words of a song.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Lyrics {
    /// Which source they come from, an [`Source::id`].
    pub source: String,
    /// The lines, by time.
    pub lines: Vec<Line>,
}

/// Where words can come from.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Source {
    /// Its id, such as `local` or `lrclib`; one a plugin added has the plugin's id in front.
    pub id: String,
    /// Its name, in the language of the user.
    pub name: String,
    /// It is asked at present.
    pub on: bool,
}

service! {
    /// Words of songs.
    pub trait LyricsService as LyricsV1 = "lyrics/v1" {
        /// The words of a song; none when no source has them. Fails with `unreachable` when a
        /// source could not be asked and no other had them.
        async fn lookup(Lookup) -> Option<Lyrics>, within 60;
        /// Where words can come from, in the order they are asked.
        async fn sources(()) -> Vec<Source>;
        /// The words of the song that plays; none while there are none.
        state now -> Option<Lyrics>;
    }
}
