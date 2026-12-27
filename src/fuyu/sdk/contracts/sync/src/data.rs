//! `sync.data/v1`: provided by the sync plugin, used by the plugins that own the data.
//!
//! A data plugin answers two things: what changed since a mark, and write these. It offers its
//! store in `start`, watches `asked`, and answers each ask with [`Page`]s or one [`Written`].

mod fake;

use fuyu_api::service;
use serde::{Deserialize, Serialize};
use serde_json::Value;

pub use fake::FakeSyncData;

pub const SERVICE: &str = "sync.data/v1";
/// To-dos, shared with the old app.
pub const TODOS: &str = "todos";
/// Daily notes; the old app keeps them in the same file as the to-dos.
pub const NOTES: &str = "notes";
/// Phrases, shared with the old app.
pub const SNIPPETS: &str = "snippets";
/// Kept web addresses, shared with the old app.
pub const LINKS: &str = "links";
/// Entries in one page or one write.
pub const UNKNOWN_AT: u64 = 0;
pub const MAX_ENTRIES: usize = 200;
/// Bytes of the values in one page or one write.
pub const MAX_BYTES: usize = 512 * 1024;

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
#[non_exhaustive]
pub struct Offer {
    pub store: String,
}

impl Offer {
    pub const fn new(store: String) -> Self {
        Self { store }
    }
}

/// One thing in a store.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
#[non_exhaustive]
pub struct Entry {
    /// Stays the same on every computer.
    pub id: String,
    /// When it last changed or was deleted, in milliseconds since 1970.
    pub at_ms: u64,
    /// The mark of a deletion; `value` is then null. An entry that is merely missing is not deleted.
    pub deleted: bool,
    pub value: Value,
}

impl Entry {
    pub fn new() -> Self {
        Self::default()
    }
}

fuyu_api::setters!(Entry {
    with_id => id: String,
    with_at_ms => at_ms: u64,
    with_deleted => deleted: bool,
    with_value => value: Value,
});

/// Everything that changed after [`Since::since`], in one or more parts.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
#[non_exhaustive]
pub struct Page {
    pub ask: u64,
    pub store: String,
    pub entries: Vec<Entry>,
    /// The number of the last change in here; sync asks for what came after it next time.
    #[serde(default)]
    pub mark: u64,
    /// Another page of the same ask follows.
    #[serde(default)]
    pub more: bool,
    /// Why the store could not be read; nothing of it is synced this time.
    pub failed: Option<String>,
}

impl Page {
    pub fn new(ask: u64, store: String, entries: Vec<Entry>) -> Self {
        Self { ask, store, entries, ..Self::default() }
    }
}

fuyu_api::setters!(Page {
    with_ask => ask: u64,
    with_store => store: String,
    with_mark => mark: u64,
    with_more => more: bool,
    with_failed => failed: Option<String>,
});

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
#[non_exhaustive]
pub struct Written {
    pub ask: u64,
    pub store: String,
    /// The change number after the write, so that sync is not told about its own entries.
    #[serde(default)]
    pub mark: u64,
    pub failed: Option<String>,
}

impl Written {
    pub fn new(ask: u64, store: String) -> Self {
        Self { ask, store, ..Self::default() }
    }
}

fuyu_api::setters!(Written { with_mark => mark: u64, with_failed => failed: Option<String> });

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
#[non_exhaustive]
pub struct Since {
    pub ask: u64,
    pub store: String,
    /// Zero asks for everything, deletions included.
    pub since: u64,
}

impl Since {
    pub fn new() -> Self {
        Self::default()
    }
}

fuyu_api::setters!(Since { with_ask => ask: u64, with_store => store: String, with_since => since: u64 });

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
#[non_exhaustive]
pub struct Write {
    pub ask: u64,
    pub store: String,
    pub entries: Vec<Entry>,
}

impl Write {
    pub const fn new(ask: u64, store: String, entries: Vec<Entry>) -> Self {
        Self { ask, store, entries }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
#[non_exhaustive]
pub enum Asked {
    Changes(Since),
    Write(Write),
    #[serde(untagged)]
    Unknown(#[serde(deserialize_with = "read_unknown")] fuyu_api::Json),
}

fn read_unknown<'de, D: serde::Deserializer<'de>>(de: D) -> Result<fuyu_api::Json, D::Error> {
    fuyu_api::unknown_variant(de, &["changes", "write"])
}

service! {
    /// Data kept the same on other computers, added by the plugins that own it.
    pub trait SyncData as SyncDataV1 = "sync.data/v1" {
        /// Say that this plugin owns a store; whether the user has it switched on. Call it in
        /// `start`, each time.
        async fn offer(Offer) -> bool;
        /// Something in an offered store changed here.
        async fn changed(Offer) -> bool;
        /// Answer [`Asked::Changes`]; whether anybody still waited.
        async fn give(Page) -> bool;
        /// Answer [`Asked::Write`]; whether anybody still waited.
        async fn wrote(Written) -> bool;
        /// Read or write a store.
        event asked -> Asked;
        /// The sync plugin knows no stores: offer yours again.
        event wanted -> ();
        /// The user switched a store on or off.
        event switched -> Offer;
    }
}
