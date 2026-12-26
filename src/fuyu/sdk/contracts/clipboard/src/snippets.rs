//! `snippets/v1`: the texts and web addresses the user keeps, held by the snippets plugin.
//!
//! For whoever shows them beside something else, such as the clipboard history: list the
//! texts, have one filled in and put it on the clipboard yourself, keep a new one, bookmark an
//! address. Calls fail with `not-ready` while the snippets are still being read, and when the
//! plugin is off or not installed.

mod fake;

use fuyu_api::service;
use serde::{Deserialize, Serialize};

pub use fake::FakeSnippets;

/// The service name.
pub const SERVICE: &str = "snippets/v1";
/// The most texts kept.
pub const MAX_PHRASES: usize = 100;
/// The most bookmarks kept.
pub const MAX_BOOKMARKS: usize = 1_000;
/// The most characters of the name of a text; a longer one is cut.
pub const TITLE_CHARS: usize = 40;
/// The most characters of a text; a longer one is cut.
pub const TEXT_CHARS: usize = 20_000;
/// The most characters of [`Phrase::preview`].
pub const PREVIEW_CHARS: usize = 80;
/// The failure code of [`Snippets::save`] and [`Snippets::bookmark`] when there is no room.
pub const FULL: &str = "full";

/// Which texts to list.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
#[non_exhaustive]
pub struct Find {
    /// Keeps those whose name or text holds this, whatever the case; empty keeps all.
    pub query: String,
}

impl Find {
    pub fn new() -> Self {
        Self::default()
    }
}

fuyu_api::setters!(Find { with_query => query: String });

/// One kept text.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
#[non_exhaustive]
pub struct Phrase {
    /// The same after a restart.
    pub id: String,
    /// Its name.
    pub title: String,
    /// The beginning of the text on one line, line breaks written as `⏎`. Variables are not
    /// filled in.
    pub preview: String,
}

impl Phrase {
    pub fn new() -> Self {
        Self::default()
    }
}

fuyu_api::setters!(Phrase { with_id => id: String, with_title => title: String, with_preview => preview: String });

/// Kept texts, in the user's order.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[non_exhaustive]
pub struct Phrases {
    /// At most [`MAX_PHRASES`].
    #[serde(deserialize_with = "fuyu_api::read_items")]
    pub phrases: Vec<Phrase>,
}

impl Phrases {
    pub const fn new(phrases: Vec<Phrase>) -> Self {
        Self { phrases }
    }
}

/// One kept text.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[non_exhaustive]
pub struct Id {
    /// [`Phrase::id`].
    pub id: String,
}

impl Id {
    pub const fn new(id: String) -> Self {
        Self { id }
    }
}

/// A text ready to be pasted.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[non_exhaustive]
pub struct Filled {
    /// `{date}`, `{time}`, `{datetime}`, `{weekday}` and `{clipboard}` replaced; `{{` and `}}`
    /// stand for one brace.
    pub text: String,
}

impl Filled {
    pub const fn new(text: String) -> Self {
        Self { text }
    }
}

/// Keep a new text.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[non_exhaustive]
pub struct NewPhrase {
    /// Empty takes the first line of the text.
    #[serde(default)]
    pub title: String,
    /// Cannot be blank.
    pub text: String,
}

impl NewPhrase {
    pub fn new(text: String) -> Self {
        Self { text, ..Self::default() }
    }
}

fuyu_api::setters!(NewPhrase { with_title => title: String });

/// Bookmark an address.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[non_exhaustive]
pub struct NewBookmark {
    /// A web address; one without `http://` or `https://` gets `https://`.
    pub url: String,
    /// Its title, or empty.
    #[serde(default)]
    pub title: String,
}

impl NewBookmark {
    pub fn new(url: String) -> Self {
        Self { url, ..Self::default() }
    }
}

fuyu_api::setters!(NewBookmark { with_title => title: String });

/// Addresses, as written.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[non_exhaustive]
pub struct Addresses {
    /// At most [`MAX_BOOKMARKS`]; the rest is left out.
    pub urls: Vec<String>,
}

impl Addresses {
    pub const fn new(urls: Vec<String>) -> Self {
        Self { urls }
    }
}

/// Something kept is different now: ask again.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
#[non_exhaustive]
pub struct Changed {
    /// Texts kept.
    pub phrases: u32,
    /// Bookmarks kept.
    pub bookmarks: u32,
}

impl Changed {
    pub fn new() -> Self {
        Self::default()
    }
}

fuyu_api::setters!(Changed { with_phrases => phrases: u32, with_bookmarks => bookmarks: u32 });

service! {
    /// Kept texts and bookmarks.
    pub trait Snippets as SnippetsV1 = "snippets/v1" {
        /// List the texts.
        async fn phrases(Find) -> Phrases;
        /// One text with its variables filled in. It neither copies nor pastes.
        async fn fill(Id) -> Filled;
        /// Keep a new text; fails with `bad-params` for a blank one and with [`FULL`].
        async fn save(NewPhrase) -> Id;
        /// Bookmark an address at the top; `false` when it is already there. Fails with
        /// `bad-params` when it is not a web address and with [`FULL`].
        async fn bookmark(NewBookmark) -> bool;
        /// Which of these addresses are bookmarked already, written as they were given.
        async fn bookmarked(Addresses) -> Addresses;
        /// Something kept is different now.
        event changed -> Changed;
    }
}
