//! `ai/v1`: ask the model the user set up. The AI services plugin provides it and keeps the
//! service, the model, the address and the key; a caller never sees the key and cannot say where a
//! question goes.

use fuyu_api::service;
use serde::{Deserialize, Serialize};

/// The service name.
pub const SERVICE: &str = "ai/v1";
/// The most messages in one question.
pub const MAX_MESSAGES: usize = 40;
/// The most characters in all messages together.
pub const MAX_CHARS: usize = 20_000;
/// The most characters in [`Ask::system`].
pub const MAX_SYSTEM: usize = 4_000;
/// The most pictures in one question.
pub const MAX_IMAGES: usize = 4;
/// The most bytes one picture may take once it is written as Base64, so about 6 MiB as a file.
pub const MAX_IMAGE_BASE64: u64 = 8 * 1024 * 1024;

/// Who said a message.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
#[non_exhaustive]
pub enum Role {
    /// The person asking.
    #[default]
    User,
    /// The model, in an earlier answer.
    Assistant,
    #[serde(other)]
    Unknown,
}

/// The format of a picture.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
#[non_exhaustive]
pub enum Format {
    /// PNG.
    #[default]
    Png,
    /// JPEG.
    Jpeg,
    /// WebP.
    Webp,
    #[serde(other)]
    Unknown,
}

/// A picture the main program holds. Only its number travels, never its bytes.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
#[non_exhaustive]
pub struct Picture {
    /// The number `blob/v1` knows it by. Keep it until the answer is complete.
    /// Before asking, lend it with `blob/v1` to the plugin that answers `ai/v1`, which is
    /// `@fuyu/ai-services`, for at least the 300 seconds an answer may take. A picture that was
    /// not lent fails with [`crate::codes::ASK_PICTURE`].
    pub blob: u64,
    /// Its format.
    pub format: Format,
}

impl Picture {
    pub const fn new(blob: u64, format: Format) -> Self {
        Self { blob, format }
    }
}

/// One turn of a conversation.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
#[non_exhaustive]
pub struct Message {
    /// Who said it.
    pub role: Role,
    /// What was said. Only a message with a picture may leave it empty.
    pub text: String,
    /// Pictures that go with it; only the user's messages can have any.
    pub pictures: Vec<Picture>,
}

impl Message {
    pub fn new(role: Role, text: String) -> Self {
        Self { role, text, ..Self::default() }
    }
}

fuyu_api::setters!(Message { with_pictures => pictures: Vec<Picture> });

impl Message {
    /// Something the user says.
    pub fn user(text: impl Into<String>) -> Self {
        Self { text: text.into(), ..Self::default() }
    }

    /// Something the model said before.
    pub fn assistant(text: impl Into<String>) -> Self {
        Self { role: Role::Assistant, text: text.into(), pictures: Vec::new() }
    }
}

/// A service and a model to use instead of what the user chose.
#[derive(Debug, Clone, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
#[non_exhaustive]
pub struct Choice {
    /// One of the ids [`crate::translator::Engines`] lists.
    pub engine: String,
    /// The model; the one the user set for that service when absent.
    pub model: Option<String>,
}

impl Choice {
    pub fn new(engine: String) -> Self {
        Self { engine, ..Self::default() }
    }
}

fuyu_api::setters!(Choice { with_model => model: Option<String> });

/// A question.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
#[non_exhaustive]
pub struct Ask {
    /// The conversation so far, oldest first. The first and the last message are the user's.
    pub messages: Vec<Message>,
    /// How to answer; a short general instruction when absent.
    pub system: Option<String>,
    /// Another service than the user's choice. Services added by plugins only translate.
    pub choice: Option<Choice>,
}

impl Ask {
    pub fn new(messages: Vec<Message>) -> Self {
        Self { messages, ..Self::default() }
    }
}

fuyu_api::setters!(Ask { with_system => system: Option<String>, with_choice => choice: Option<Choice> });

/// A piece of an answer.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "camelCase")]
#[non_exhaustive]
pub enum Piece {
    /// Comes first, before anything is sent: who is being asked.
    #[non_exhaustive]
    From {
        /// The id of the service.
        engine: String,
        /// The service runs on this computer.
        local: bool,
    },
    /// The next words. Joined in order they are the answer.
    #[non_exhaustive]
    Text {
        /// Some words.
        text: String,
    },
    #[serde(untagged)]
    Unknown(#[serde(deserialize_with = "read_extension")] fuyu_api::Json),
}

impl Piece {
    pub fn from_engine(engine: String, local: bool) -> Self {
        Self::From { engine, local }
    }

    pub fn text(text: String) -> Self {
        Self::Text { text }
    }
}

fn read_extension<'de, D: serde::Deserializer<'de>>(de: D) -> Result<fuyu_api::Json, D::Error> {
    fuyu_api::extension(de, &["from", "text"])
}

/// Which service a question would go to.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
#[non_exhaustive]
pub struct Which {
    /// The question has pictures: the user can choose another service for those.
    pub pictures: bool,
    /// Another service than the user's choice.
    pub choice: Option<Choice>,
}

impl Which {
    pub fn new() -> Self {
        Self::default()
    }
}

fuyu_api::setters!(Which { with_pictures => pictures: bool, with_choice => choice: Option<Choice> });

/// Whether a question can be asked. Nothing is sent to find out.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
#[non_exhaustive]
pub struct Status {
    /// The id of the service.
    pub engine: String,
    /// A key, an address and a model are set.
    pub ready: bool,
    /// What is missing when not ready: one of the codes in [`crate::codes`].
    pub missing: Option<String>,
    /// The service runs on this computer, so questions and pictures stay here.
    pub local: bool,
    /// The user marked the model as one that sees pictures.
    pub pictures: bool,
}

impl Status {
    pub fn new() -> Self {
        Self::default()
    }
}

fuyu_api::setters!(Status {
    with_engine => engine: String,
    with_ready => ready: bool,
    with_missing => missing: Option<String>,
    with_local => local: bool,
    with_pictures => pictures: bool,
});

service! {
    /// Ask the model the user set up.
    pub trait Ai as AiV1 = "ai/v1" {
        /// Answer in pieces, within 300 seconds. Dropping the call stops the model at once. When it
        /// fails halfway, the pieces that came are true but not the whole answer. The codes of a
        /// failure are in [`crate::codes`].
        stream fn ask(Ask) -> Piece, within 300;
        /// Whether a question can be asked.
        async fn status(Which) -> Status;
        /// The user changed something: ask for the status again.
        event changed -> ();
    }
}
