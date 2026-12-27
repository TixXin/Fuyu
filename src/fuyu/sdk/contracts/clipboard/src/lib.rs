//! `clipboard-history/v1`: the record of what was copied, kept by the clipboard history plugin.
//!
//! The system clipboard itself is `clipboard/v1`. Content marked as not to be recorded never
//! reaches this record. An entry that looks like a secret is [`Entry::masked`]: its text and note
//! are not handed out here, [`History::copy`] still puts it on the clipboard.

mod fake;
pub mod shelf;
pub mod snippets;

use fuyu_api::service;
use serde::{Deserialize, Serialize};

pub use fake::FakeHistory;

/// The service name.
pub const SERVICE: &str = "clipboard-history/v1";
/// The most entries one [`List`] answers.
pub const PAGE: u32 = 50;
/// The most ids one call takes; the rest are ignored.
pub const MAX_IDS: usize = 1_000;

/// What an entry holds.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
#[non_exhaustive]
pub enum Kind {
    /// Text, possibly with HTML beside it.
    #[default]
    Text,
    /// A picture.
    Image,
    /// One or more files.
    Files,
    #[serde(other)]
    Unknown,
}

/// The size of a picture entry.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
#[non_exhaustive]
pub struct Picture {
    /// Pixels across.
    pub width: u32,
    /// Pixels down.
    pub height: u32,
    /// Bytes of the PNG.
    pub byte_size: u64,
}

impl Picture {
    pub fn new() -> Self {
        Self::default()
    }
}

fuyu_api::setters!(Picture { with_width => width: u32, with_height => height: u32, with_byte_size => byte_size: u64 });

/// One entry as it is listed.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
#[non_exhaustive]
pub struct Entry {
    /// Stays the same for the life of the entry.
    pub id: String,
    /// What it holds.
    pub kind: Kind,
    /// When it was first recorded, milliseconds since the Unix epoch.
    pub created_at: i64,
    /// When it was last copied.
    pub copied_at: i64,
    /// Kept until the user removes it.
    pub favorite: bool,
    /// Looks like a secret: `preview` shows the first characters only.
    pub masked: bool,
    /// The text was longer than the user's limit and was cut.
    pub truncated: bool,
    /// One line to show.
    pub preview: String,
    /// The user's note.
    pub note: String,
    /// The user's tags, without `#`.
    #[serde(deserialize_with = "fuyu_api::read_items")]
    pub tags: Vec<String>,
    /// The program it came from.
    pub source: Option<String>,
    /// For [`Kind::Image`].
    pub picture: Option<Picture>,
    /// For [`Kind::Files`], full paths with forward slashes.
    #[serde(deserialize_with = "fuyu_api::read_items")]
    pub files: Vec<String>,
}

impl Entry {
    pub fn new() -> Self {
        Self::default()
    }
}

fuyu_api::setters!(Entry {
    with_id => id: String,
    with_kind => kind: Kind,
    with_created_at => created_at: i64,
    with_copied_at => copied_at: i64,
    with_favorite => favorite: bool,
    with_masked => masked: bool,
    with_truncated => truncated: bool,
    with_preview => preview: String,
    with_note => note: String,
    with_tags => tags: Vec<String>,
    with_source => source: Option<String>,
    with_picture => picture: Option<Picture>,
    with_files => files: Vec<String>,
});

/// Which entries to list.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
#[non_exhaustive]
pub enum Only {
    /// Every entry.
    #[default]
    All,
    /// Favorites.
    Favorites,
    /// Pictures.
    Images,
    /// Files.
    Files,
    /// Text that is one web address.
    Links,
    /// Text that is one color.
    Colors,
    #[serde(other)]
    Unknown,
}

/// Ask for entries, newest first.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
#[non_exhaustive]
pub struct List {
    /// The words of the search box, `#tag` and `/img` style rules included; empty for all.
    pub query: String,
    /// Which sort of entry.
    pub only: Only,
    /// Skip this many.
    pub offset: u32,
    /// At most this many; `0` or more than [`PAGE`] means [`PAGE`].
    pub limit: u32,
}

impl List {
    pub fn new() -> Self {
        Self::default()
    }
}

fuyu_api::setters!(List {
    with_query => query: String,
    with_only => only: Only,
    with_offset => offset: u32,
    with_limit => limit: u32,
});

