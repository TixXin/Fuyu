//! `file-shelf/v1`: files put aside for later, kept by the file shelf plugin. Only their paths are
//! kept: the files stay where they are, and one that was moved or deleted is gone from there too.

use fuyu_api::service;
use serde::{Deserialize, Serialize};

/// The service name.
pub const SERVICE: &str = "file-shelf/v1";
/// The most paths one [`Add`] takes.
pub const MAX_PATHS: usize = 20;

/// Whether the file can be reached.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum State {
    /// It is there, or nobody looked yet.
    #[default]
    Present,
    /// It was moved or deleted.
    Missing,
    /// Its disk or share does not answer.
    Unreachable,
}

/// One file or folder on the shelf.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct Entry {
    /// Its id.
    pub id: String,
    /// The full path, with forward slashes.
    pub path: String,
    /// The last part of the path.
    pub name: String,
    /// It is a folder.
    pub folder: bool,
    /// Bytes; 0 for a folder.
    pub size: u64,
    /// When it was put here, milliseconds since the Unix epoch.
    pub added_ms: i64,
    /// The user pinned it, so it is never cleaned up.
    pub pinned: bool,
    /// Whether it can be reached.
    pub state: State,
}

/// Put files aside.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Add {
    /// Full paths, at most [`MAX_PATHS`]. One that is on the shelf already moves to the top.
    pub paths: Vec<String>,
}

/// What came of an [`Add`].
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Added {
    /// The ids of what is on the shelf now, in the order given.
    pub ids: Vec<String>,
    /// The paths that were left out, because nothing is there.
    pub refused: Vec<String>,
}

service! {
    /// Files put aside for later.
    pub trait FileShelf as FileShelfV1 = "file-shelf/v1" {
        /// What is on the shelf: pinned first, then newest first.
        async fn list(()) -> Vec<Entry>;
        /// Put files aside.
        async fn add(Add) -> Added;
        /// What is on the shelf changed.
        event changed -> ();
    }
}
