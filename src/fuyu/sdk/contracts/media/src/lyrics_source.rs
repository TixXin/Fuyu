//! `lyrics.source/v1`: how other plugins add a place to get lyrics from. The lyrics plugin provides
//! it: put a source, watch [`LyricsSourceV1::asked`] and answer each question with
//! [`LyricsSource::answer`]. The event goes to every plugin that watches it, so it names the
//! source it is for.

use fuyu_api::service;
use serde::{Deserialize, Serialize};

pub use crate::media::Song;

/// The service name.
pub const SERVICE: &str = "lyrics.source/v1";
/// The most sources all plugins together can add.
pub const MAX_SOURCES: usize = 16;
/// How long a question waits for its answer.
pub const ANSWER_SECONDS: u32 = 10;
/// The largest file one answer holds, in bytes.
pub const MAX_BYTES: usize = 512 * 1024;

/// Add a source, or change it.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[non_exhaustive]
pub struct Put {
    /// Lower case letters, digits, `.`, `_` and `-`, at most 63; one plugin's ids do not clash
    /// with another's.
    pub id: String,
    /// The name shown to the user.
    #[serde(default)]
    pub name: String,
    /// Asked before the built-in sources instead of after them.
    #[serde(default)]
    pub first: bool,
}

impl Put {
    pub fn new(id: String) -> Self {
        Self { id, ..Self::default() }
    }
}

fuyu_api::setters!(Put { with_name => name: String, with_first => first: bool });

/// One source of the calling plugin.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[non_exhaustive]
pub struct Id {
    /// Its id.
    pub id: String,
}

impl Id {
    pub const fn new(id: String) -> Self {
        Self { id }
    }
}

/// Find the words of a song.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
#[non_exhaustive]
pub struct Asked {
    /// The plugin that has to answer.
    pub plugin: String,
    /// Its source.
    pub id: String,
    /// Names the question in the answer.
    pub ask: u64,
    /// The song.
    pub song: Song,
}

impl Asked {
    pub fn new() -> Self {
        Self::default()
    }
}

fuyu_api::setters!(Asked {
    with_plugin => plugin: String,
    with_id => id: String,
    with_ask => ask: u64,
    with_song => song: Song,
});

/// How the text of an answer is written.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
#[non_exhaustive]
pub enum Format {
    /// LRC, with or without a time for each word.
    #[default]
    Lrc,
    /// TTML, as Apple Music and AMLL write it.
    Ttml,
    #[serde(other)]
    Unknown,
}

/// The words of a song as a file.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
#[non_exhaustive]
pub struct Text {
    /// How it is written.
    pub format: Format,
    /// The file, at most [`MAX_BYTES`] with the translation.
    pub text: String,
    /// A translation as LRC with the same times; empty without one.
    pub translation: String,
}

impl Text {
    pub fn new() -> Self {
        Self::default()
    }
}

fuyu_api::setters!(Text {
    with_format => format: Format,
    with_text => text: String,
    with_translation => translation: String,
});

/// What came of a question.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[non_exhaustive]
pub struct Answer {
    /// The question.
    pub ask: u64,
    /// The words; none when this source does not have them.
    pub found: Option<Text>,
}

impl Answer {
    pub fn new(ask: u64) -> Self {
        Self { ask, ..Self::default() }
    }
}

fuyu_api::setters!(Answer { with_found => found: Option<Text> });

service! {
    /// Lyrics from plugins.
    pub trait LyricsSource as LyricsSourceV1 = "lyrics.source/v1" {
        /// Add a source, or change it.
        async fn put(Put) -> ();
        /// Take a source away; whether there was one.
        async fn remove(Id) -> bool;
        /// Answer a question. An answer nobody waits for any more does nothing.
        async fn answer(Answer) -> ();
        /// A song is looked for.
        event asked -> Asked;
    }
}
