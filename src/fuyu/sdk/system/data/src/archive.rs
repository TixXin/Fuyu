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
/// The most names [`Progress::left_out`] gives.
pub const MAX_NAMED: usize = 3;

/// Make a zip.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[non_exhaustive]
pub struct Create {
    /// Files and folders, full paths with forward slashes. Two of the same name both go in, the
    /// second with a number behind its name. A link given here stands for what it points to; links
    /// inside a folder are left out, and so are other disks mounted there and what cannot be read.
    pub paths: Vec<String>,
    /// The zip, a full path. It fails when something is there already.
    pub to: String,
}

impl Create {
    pub const fn new(paths: Vec<String>, to: String) -> Self {
        Self { paths, to }
    }
}

/// How far it is.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
#[non_exhaustive]
pub struct Progress {
    /// Files that are in.
    pub files: u32,
    /// Files that go in.
    pub of_files: u32,
    /// Bytes that are in, before packing.
    pub bytes: u64,
    /// Bytes that go in.
    pub of_bytes: u64,
    /// The first things that were left out, at most [`MAX_NAMED`], as they would be named in the
    /// zip.
    pub left_out: Vec<String>,
    /// How many things were left out in all.
    pub of_left_out: u32,
}

impl Progress {
    pub fn new() -> Self {
        Self::default()
    }
}

fuyu_api::setters!(Progress {
    with_files => files: u32,
    with_of_files => of_files: u32,
    with_bytes => bytes: u64,
    with_of_bytes => of_bytes: u64,
    with_left_out => left_out: Vec<String>,
    with_of_left_out => of_left_out: u32,
});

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
    left_out: Mutex<Vec<String>>,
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

    /// The next one leaves these out.
    pub fn leave_out(&self, names: &[&str]) {
        *self.left_out.lock().unwrap_or_else(PoisonError::into_inner) =
            names.iter().map(|name| (*name).to_owned()).collect();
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
            let mut left_out =
                std::mem::take(&mut *self.left_out.lock().unwrap_or_else(PoisonError::into_inner));
            let of_left_out = u32::try_from(left_out.len()).unwrap_or(u32::MAX);
            left_out.truncate(MAX_NAMED);
            out.send(&Progress {
                files,
                of_files: files,
                left_out,
                of_left_out,
                ..Progress::default()
            })
        })
    }
}
