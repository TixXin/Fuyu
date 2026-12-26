//! `translator/v1`: translate and rewrite text with the service the user chose.

use fuyu_api::service;
use serde::{Deserialize, Serialize};

pub use crate::ai::{Choice, Piece};

/// The service name.
pub const SERVICE: &str = "translator/v1";
/// The most characters translated or rewritten at once.
pub const MAX_CHARS: usize = 5_000;
/// The most characters in [`Rewrite::prompt`].
pub const MAX_PROMPT: usize = 2_000;

/// Text to translate.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
#[non_exhaustive]
pub struct Translate {
    /// The text.
    pub text: String,
    /// `auto`, or languages such as `en-zh` and `auto-fr`; see [`crate::direction`]. `auto` turns
    /// Chinese into English and everything else into Chinese, line by line when both are there.
    pub direction: String,
    /// Another service than the user's choice.
    pub choice: Option<Choice>,
}

impl Translate {
    pub fn new(text: String) -> Self {
        Self { text, ..Self::default() }
    }
}

fuyu_api::setters!(Translate { with_direction => direction: String, with_choice => choice: Option<Choice> });

impl Default for Translate {
    fn default() -> Self {
        Self { text: String::new(), direction: crate::direction::AUTO.to_owned(), choice: None }
    }
}

/// A translation.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
#[non_exhaustive]
pub struct Translated {
    /// The translation.
    pub text: String,
    /// The id of the service that made it.
    pub engine: String,
}

impl Translated {
    pub fn new() -> Self {
        Self::default()
    }
}

fuyu_api::setters!(Translated { with_text => text: String, with_engine => engine: String });

/// What to do with a text.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
#[non_exhaustive]
pub enum Task {
    /// The main points, in the language of the text.
    #[default]
    Summarize,
    /// The same, written better.
    Polish,
    /// Only spelling and grammar.
    Grammar,
    /// Chinese into English, anything else into Chinese, in pieces.
    Translate,
    /// What [`Rewrite::prompt`] says.
    Custom,
    #[serde(other)]
    Unknown,
}

/// Text to rewrite.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
#[non_exhaustive]
pub struct Rewrite {
    /// The text.
    pub text: String,
    /// What to do with it.
    pub task: Task,
    /// The instruction of [`Task::Custom`].
    pub prompt: Option<String>,
    /// Another service than the user's choice.
    pub choice: Option<Choice>,
}

impl Rewrite {
    pub fn new(text: String, task: Task) -> Self {
        Self { text, task, ..Self::default() }
    }
}

fuyu_api::setters!(Rewrite { with_prompt => prompt: Option<String>, with_choice => choice: Option<Choice> });

/// A name in both languages.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
#[non_exhaustive]
pub struct Name {
    /// Chinese.
    pub zh: String,
    /// English.
    pub en: String,
}

impl Name {
    pub fn new() -> Self {
        Self::default()
    }
}

fuyu_api::setters!(Name { with_zh => zh: String, with_en => en: String });

/// A service that can translate.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
#[non_exhaustive]
pub struct Engine {
    /// Its id.
    pub id: String,
    /// What to call it.
    pub name: Name,
    /// It can be used now: what it needs, such as a key, an address and a model, is set.
    pub ready: bool,
    /// It can also rewrite and answer questions; services added by plugins may only translate.
    pub rewrites: bool,
    /// The plugin that added it; absent for the built-in ones.
    pub plugin: Option<String>,
    /// The model used when a call names none.
    pub model: Option<String>,
}

impl Engine {
    pub fn new() -> Self {
        Self::default()
    }
}

fuyu_api::setters!(Engine {
    with_id => id: String,
    with_name => name: Name,
    with_ready => ready: bool,
    with_rewrites => rewrites: bool,
    with_plugin => plugin: Option<String>,
    with_model => model: Option<String>,
});

/// Every service the user has not switched off.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
#[non_exhaustive]
pub struct Engines {
    /// The built-in ones, then those added by plugins.
    #[serde(deserialize_with = "fuyu_api::read_items")]
    pub engines: Vec<Engine>,
    /// The id of the one that translates when a call names none.
    pub chosen: String,
}

impl Engines {
    pub fn new() -> Self {
        Self::default()
    }
}

fuyu_api::setters!(Engines { with_engines => engines: Vec<Engine>, with_chosen => chosen: String });

service! {
    /// Translate and rewrite text.
    pub trait Translator as TranslatorV1 = "translator/v1" {
        /// Translate, within 120 seconds. Dropping the call stops it. The codes of a failure are in
        /// [`crate::codes`].
        async fn translate(Translate) -> Translated, within 120;
        /// Rewrite in pieces, within 120 seconds. Dropping the call stops it.
        stream fn rewrite(Rewrite) -> Piece, within 120;
        /// The services there are.
        async fn engines(()) -> Engines;
        /// The service and model that translate when a call names none.
        async fn chosen(()) -> Choice;
        /// The services, or the choice between them, changed.
        event changed -> ();
    }
}
