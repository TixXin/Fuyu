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

/// The most bytes one `read` hands over: what still fits in one message once it is Base64.
pub const MAX_READ: u64 = 3_000_000;

/// How many bytes [`each_piece`] reads at a time.
pub const PIECE: u64 = 512 * 1024;

/// Reads a whole blob a piece at a time, whatever its size, and answers how many bytes it had.
pub async fn each_piece(blob: &dyn Blob, id: u64, mut take: impl FnMut(&[u8])) -> Result<u64, Failure> {
    let size = blob.size(Caller::default(), Id { id }).await?;
    read_pieces(blob, id, size, &mut take).await
}

async fn read_pieces(blob: &dyn Blob, id: u64, size: u64, mut take: impl FnMut(&[u8])) -> Result<u64, Failure> {
    let mut offset = 0;
    while offset < size {
        let length = PIECE.min(size - offset);
        let request = Read { id, offset, length: Some(length) };
        let bytes = blob.read(Caller::default(), request).await?.0;
        if bytes.is_empty() || bytes.len() as u64 > length {
            return Err(Failure::new(Failure::BAD_RESULT, "invalid blob piece"));
        }
        offset += bytes.len() as u64;
        take(&bytes);
    }
    Ok(offset)
}

/// 先查总大小，超过上限就不读。借用的 blob 仍归原主。
pub async fn read_bytes(blob: &dyn Blob, id: u64, limit: u64) -> Result<Bytes, Failure> {
    let size = blob.size(Caller::default(), Id { id }).await?;
    let mut data = Vec::new();
    if size > limit || usize::try_from(size).ok().is_none_or(|len| data.try_reserve_exact(len).is_err()) {
        return Err(Failure::new(Failure::TOO_LARGE, "blob exceeds read limit"));
    }
    read_pieces(blob, id, size, |piece| data.extend_from_slice(piece)).await?;
    Ok(Bytes(data))
}

/// 只交自己持有的编号。任务成功或返回错误后逐个释放，重复编号只放一次。
/// 除非任务正常跑完，否则无法等待异步释放。释放失败记日志，保留任务原来的结果。
pub async fn with_owned<T>(blob: &dyn Blob, ids: impl IntoIterator<Item = u64>, work: impl Future<Output = T>) -> T {
    let mut ids: Vec<_> = ids.into_iter().collect();
    ids.sort_unstable();
    ids.dedup();
    let result = work.await;
    for id in ids {
        if let Err(failure) = blob.release(Caller::default(), Id { id }).await {
            eprintln!("could not release blob: {}", failure.code);
        }
    }
    result
}

/// The most bytes one plugin holds in blobs at a time. Past it, making a blob answers
/// [`Code::Busy`](crate::Code::Busy) until something is released. Every blob counts as at least
/// 4 KiB.
pub const MAX_HELD: u64 = 512 * 1024 * 1024;

/// The most bytes all blobs together hold, counted the same way.
pub const MAX_HELD_BY_ALL: u64 = 1024 * 1024 * 1024;

/// The longest one [`Lend`] can last, in seconds.
pub const MAX_LEND_SECONDS: u32 = 3600;

/// How many plugins one blob can be lent to at a time. Past it, lending answers
/// [`Code::Busy`](crate::Code::Busy).
pub const MAX_BORROWERS: usize = 16;

/// One blob.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[non_exhaustive]
pub struct Id {
    /// The id the main program gave.
    pub id: u64,
}

impl Id {
    pub const fn new(id: u64) -> Self {
        Self { id }
    }
}

/// A range of a blob.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[non_exhaustive]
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

impl Read {
    pub fn new(id: u64) -> Self {
        Self { id, offset: Default::default(), length: None }
    }
}

fuyu_api::setters!(Read { with_offset => offset: u64, with_length => length: Option<u64> });

/// Write a blob to a file.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[non_exhaustive]
pub struct Save {
    /// The blob.
    pub id: u64,
    /// Relative to the plugin's data folder, or a full path. The folder must exist.
    pub path: String,
}

impl Save {
    pub const fn new(id: u64, path: String) -> Self {
        Self { id, path }
    }
}

/// Where a blob was written.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[non_exhaustive]
pub struct Saved {
    /// The full path, with forward slashes.
    pub path: String,
}

impl Saved {
    pub const fn new(path: String) -> Self {
        Self { path }
    }
}

/// Lend a blob to another plugin.
///
/// The borrower can [`read`](Blob::read) it, ask its [`size`](Blob::size), draw it as a picture
/// and put it in the body of its own `net/v1` requests. It cannot save, release or lend it, and no other
/// capability takes it from the borrower. The loan ends after `seconds` or when the blob is
/// released, whichever comes first.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[non_exhaustive]
pub struct Lend {
    /// A blob of your own.
    pub id: u64,
    /// The full id of the plugin that may read it.
    pub plugin: String,
    /// For how long, from 1 to [`MAX_LEND_SECONDS`].
    pub seconds: u32,
}

impl Lend {
    pub const fn new(id: u64, plugin: String, seconds: u32) -> Self {
        Self { id, plugin, seconds }
    }
}

service! {
    /// Large data held by the main program.
    pub trait Blob as BlobV1 = "blob/v1" {
        /// Read a range of a blob of your own or one lent to you.
        async fn read(Read) -> Bytes;
        /// The size in bytes of a blob of your own or one lent to you.
        async fn size(Id) -> u64;
        /// Write it to a file, replacing what was there.
        async fn save(Save) -> Saved;
        /// Let it go; answers whether it was there.
        async fn release(Id) -> bool;
        /// Lend it to another plugin for a while; lending again to the same plugin replaces
        /// the time. Answers `not-found` for a blob that is not your own.
        async fn lend(Lend) -> ();
    }
}

