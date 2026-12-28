//! `fs/v1`: files and folders.
//!
//! A path is relative to the plugin's data folder or a full one, written with forward slashes.
//! Plugins may touch anything; what lies outside the data folder is written down.

mod edit;
mod fake;
pub mod owed;
mod transfer;

use fuyu_api::service;
use fuyu_system_base::Content;
use serde::{Deserialize, Serialize};

pub use edit::{Edit, Lasts, Step};
pub use fake::FakeFs;
pub use transfer::{MAX_TRANSFER_ENTRIES, Transfer, TransferPhase, TransferProgress};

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
#[non_exhaustive]
pub struct At {
    /// The path.
    pub path: String,
}

impl At {
    pub const fn new(path: String) -> Self {
        Self { path }
    }
}

/// Read a file or a part of it.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
#[non_exhaustive]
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

impl Read {
    pub fn new(path: String) -> Self {
        Self { path, ..Self::default() }
    }
}

fuyu_api::setters!(Read { with_offset => offset: u64, with_length => length: Option<u64>, with_blob => blob: bool });

/// What was read.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[non_exhaustive]
pub struct Contents {
    /// [`Content::Bytes`], or [`Content::Blob`] when asked for one.
    pub content: Content,
    /// The size of the whole file.
    pub size: u64,
}

impl Contents {
    pub const fn new(content: Content, size: u64) -> Self {
        Self { content, size }
    }
}

/// Write or append to a file.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[non_exhaustive]
pub struct Put {
    /// The file. Its folder must exist; a link is not written through.
    pub path: String,
    /// What to put there.
    pub content: Content,
}

impl Put {
    pub const fn new(path: String, content: Content) -> Self {
        Self { path, content }
    }
}

/// What a path is.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
#[non_exhaustive]
pub enum Kind {
    /// A regular file.
    File,
    /// A folder.
    Dir,
    /// A symbolic link or a junction.
    Link,
    /// A pipe, a device or the like.
    Other,
    #[serde(other)]
    Unknown,
}

/// One entry of a folder.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
#[non_exhaustive]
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

impl Entry {
    pub fn new(name: String, kind: Kind, size: u64) -> Self {
        Self { name, kind, size, modified_ms: None }
    }
}

fuyu_api::setters!(Entry { with_modified_ms => modified_ms: Option<i64> });

/// The entries of a folder, by name.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[non_exhaustive]
pub struct Listing {
    /// At most [`MAX_ENTRIES`].
    pub entries: Vec<Entry>,
    /// There were more.
    pub truncated: bool,
}

impl Listing {
    pub const fn new(entries: Vec<Entry>, truncated: bool) -> Self {
        Self { entries, truncated }
    }
}

/// Look at several paths.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[non_exhaustive]
pub struct Stat {
    /// At most [`MAX_STAT`].
    pub paths: Vec<String>,
}

impl Stat {
    pub const fn new(paths: Vec<String>) -> Self {
        Self { paths }
    }
}

/// Whether something is there.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
#[non_exhaustive]
pub enum State {
    /// It is there.
    Present,
    /// The disk answers and it is not there.
    Missing,
    /// The disk or share did not answer in time.
    Unreachable,
    #[serde(other)]
    Unknown,
}

/// What is known about one path.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
#[non_exhaustive]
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

impl Status {
    pub fn new(state: State) -> Self {
        Self {
            state,
            kind: None,
            link: Default::default(),
            size: Default::default(),
            modified_ms: None,
            others_can_write: None,
            remote: Default::default(),
            real: None,
        }
    }
}

fuyu_api::setters!(Status {
    with_kind => kind: Option<Kind>,
    with_link => link: bool,
    with_size => size: u64,
    with_modified_ms => modified_ms: Option<i64>,
    with_others_can_write => others_can_write: Option<bool>,
    with_remote => remote: bool,
    with_real => real: Option<String>,
});

