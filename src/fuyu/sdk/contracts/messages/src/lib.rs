//! `messages/v1`: messages from chat programs, notifications and mail in one place, kept by the
//! messages plugin. It is not a way to show a banner: put that on `island.banner/v2`.

use fuyu_api::service;
use serde::{Deserialize, Serialize};

/// The service name.
pub const SERVICE: &str = "messages/v1";
/// The most messages kept for one source.
pub const KEPT: usize = 20;
/// The longest title and body of a [`Post`], in letters; the rest is cut off.
pub const MAX_LETTERS: usize = 2_000;

/// Where messages come from.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
#[non_exhaustive]
pub struct Source {
    /// Its id, such as `qq`; one a plugin feeds has the plugin's id in front.
    pub id: String,
    /// Its name, in the language of the user.
    pub name: String,
    /// The user turned it on.
    pub on: bool,
    /// How many messages were not seen yet.
    pub unread: u32,
    /// Something new came, but this source does not tell how many.
    pub pending: bool,
    /// When the latest came, milliseconds since the Unix epoch.
    pub latest_ms: Option<i64>,
}

impl Source {
    pub fn new() -> Self {
        Self::default()
    }
}

fuyu_api::setters!(Source {
    with_id => id: String,
    with_name => name: String,
    with_on => on: bool,
    with_unread => unread: u32,
    with_pending => pending: bool,
    with_latest_ms => latest_ms: Option<i64>,
});

/// A message.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
#[non_exhaustive]
pub struct Message {
    /// Its id within the source.
    pub id: String,
    /// The [`Source::id`].
    pub source: String,
    /// Who or which chat.
    pub title: String,
    /// The words; empty when the user hides them.
    pub body: String,
    /// When it came, milliseconds since the Unix epoch.
    pub at_ms: i64,
    /// It was seen.
    pub seen: bool,
    /// A code to copy, found in the words.
    pub code: Option<String>,
}

impl Message {
    pub fn new() -> Self {
        Self::default()
    }
}

fuyu_api::setters!(Message {
    with_id => id: String,
    with_source => source: String,
    with_title => title: String,
    with_body => body: String,
    with_at_ms => at_ms: i64,
    with_seen => seen: bool,
    with_code => code: Option<String>,
});

/// Hand in a message of the calling plugin, such as a new mail.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
#[non_exhaustive]
pub struct Post {
    /// The source within the plugin: lower case letters, digits, `.`, `_` and `-`, at most 63.
    pub source: String,
    /// The name of the source.
    #[serde(default)]
    pub name: String,
    /// Its id within the source; the same id again changes the message.
    pub id: String,
    /// Who or which chat.
    pub title: String,
    /// The words.
    #[serde(default)]
    pub body: String,
    /// When it came, milliseconds since the Unix epoch; 0 for now.
    #[serde(default)]
    pub at_ms: i64,
    /// It is old news: keep it, without a notice and already seen.
    #[serde(default)]
    pub quiet: bool,
}

impl Post {
    pub fn new(source: String, id: String, title: String) -> Self {
        Self { source, id, title, ..Self::default() }
    }
}

fuyu_api::setters!(Post {
    with_source => source: String,
    with_name => name: String,
    with_body => body: String,
    with_at_ms => at_ms: i64,
    with_quiet => quiet: bool,
});

/// One source, or all.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
#[non_exhaustive]
pub struct Which {
    /// The [`Source::id`]; all when empty.
    pub source: Option<String>,
}

impl Which {
    pub fn new() -> Self {
        Self::default()
    }
}

fuyu_api::setters!(Which { with_source => source: Option<String> });

/// A message the user pressed.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
#[non_exhaustive]
pub struct Opened {
    /// The [`Source::id`].
    pub source: String,
    /// The message.
    pub id: String,
}

impl Opened {
    pub fn new() -> Self {
        Self::default()
    }
}

fuyu_api::setters!(Opened { with_source => source: String, with_id => id: String });

service! {
    /// Messages in one place.
    pub trait Messages as MessagesV1 = "messages/v1" {
        /// The sources, in the order they are shown.
        async fn sources(()) -> Vec<Source>, items;
        /// The messages kept, newest first.
        async fn recent(Which) -> Vec<Message>, items;
        /// Take these as seen.
        async fn seen(Which) -> ();
        /// Throw these away.
        async fn clear(Which) -> ();
        /// Hand in a message of your own.
        async fn post(Post) -> ();
        /// A message came in, not for quiet ones.
        event arrived -> Message;
        /// The sources, their unread counts or the messages changed.
        event changed -> ();
        /// The user opened a message a plugin handed in; it is up to that plugin to show it. It
        /// goes to every plugin that watches, so look at the source.
        event opened -> Opened;
    }
}