/// What [`List`] found.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
#[non_exhaustive]
pub struct Listing {
    /// The entries asked for.
    #[serde(deserialize_with = "fuyu_api::read_items")]
    pub entries: Vec<Entry>,
    /// How many there are in all.
    pub total: u32,
}

impl Listing {
    pub fn new() -> Self {
        Self::default()
    }
}

fuyu_api::setters!(Listing { with_entries => entries: Vec<Entry>, with_total => total: u32 });

/// One entry.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[non_exhaustive]
pub struct Id {
    /// [`Entry::id`].
    pub id: String,
}

impl Id {
    pub const fn new(id: String) -> Self {
        Self { id }
    }
}

/// Several entries.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[non_exhaustive]
pub struct Ids {
    /// [`Entry::id`], at most [`MAX_IDS`].
    pub ids: Vec<String>,
}

impl Ids {
    pub const fn new(ids: Vec<String>) -> Self {
        Self { ids }
    }
}

/// An entry with its content.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
#[non_exhaustive]
pub struct Detail {
    /// The entry.
    pub entry: Entry,
    /// The whole text of a text entry; `None` for a masked one.
    pub text: Option<String>,
    /// The HTML beside the text.
    pub html: Option<String>,
}

impl Detail {
    pub fn new() -> Self {
        Self::default()
    }
}

fuyu_api::setters!(Detail {
    with_entry => entry: Entry,
    with_text => text: Option<String>,
    with_html => html: Option<String>,
});

/// 单独读文字或 HTML。首次从 0 开始，之后传上次答复的 next。
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[non_exhaustive]
pub struct ReadPart {
    pub id: String,
    #[serde(default)]
    pub html: bool,
    #[serde(default)]
    pub offset: u64,
}

impl ReadPart {
    pub fn new(id: String) -> Self {
        Self { id, ..Self::default() }
    }
}

fuyu_api::setters!(ReadPart { with_html => html: bool, with_offset => offset: u64 });

/// 完整 UTF-8 字符组成的一段。内容不可见或不存在时 value 为空值。
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[non_exhaustive]
pub struct TextPart {
    pub value: Option<String>,
    pub next: Option<u64>,
}

impl TextPart {
    pub fn new() -> Self {
        Self::default()
    }
}

fuyu_api::setters!(TextPart { with_value => value: Option<String>, with_next => next: Option<u64> });

impl Detail {
    /// 单段至多 512 KiB，控制字符全部转义后也能装进一条消息。
    pub fn part(&self, html: bool, offset: u64) -> Result<TextPart, fuyu_api::Failure> {
        let source = if html { &self.html } else { &self.text };
        let Some(text) = source.as_deref().filter(|_| !self.entry.masked && self.entry.kind == Kind::Text) else {
            return Ok(TextPart::default());
        };
        let bad = || fuyu_api::Failure::new(fuyu_api::Failure::BAD_PARAMS, "invalid UTF-8 offset");
        let start = usize::try_from(offset).map_err(|_| bad())?;
        let rest = text.get(start..).ok_or_else(bad)?;
        let end = rest.floor_char_boundary(512 << 10);
        Ok(TextPart {
            value: Some(rest[..end].to_owned()),
            next: (end < rest.len()).then_some(offset + end as u64),
        })
    }
}

/// Put an entry back on the system clipboard.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
#[non_exhaustive]
pub struct CopyEntry {
    /// [`Entry::id`].
    pub id: String,
    /// Leave the HTML out.
    #[serde(default)]
    pub plain: bool,
}

impl CopyEntry {
    pub fn new(id: String) -> Self {
        Self { id, ..Self::default() }
    }
}

fuyu_api::setters!(CopyEntry { with_plain => plain: bool });

/// Make entries favorites, or stop.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
#[non_exhaustive]
pub struct SetFavorite {
    /// [`Entry::id`], at most [`MAX_IDS`].
    pub ids: Vec<String>,
    /// Whether they are favorites afterwards.
    pub favorite: bool,
}

impl SetFavorite {
    pub const fn new(ids: Vec<String>, favorite: bool) -> Self {
        Self { ids, favorite }
    }
}

/// Write the note of an entry. Words starting with `#` become its tags.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
#[non_exhaustive]
pub struct SetNote {
    /// [`Entry::id`].
    pub id: String,
    /// The note and tags as typed; empty removes both.
    pub note: String,
}

impl SetNote {
    pub const fn new(id: String, note: String) -> Self {
        Self { id, note }
    }
}

