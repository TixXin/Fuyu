//! `blob/v1`: large data that stays in the main program; a plugin only holds its id.

use std::{
    collections::HashMap,
    sync::{Mutex, MutexGuard, PoisonError},
};

use fuyu_api::{BoxFuture, Caller, Failure, service};
use serde::{Deserialize, Serialize};

use crate::{Bytes, Error};

/// The service name.
pub const SERVICE: &str = "blob/v1";

/// The most bytes one `read` hands over.
pub const MAX_READ: u64 = 8 * 1024 * 1024;

/// The most bytes one plugin holds in blobs at a time. Past it, making a blob answers
/// [`Code::Busy`](crate::Code::Busy) until something is released. Every blob counts as at least
/// 4 KiB.
pub const MAX_HELD: u64 = 512 * 1024 * 1024;

/// The most bytes all blobs together hold, counted the same way.
pub const MAX_HELD_BY_ALL: u64 = 1024 * 1024 * 1024;

/// One blob.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct Id {
    /// The id the main program gave.
    pub id: u64,
}

/// A range of a blob.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Read {
    /// The blob.
    pub id: u64,
    /// Where to start. Past the end reads nothing.
    #[serde(default)]
    pub offset: u64,
    /// How many bytes at most; none means the rest, which must fit in [`MAX_READ`].
    #[serde(default)]
    pub length: Option<u64>,
}

/// Write a blob to a file.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Save {
    /// The blob.
    pub id: u64,
    /// Relative to the plugin's data folder, or a full path. The folder must exist.
    pub path: String,
}

/// Where a blob was written.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Saved {
    /// The full path, with forward slashes.
    pub path: String,
}

service! {
    /// Large data held by the main program.
    pub trait Blob as BlobV1 = "blob/v1" {
        /// Read a range.
        async fn read(Read) -> Bytes;
        /// The size in bytes.
        async fn size(Id) -> u64;
        /// Write it to a file, replacing what was there.
        async fn save(Save) -> Saved;
        /// Let it go; answers whether it was there.
        async fn release(Id) -> bool;
    }
}

#[derive(Default)]
struct Held {
    next: u64,
    blobs: HashMap<u64, (String, Vec<u8>)>,
    saved: Vec<Save>,
}

/// Blobs for plugin tests: they live in memory and `save` only records the request.
#[derive(Default)]
pub struct FakeBlob {
    held: Mutex<Held>,
}

impl FakeBlob {
    /// Hold `bytes` for `plugin` and answer the id, as the main program would.
    pub fn put(&self, plugin: &str, bytes: Vec<u8>) -> u64 {
        let mut held = self.lock();
        held.next += 1;
        let id = held.next;
        held.blobs.insert(id, (plugin.to_owned(), bytes));
        id
    }

    /// Every `save` asked for so far.
    pub fn saved(&self) -> Vec<Save> {
        self.lock().saved.clone()
    }

    fn lock(&self) -> MutexGuard<'_, Held> {
        self.held.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn with<T>(
        &self,
        caller: &Caller,
        id: u64,
        use_it: impl FnOnce(&[u8]) -> T,
    ) -> Result<T, Failure> {
        let owner = caller.plugin().unwrap_or("");
        match self.lock().blobs.get(&id) {
            Some((held_by, bytes)) if held_by == owner => Ok(use_it(bytes)),
            _ => Err(Error::not_found(format!("there is no blob {id}")).into()),
        }
    }
}

impl Blob for FakeBlob {
    fn read(&self, caller: Caller, request: Read) -> BoxFuture<'_, Result<Bytes, Failure>> {
        Box::pin(async move {
            self.with(&caller, request.id, |bytes| {
                let start = bytes
                    .len()
                    .min(request.offset.try_into().unwrap_or(usize::MAX));
                let wanted = request.length.unwrap_or(u64::MAX);
                let taken = bytes[start..]
                    .len()
                    .min(wanted.try_into().unwrap_or(usize::MAX));
                Bytes(bytes[start..start + taken].to_vec())
            })
        })
    }

    fn size(&self, caller: Caller, request: Id) -> BoxFuture<'_, Result<u64, Failure>> {
        Box::pin(async move { self.with(&caller, request.id, |bytes| bytes.len() as u64) })
    }

    fn save(&self, caller: Caller, request: Save) -> BoxFuture<'_, Result<Saved, Failure>> {
        Box::pin(async move {
            self.with(&caller, request.id, |_| ())?;
            let path = request.path.clone();
            self.lock().saved.push(request);
            Ok(Saved { path })
        })
    }

    fn release(&self, caller: Caller, request: Id) -> BoxFuture<'_, Result<bool, Failure>> {
        Box::pin(async move {
            let there = self.with(&caller, request.id, |_| ()).is_ok();
            if there {
                self.lock().blobs.remove(&request.id);
            }
            Ok(there)
        })
    }
}
