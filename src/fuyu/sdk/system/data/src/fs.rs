//! `fs/v1`: files and folders.
//!
//! A path is relative to the plugin's data folder or a full one, written with forward slashes.
//! Plugins may touch anything; what lies outside the data folder is written down.

mod edit;
mod fake;
pub mod owed;

use fuyu_api::service;
use fuyu_system_base::Content;
use serde::{Deserialize, Serialize};

pub use edit::{Edit, Lasts, Step};
pub use fake::FakeFs;

/// The service name.
pub const SERVICE: &str = "fs/v1";

/// The most entries `list` answers.
pub const MAX_ENTRIES: usize = 10_000;
/// The most paths in one `stat`.
pub const MAX_STAT: usize = 1_000;
/// The most watches one plugin can hold.
pub const MAX_WATCHES: usize = 64;

/// One path.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct At {
    /// The path.
    pub path: String,
}

/// Read a file or a part of it.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Read {
    /// The file.
    pub path: String,
    /// Where to start. Past the end reads nothing.
    pub offset: u64,
    /// How many bytes at most; none means the rest.
    pub length: Option<u64>,
    /// Keep the data in the main program and answer a blob id. Without it at most
    /// [`fuyu_system_base::blob::MAX_READ`] bytes are handed over.
    pub blob: bool,
}

/// What was read.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Contents {
    /// [`Content::Bytes`], or [`Content::Blob`] when asked for one.
    pub content: Content,
    /// The size of the whole file.
    pub size: u64,
}

/// Write or append to a file.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Put {
    /// The file. Its folder must exist; a link is not written through.
    pub path: String,
    /// What to put there.
    pub content: Content,
}

/// What a path is.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Kind {
    /// A regular file.
    File,
    /// A folder.
    Dir,
    /// A symbolic link or a junction.
    Link,
    /// A pipe, a device or the like.
    Other,
}

/// One entry of a folder.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Entry {
    /// The name without the folder.
    pub name: String,
    /// What it is; a link is not followed.
    pub kind: Kind,
    /// Bytes, for a file.
    pub size: u64,
    /// Milliseconds since the Unix epoch.
    pub modified_ms: Option<i64>,
}

/// The entries of a folder, by name.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Listing {
    /// At most [`MAX_ENTRIES`].
    pub entries: Vec<Entry>,
    /// There were more.
    pub truncated: bool,
}

/// Look at several paths.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Stat {
    /// At most [`MAX_STAT`].
    pub paths: Vec<String>,
}

/// Whether something is there.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum State {
    /// It is there.
    Present,
    /// The disk answers and it is not there.
    Missing,
    /// The disk or share did not answer in time.
    Unreachable,
}

/// What is known about one path.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Status {
    /// Whether it is there.
    pub state: State,
    /// What it is, following links.
    pub kind: Option<Kind>,
    /// The path itself is a link.
    #[serde(default)]
    pub link: bool,
    /// Bytes, for a file.
    #[serde(default)]
    pub size: u64,
    /// Milliseconds since the Unix epoch.
    pub modified_ms: Option<i64>,
    /// Whether other users of this computer can change it; none when unknown.
    pub others_can_write: Option<bool>,
    /// With links followed, it lies on a network volume; a Windows shortcut counts as what it
    /// points to. Told from how the computer is set up, so also when the other end does not answer.
    /// False together with [`State::Unreachable`] can also mean that nobody could tell in time.
    #[serde(default)]
    pub remote: bool,
    /// Where the path leads when there is a link on the way; none when there is none. Links past
    /// the point where it reaches a network volume are not followed, and neither are Windows
    /// shortcuts.
    #[serde(default)]
    pub real: Option<String>,
}

/// Move or rename.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Rename {
    /// What to move.
    pub from: String,
    /// Its new full name, not the folder to put it in.
    pub to: String,
    /// Overwrite what is already there instead of failing.
    pub replace: bool,
}

/// Remove a file, a link or a folder.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Remove {
    /// What to remove. A link is removed, not what it points at.
    pub path: String,
    /// Also remove a folder that is not empty.
    pub recursive: bool,
    /// Delete for good. Without it, what lies outside the data folder goes to the recycle bin.
    pub permanent: bool,
}

/// Folders of this computer and user.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct KnownDirs {
    /// The home folder.
    pub home: Option<String>,
    /// The desktop.
    pub desktop: Option<String>,
    /// Documents.
    pub documents: Option<String>,
    /// Downloads.
    pub downloads: Option<String>,
    /// Pictures.
    pub pictures: Option<String>,
    /// Music.
    pub music: Option<String>,
    /// Videos.
    pub videos: Option<String>,
    /// Where programs keep settings that follow the user.
    pub config: Option<String>,
    /// Where programs keep data that stays on this computer.
    pub local_data: Option<String>,
    /// The temporary folder.
    pub temp: Option<String>,
    /// Your plugin's data folder.
    pub data: Option<String>,
}

/// Which folder or file to hear about.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Watch {
    /// A folder, or a file (which may not exist yet, its folder must).
    pub path: String,
    /// Also everything below the folder.
    pub recursive: bool,
}

/// What happened to a path.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum ChangeKind {
    /// It appeared.
    Created,
    /// Its content changed.
    Modified,
    /// It is gone.
    Removed,
}

/// One changed path.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Change {
    /// Starts with the watched path as you wrote it.
    pub path: String,
    /// What happened. A rename is one removed and one created.
    pub kind: ChangeKind,
    /// It is a folder.
    pub dir: bool,
}

/// Changes, several at a time.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Changed {
    /// The watched path as you wrote it.
    pub path: String,
    /// What changed.
    pub changes: Vec<Change>,
    /// The watched folder is gone; nothing more will come.
    #[serde(default)]
    pub gone: bool,
}

service! {
    /// Files and folders.
    pub trait Fs as FsV1 = "fs/v1" {
        /// Read a file.
        async fn read(Read) -> Contents;
        /// Replace a file as a whole, or create it.
        async fn write(Put) -> ();
        /// Write a file that belongs to another program, with how to undo it. Fuyu undoes it when
        /// the plugin is turned off or removed, even though the plugin is not running then. The
        /// folder is created if needed. `invalid` if the steps do not undo it.
        async fn edit(Edit) -> ();
        /// Undo now what `edit` did to a file. False if there was nothing to undo.
        async fn undo(At) -> bool;
        /// Add to the end of a file, creating it if needed.
        async fn append(Put) -> ();
        /// The entries of a folder.
        async fn list(At) -> Listing;
        /// Look at several paths, waiting at most 300 ms for a disk.
        async fn stat(Stat) -> Vec<Status>;
        /// Create a folder and its parents.
        async fn create_dir(At) -> ();
        /// Move or rename.
        async fn rename(Rename) -> ();
        /// Remove.
        async fn remove(Remove) -> ();
        /// Move to the recycle bin; `unsupported` where there is none.
        async fn trash(At) -> ();
        /// Folders of this computer and user.
        async fn known_dirs(()) -> KnownDirs;
        /// Files below a watched path changed.
        event changed(Watch) -> Changed;
    }
}
