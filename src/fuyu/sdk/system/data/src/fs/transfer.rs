use serde::{Deserialize, Serialize};

/// The most files and folders one `transfer` takes.
pub const MAX_TRANSFER_ENTRIES: usize = 100_000;

/// Copy a file or a folder, or move it to any drive.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
#[non_exhaustive]
pub struct Transfer {
    /// The file or folder. Links are not copied, neither this one nor any inside it.
    pub from: String,
    /// Its new full name, not the folder to put it in. Its folder must exist and nothing may be
    /// there yet.
    pub to: String,
    /// Move instead of copy: the source is removed only after the whole copy has been written,
    /// compared with it and put in place.
    pub delete_source: bool,
}

impl Transfer {
    pub fn new(from: String, to: String) -> Self {
        Self { from, to, delete_source: false }
    }
}

fuyu_api::setters!(Transfer { with_delete_source => delete_source: bool });

/// What a `transfer` is doing now.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
#[non_exhaustive]
pub enum TransferPhase {
    /// Writing the copy.
    Copying,
    /// Comparing the copy with the source.
    Checking,
    /// Removing the source of a move. Cancelling no longer stops it.
    Removing,
    /// All of it is done.
    Done,
    #[serde(other)]
    Unknown,
}

/// How far a `transfer` is. The counts start again with every phase. A move on one drive is a
/// rename and tells only `done`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
#[non_exhaustive]
pub struct TransferProgress {
    /// The part of the work these counts belong to.
    pub phase: TransferPhase,
    /// Bytes through this phase.
    #[serde(default)]
    pub bytes: u64,
    /// Bytes there are.
    #[serde(default)]
    pub of_bytes: u64,
    /// Files through this phase.
    #[serde(default)]
    pub files: u32,
    /// Files there are.
    #[serde(default)]
    pub of_files: u32,
}

impl TransferProgress {
    pub fn new(phase: TransferPhase) -> Self {
        Self { phase, bytes: 0, of_bytes: 0, files: 0, of_files: 0 }
    }
}

fuyu_api::setters!(TransferProgress {
    with_bytes => bytes: u64,
    with_of_bytes => of_bytes: u64,
    with_files => files: u32,
    with_of_files => of_files: u32,
});