/// Replace the text of a text entry. The HTML beside it is dropped.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
#[non_exhaustive]
pub struct EditText {
    /// [`Entry::id`].
    pub id: String,
    /// The new text; it cannot be empty.
    pub text: String,
}

impl EditText {
    pub const fn new(id: String, text: String) -> Self {
        Self { id, text }
    }
}

/// How many entries a call changed.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[non_exhaustive]
pub struct Count {
    /// The number.
    pub count: u32,
}

impl Count {
    pub const fn new(count: u32) -> Self {
        Self { count }
    }
}

/// Stop recording for a while.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[non_exhaustive]
pub struct Pause {
    /// From 1 to 1440; `None` until [`History::resume`].
    pub minutes: Option<u32>,
}

impl Pause {
    pub fn new() -> Self {
        Self::default()
    }
}

fuyu_api::setters!(Pause { with_minutes => minutes: Option<u32> });

/// Whether the record is being kept.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
#[non_exhaustive]
pub struct Status {
    /// Recording is switched on in the settings.
    pub enabled: bool,
    /// Paused right now.
    pub paused: bool,
    /// When the pause ends; `None` when not paused or paused without an end.
    pub paused_until_ms: Option<i64>,
    /// Entries kept.
    pub count: u32,
    /// How many of them are favorites.
    pub favorites: u32,
}

impl Status {
    pub fn new() -> Self {
        Self::default()
    }
}

fuyu_api::setters!(Status {
    with_enabled => enabled: bool,
    with_paused => paused: bool,
    with_paused_until_ms => paused_until_ms: Option<i64>,
    with_count => count: u32,
    with_favorites => favorites: u32,
});

/// Something new was recorded. It never carries the content.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
#[non_exhaustive]
pub struct Recorded {
    /// [`Entry::id`].
    pub id: String,
    /// What it holds.
    pub kind: Kind,
    /// When.
    pub copied_at: i64,
    /// Bytes of the text or the PNG.
    pub bytes: u64,
    /// How many files.
    pub files: u32,
    /// Looks like a secret.
    pub masked: bool,
    /// The program it came from.
    pub source: Option<String>,
}

impl Recorded {
    pub fn new() -> Self {
        Self::default()
    }
}

fuyu_api::setters!(Recorded {
    with_id => id: String,
    with_kind => kind: Kind,
    with_copied_at => copied_at: i64,
    with_bytes => bytes: u64,
    with_files => files: u32,
    with_masked => masked: bool,
    with_source => source: Option<String>,
});

/// The record is different now: list again.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
#[non_exhaustive]
pub struct Changed {
    /// When.
    pub at_ms: i64,
    /// Entries kept.
    pub count: u32,
    /// The newest entry.
    pub latest: Option<String>,
}

impl Changed {
    pub fn new() -> Self {
        Self::default()
    }
}

fuyu_api::setters!(Changed { with_at_ms => at_ms: i64, with_count => count: u32, with_latest => latest: Option<String> });

service! {
    /// The record of what was copied. Calls fail with `not-ready` while it is still being read.
    pub trait History as HistoryV1 = "clipboard-history/v1" {
        /// Search and list.
        async fn list(List) -> Listing;
        /// One entry with its content.
        async fn get(Id) -> Detail;
        /// 分段读大记录。偏移量按 UTF-8 字节算。
        async fn get_part(ReadPart) -> TextPart;
        /// Put an entry back on the system clipboard.
        async fn copy(CopyEntry) -> ();
        /// Keep entries, or stop keeping them.
        async fn set_favorite(SetFavorite) -> Count;
        /// Remove entries. Favorites stay: stop keeping them first.
        async fn remove(Ids) -> Count;
        /// Bring back what was removed in the last ten seconds.
        async fn restore(()) -> Count;
        /// Write a note and tags.
        async fn set_note(SetNote) -> Entry;
        /// Replace the text.
        async fn edit(EditText) -> Entry;
        /// Remove everything that is not a favorite.
        async fn clear(()) -> Count;
        /// Stop recording for a while.
        async fn pause(Pause) -> Status;
        /// Record again.
        async fn resume(()) -> Status;
        /// Whether the record is being kept, and how big it is.
        async fn status(()) -> Status;
        /// Something new was recorded.
        event recorded -> Recorded;
        /// The record is different now.
        event changed -> Changed;
    }
}