#[derive(Default)]
struct Held {
    next: u64,
    blobs: HashMap<u64, (String, Vec<u8>)>,
    lent: HashMap<(u64, String), u32>,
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

    /// Let `seconds` go by, so that loans run out.
    pub fn pass(&self, seconds: u32) {
        self.lock().lent.retain(|_, left| {
            *left = left.saturating_sub(seconds);
            *left > 0
        });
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
            _ => Err(missing(id)),
        }
    }

    fn seen<T>(
        &self,
        caller: &Caller,
        id: u64,
        use_it: impl FnOnce(&[u8]) -> T,
    ) -> Result<T, Failure> {
        let who = caller.plugin().unwrap_or("");
        let held = self.lock();
        let lent = held.lent.contains_key(&(id, who.to_owned()));
        match held.blobs.get(&id) {
            Some((held_by, bytes)) if held_by == who || lent => Ok(use_it(bytes)),
            _ => Err(missing(id)),
        }
    }

    fn keep_lent(&self, caller: &Caller, request: Lend) -> Result<(), Failure> {
        let owner = caller.plugin().unwrap_or("");
        let Lend {
            id,
            plugin,
            seconds,
        } = request;
        if plugin.is_empty() || plugin == owner {
            return Err(Error::invalid("lend to another plugin").into());
        }
        if !(1..=MAX_LEND_SECONDS).contains(&seconds) {
            return Err(Error::invalid(format!(
                "a loan lasts 1 to {MAX_LEND_SECONDS} seconds"
            ))
            .into());
        }
        self.with(caller, id, |_| ())?;
        let mut held = self.lock();
        let loan = (id, plugin);
        let borrowers = held.lent.keys().filter(|(lent, _)| *lent == id).count();
        if !held.lent.contains_key(&loan) && borrowers >= MAX_BORROWERS {
            return Err(Error::busy("lent to too many plugins").into());
        }
        held.lent.insert(loan, seconds);
        Ok(())
    }
}

fn missing(id: u64) -> Failure {
    Error::not_found(format!("there is no blob {id}")).into()
}

impl Blob for FakeBlob {
    fn read(&self, caller: Caller, request: Read) -> BoxFuture<'_, Result<Bytes, Failure>> {
        Box::pin(async move {
            let size = self.seen(&caller, request.id, |bytes| bytes.len() as u64)?;
            let rest = size.saturating_sub(request.offset);
            if request.length.map_or(rest, |wanted| wanted.min(rest)) > MAX_READ {
                return Err(Error::invalid(format!("one read gives at most {MAX_READ} bytes")).into());
            }
            self.seen(&caller, request.id, |bytes| {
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
        Box::pin(async move { self.seen(&caller, request.id, |bytes| bytes.len() as u64) })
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
                let mut held = self.lock();
                held.blobs.remove(&request.id);
                held.lent.retain(|(id, _), _| *id != request.id);
            }
            Ok(there)
        })
    }

    fn lend(&self, caller: Caller, request: Lend) -> BoxFuture<'_, Result<(), Failure>> {
        Box::pin(async move { self.keep_lent(&caller, request) })
    }
}

#[cfg(test)]
mod tests {
    use std::{
        future::Future,
        pin::pin,
        sync::Arc,
        task::{Context, Poll, Waker},
    };

    use super::*;

    fn now<T>(future: impl Future<Output = T>) -> T {
        match pin!(future).poll(&mut Context::from_waker(Waker::noop())) {
            Poll::Ready(value) => value,
            Poll::Pending => panic!("the fake answers at once"),
        }
    }

    #[test]
    fn a_blob_of_any_size_is_read_a_piece_at_a_time() {
        let fake = FakeBlob::default();
        for size in [0, 1, PIECE, 5 * PIECE + 7] {
            let whole: Vec<u8> = (0..size).map(|at| (at % 251) as u8).collect();
            let id = fake.put("", whole.clone());
            let mut read = Vec::new();
            assert_eq!(now(each_piece(&fake, id, |piece| read.extend_from_slice(piece))).unwrap(), size);
            assert!(read == whole);
            let all = now(fake.read(Caller::default(), Read { id, offset: 0, length: None }));
            assert_eq!(all.is_ok(), size <= MAX_READ);
        }
    }

    #[test]
    fn a_loan_lets_another_plugin_look_until_it_runs_out() {
        let fake = FakeBlob::default();
        let caller = |plugin: &str| Caller::of(&Arc::from(plugin));
        let id = fake.put("a", b"picture".to_vec());
        let lend = |plugin: &str, seconds| Lend {
            id,
            plugin: plugin.into(),
            seconds,
        };
        let size = |plugin: &str| now(fake.size(caller(plugin), Id { id }));
        assert!(size("b").is_err());
        assert!(now(fake.lend(caller("b"), lend("c", 10))).is_err());
        assert!(now(fake.lend(caller("a"), lend("a", 10))).is_err());
        assert!(now(fake.lend(caller("a"), lend("b", 0))).is_err());
        assert!(now(fake.lend(caller("a"), lend("b", MAX_LEND_SECONDS + 1))).is_err());
        now(fake.lend(caller("a"), lend("b", 10))).unwrap();
        assert_eq!(size("b"), Ok(7));
        assert!(now(fake.lend(caller("b"), lend("c", 10))).is_err());
        assert_eq!(now(fake.release(caller("b"), Id { id })), Ok(false));
        fake.pass(9);
        assert_eq!(size("b"), Ok(7));
        fake.pass(1);
        assert!(size("b").is_err());
        now(fake.lend(caller("a"), lend("b", 10))).unwrap();
        assert_eq!(now(fake.release(caller("a"), Id { id })), Ok(true));
        assert!(size("b").is_err());
    }
}
