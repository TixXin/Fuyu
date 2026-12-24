//! `archive/v1`: put files and folders into one zip.

use std::sync::{Mutex, PoisonError};

use fuyu_api::{BoxFuture, Caller, Failure, Out, service};
use serde::{Deserialize, Serialize};

/// The service name.
pub const SERVICE: &str = "archive/v1";
/// The most files one archive takes.
pub const MAX_FILES: usize = 2_000;
/// The most bytes that go into one archive.
pub const MAX_BYTES: u64 = 512 * 1024 * 1024;
/// The deepest folder inside a folder.
pub const MAX_DEPTH: usize = 32;

/// Make a zip.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Create {
    /// Files and folders, full paths with forward slashes. Two of the same name both go in, the
    /// second with a number behind its name. Links are left out.
    pub paths: Vec<String>,
    /// The zip, a full path. It fails when something is there already.
    pub to: String,
}

/// How far it is.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct Progress {
    /// Files that are in.
    pub files: u32,
    /// Files that go in.
    pub of_files: u32,
    /// Bytes that are in, before packing.
    pub bytes: u64,
    /// Bytes that go in.
    pub of_bytes: u64,
}

service! {
    /// Pack files.
    pub trait Archive as ArchiveV1 = "archive/v1" {
        /// Make a zip and tell how far it is; done when the call ends. Nothing is left behind when
        /// it fails, is cancelled, or goes past a limit (`bad-params`).
        stream fn create(Create) -> Progress, within 900;
    }
}

/// For plugin tests: it remembers what was asked and writes nothing.
#[derive(Default)]
pub struct FakeArchive {
    asked: Mutex<Vec<Create>>,
    failure: Mutex<Option<Failure>>,
}

impl FakeArchive {
    /// Every archive asked for so far.
    pub fn asked(&self) -> Vec<Create> {
        self.asked
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .clone()
    }

    /// The next one fails like this.
    pub fn fail(&self, failure: Failure) {
        *self.failure.lock().unwrap_or_else(PoisonError::into_inner) = Some(failure);
    }
}

impl Archive for FakeArchive {
    fn create(
        &self,
        _caller: Caller,
        request: Create,
        out: Out<Progress>,
    ) -> BoxFuture<'_, Result<(), Failure>> {
        Box::pin(async move {
            let files = u32::try_from(request.paths.len()).unwrap_or(u32::MAX);
            self.asked
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .push(request);
            if let Some(failure) = self
                .failure
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .take()
            {
                return Err(failure);
            }
            out.send(&Progress {
                files,
                of_files: files,
                ..Progress::default()
            })
        })
    }
}