/// Move or rename.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[non_exhaustive]
pub struct Rename {
    /// What to move.
    pub from: String,
    /// Its new full name, not the folder to put it in.
    pub to: String,
    /// Overwrite what is already there instead of failing.
    #[serde(default)]
    pub replace: bool,
}

impl Rename {
    pub fn new(from: String, to: String) -> Self {
        Self { from, to, ..Self::default() }
    }
}

fuyu_api::setters!(Rename { with_replace => replace: bool });

/// Remove a file, a link or a folder.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[non_exhaustive]
pub struct Remove {
    /// What to remove. A link is removed, not what it points at.
    pub path: String,
    /// Also remove a folder that is not empty.
    #[serde(default)]
    pub recursive: bool,
    /// Delete for good. Without it, what lies outside the data folder goes to the recycle bin.
    #[serde(default)]
    pub permanent: bool,
}

impl Remove {
    pub fn new(path: String) -> Self {
        Self { path, ..Self::default() }
    }
}

fuyu_api::setters!(Remove { with_recursive => recursive: bool, with_permanent => permanent: bool });

/// Folders of this computer and user.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
#[non_exhaustive]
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

impl KnownDirs {
    pub fn new() -> Self {
        Self::default()
    }
}

fuyu_api::setters!(KnownDirs {
    with_home => home: Option<String>,
    with_desktop => desktop: Option<String>,
    with_documents => documents: Option<String>,
    with_downloads => downloads: Option<String>,
    with_pictures => pictures: Option<String>,
    with_music => music: Option<String>,
    with_videos => videos: Option<String>,
    with_config => config: Option<String>,
    with_local_data => local_data: Option<String>,
    with_temp => temp: Option<String>,
    with_data => data: Option<String>,
});

/// Which folder or file to hear about.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
#[non_exhaustive]
pub struct Watch {
    /// A folder, or a file (which may not exist yet, its folder must).
    pub path: String,
    /// Also everything below the folder.
    pub recursive: bool,
}

impl Watch {
    pub fn new() -> Self {
        Self::default()
    }
}

fuyu_api::setters!(Watch { with_path => path: String, with_recursive => recursive: bool });

/// What happened to a path.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
#[non_exhaustive]
pub enum ChangeKind {
    /// It appeared.
    Created,
    /// Its content changed.
    Modified,
    /// It is gone.
    Removed,
    #[serde(other)]
    Unknown,
}

/// One changed path.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[non_exhaustive]
pub struct Change {
    /// Starts with the watched path as you wrote it.
    pub path: String,
    /// What happened. A rename is one removed and one created.
    pub kind: ChangeKind,
    /// It is a folder.
    pub dir: bool,
}

impl Change {
    pub const fn new(path: String, kind: ChangeKind, dir: bool) -> Self {
        Self { path, kind, dir }
    }
}

/// Changes, several at a time.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[non_exhaustive]
pub struct Changed {
    /// The watched path as you wrote it.
    pub path: String,
    /// What changed.
    pub changes: Vec<Change>,
    /// The watched folder is gone; nothing more will come.
    #[serde(default)]
    pub gone: bool,
}

impl Changed {
    pub fn new(path: String, changes: Vec<Change>) -> Self {
        Self { path, changes, gone: Default::default() }
    }
}

fuyu_api::setters!(Changed { with_gone => gone: bool });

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
        /// Copy a file or a folder, or move it, also to another drive, and tell how far it is;
        /// done when the call ends. An existing `to` is never overwritten. When it fails or is
        /// cancelled the source is as it was and no half copy stays behind; a power cut can leave
        /// a `.fuyu-*.part` next to `to`. `bad-params` if something is already at `to`, a link is
        /// inside, or there are more than [`MAX_TRANSFER_ENTRIES`]; `busy` if the source changed
        /// while it was copied, or if the move is in place but parts of the source would not go.
        stream fn transfer(Transfer) -> TransferProgress, within 14400;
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
