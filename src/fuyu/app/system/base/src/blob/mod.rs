mod lend;
mod quota;
mod service;

use std::{
    collections::HashMap,
    fs::{self, File},
    io::{self, Read, Seek, Write},
    path::{Path, PathBuf},
    sync::{
        Arc, Mutex, MutexGuard, PoisonError,
        atomic::{AtomicU64, Ordering},
    },
};

use fuyu_system_base::blob::MAX_READ;

use crate::{
    Error, Result,
    clock::{Clock, SystemClock},
    path::to_slash,
    place::{self, Places},
    replace,
    reply::{Call, Calls},
    trace::Touch,
};

use quota::{Limits, Used, charge};

pub use lend::Loan;
pub use service::BlobService;

const SPILL: usize = 8 * 1024 * 1024;
const CHUNK: usize = 64 * 1024;
const SUFFIX: &str = "blob";

struct Spilled {
    path: PathBuf,
    size: u64,
}

impl Drop for Spilled {
    fn drop(&mut self) {
        let _ = fs::remove_file(&self.path);
    }
}

struct Shared(Arc<Vec<u8>>);

impl AsRef<[u8]> for Shared {
    fn as_ref(&self) -> &[u8] {
        &self.0
    }
}

#[derive(Clone)]
enum Data {
    Memory(Arc<Vec<u8>>),
    Spilled(Arc<Spilled>),
}

impl Data {
    fn size(&self) -> u64 {
        match self {
            Self::Memory(bytes) => bytes.len() as u64,
            Self::Spilled(file) => file.size,
        }
    }

    fn range(&self, offset: u64, length: u64) -> Result<Vec<u8>> {
        match self {
            Self::Memory(bytes) => {
                let start = offset as usize;
                Ok(bytes[start..start + length as usize].to_vec())
            }
            Self::Spilled(spilled) => {
                let mut bytes = Vec::with_capacity(length as usize);
                File::open(&spilled.path)
                    .and_then(|mut file| {
                        file.seek(io::SeekFrom::Start(offset))?;
                        file.take(length).read_to_end(&mut bytes)
                    })
                    .map_err(|error| place::failed(&spilled.path, &error))?;
                Ok(bytes)
            }
        }
    }
}

#[derive(Default)]
struct Book {
    held: HashMap<u64, (String, Data)>,
    lent: HashMap<u64, HashMap<String, lend::Access>>,
    used: Used,
    in_memory: u64,
}

impl Book {
    fn make_room(&mut self, size: u64, limit: u64) -> bool {
        let fits = size <= limit.saturating_sub(self.in_memory);
        if fits {
            self.in_memory += size;
        }
        fits
    }

    fn take_out(&mut self, id: u64) -> Option<Data> {
        let (owner, data) = self.held.remove(&id)?;
        self.lent.remove(&id);
        self.used.give_back(&owner, charge(data.size()));
        if let Data::Memory(_) = data {
            self.in_memory -= data.size();
        }
        Some(data)
    }
}

struct Claim<'a> {
    blobs: &'a Blobs,
    owner: &'a str,
    taken: u64,
}

impl Claim<'_> {
    fn cover(&mut self, size: u64) -> Result<()> {
        let wanted = charge(size);
        if wanted > self.taken {
            let limits = self.blobs.inner.limits;
            let more = wanted - self.taken;
            self.blobs.lock().used.take(self.owner, more, limits)?;
            self.taken = wanted;
        }
        Ok(())
    }

    fn keep(mut self, id: u64, data: Data) -> u64 {
        let owner = self.owner.to_owned();
        self.blobs.lock().held.insert(id, (owner, data));
        self.taken = 0;
        id
    }
}

impl Drop for Claim<'_> {
    fn drop(&mut self) {
        if self.taken > 0 {
            self.blobs.lock().used.give_back(self.owner, self.taken);
        }
    }
}

struct Inner {
    calls: Calls,
    folder: PathBuf,
    places: Places,
    limits: Limits,
    clock: Box<dyn Clock>,
    next: AtomicU64,
    book: Mutex<Book>,
}

#[derive(Clone)]
pub struct Blobs {
    inner: Arc<Inner>,
}

impl Blobs {
    pub fn new(folder: PathBuf, places: Places) -> Self {
        Self::build(folder, places, Limits::default())
    }

    fn build(folder: PathBuf, places: Places, limits: Limits) -> Self {
        clear_leftovers(&folder);
        let inner = Inner {
            calls: Calls::new(8).with_per_owner(4),
            folder,
            places,
            limits,
            clock: Box::new(SystemClock),
            next: AtomicU64::new(1),
            book: Mutex::default(),
        };
        Self {
            inner: Arc::new(inner),
        }
    }

    pub fn put(&self, owner: &str, mut bytes: Vec<u8>) -> Result<u64> {
        let size = bytes.len() as u64;
        let mut claim = self.claim(owner);
        claim.cover(size)?;
        let id = self.number();
        let limit = self.inner.limits.memory;
        let data = if bytes.len() <= SPILL && self.lock().make_room(size, limit) {
            bytes.shrink_to_fit();
            Data::Memory(Arc::new(bytes))
        } else {
            self.spill(&mut claim, id, &bytes, &mut io::empty())?
        };
        Ok(claim.keep(id, data))
    }

    pub fn put_from(&self, owner: &str, source: &mut dyn Read) -> Result<u64> {
        let mut first = Vec::new();
        source
            .take(SPILL as u64 + 1)
            .read_to_end(&mut first)
            .map_err(|error| unread(&error))?;
        if first.len() <= SPILL {
            return self.put(owner, first);
        }
        let mut claim = self.claim(owner);
        let id = self.number();
        let data = self.spill(&mut claim, id, &first, source)?;
        Ok(claim.keep(id, data))
    }

    pub fn adopt(&self, owner: &str, source: &Path) -> Result<(u64, u64)> {
        let size = fs::metadata(source)
            .map_err(|error| place::failed(source, &error))?
            .len();
        let mut claim = self.claim(owner);
        claim.cover(size)?;
        let id = self.number();
        let folder = &self.inner.folder;
        fs::create_dir_all(folder).map_err(|error| place::failed(folder, &error))?;
        let path = folder.join(format!("{}-{id}.{SUFFIX}", std::process::id()));
        if fs::rename(source, &path).is_ok() {
            let spilled = Spilled { path, size };
            return Ok((claim.keep(id, Data::Spilled(Arc::new(spilled))), size));
        }
        let spilled = Spilled { path, size };
        let failed = |error: io::Error| place::failed(&spilled.path, &error);
        let mut reader = File::open(source).map_err(|error| place::failed(source, &error))?;
        let mut writer = File::create(&spilled.path).map_err(failed)?;
        let mut chunk = vec![0; CHUNK];
        loop {
            let got = match reader.read(&mut chunk) {
                Ok(0) => break,
                Ok(got) => got,
                Err(error) if error.kind() == io::ErrorKind::Interrupted => continue,
                Err(error) => return Err(unread(&error)),
            };
            writer.write_all(&chunk[..got]).map_err(failed)?;
        }
        writer.flush().map_err(failed)?;
        drop(reader);
        let _ = fs::remove_file(source);
        Ok((claim.keep(id, Data::Spilled(Arc::new(spilled))), size))
    }

    pub fn size(&self, owner: &str, id: u64) -> Result<u64> {
        Ok(self.visible(owner, id)?.size())
    }

    pub fn read(&self, owner: &str, id: u64, offset: u64, length: Option<u64>) -> Result<Vec<u8>> {
        let data = self.visible(owner, id)?;
        let (offset, length) = slice_range(data.size(), offset, length)?;
        data.range(offset, length)
    }

    pub(crate) fn read_memory(
        &self,
        owner: &str,
        id: u64,
        offset: u64,
        length: Option<u64>,
    ) -> Result<Option<Vec<u8>>> {
        let data = self.visible(owner, id)?;
        let (offset, length) = slice_range(data.size(), offset, length)?;
        match data {
            Data::Memory(_) => data.range(offset, length).map(Some),
            Data::Spilled(_) => Ok(None),
        }
    }

    pub fn bytes(&self, owner: &str, id: u64) -> Result<Arc<Vec<u8>>> {
        match self.find(owner, id)? {
            Data::Memory(bytes) => Ok(bytes),
            data => Ok(Arc::new(data.range(0, data.size())?)),
        }
    }

    pub fn reader(&self, owner: &str, id: u64) -> Result<Box<dyn Read + Send>> {
        Ok(match self.find(owner, id)? {
            Data::Memory(bytes) => Box::new(io::Cursor::new(Shared(bytes))),
            Data::Spilled(spilled) => Box::new(
                File::open(&spilled.path).map_err(|error| place::failed(&spilled.path, &error))?,
            ),
        })
    }

    pub fn save(&self, owner: &str, id: u64, path: &str) -> Result<String> {
        self.save_for(owner, id, path, &Call::default())
    }

    pub fn save_for(&self, owner: &str, id: u64, path: &str, call: &Call) -> Result<String> {
        let mut data = self.reader(owner, id)?;
        let place = self.inner.places.reach(owner, path, Touch::Write)?;
        replace::refuse_link(&place.path)?;
        replace::publish(&place.path, !place.outside, true, call, |file| {
            replace::copy(&mut data, file, call)
        })
        .map_err(|error| place::failed(&place.path, &error))?;
        Ok(to_slash(&place.path))
    }

    pub fn remove(&self, owner: &str, id: u64) -> bool {
        let gone = {
            let mut book = self.lock();
            match book.held.get(&id) {
                Some((held_by, _)) if held_by == owner => book.take_out(id),
                _ => None,
            }
        };
        gone.is_some()
    }

    pub fn release(&self, owner: &str) {
        self.inner.calls.release(owner);
        let gone: Vec<Data> = {
            let mut book = self.lock();
            let ids: Vec<u64> = book
                .held
                .iter()
                .filter(|(_, (held_by, _))| held_by == owner)
                .map(|(id, _)| *id)
                .collect();
            ids.into_iter().filter_map(|id| book.take_out(id)).collect()
        };
        drop(gone);
    }

    fn number(&self) -> u64 {
        self.inner.next.fetch_add(1, Ordering::SeqCst)
    }

    fn claim<'a>(&'a self, owner: &'a str) -> Claim<'a> {
        Claim {
            blobs: self,
            owner,
            taken: 0,
        }
    }

    fn spill(
        &self,
        claim: &mut Claim<'_>,
        id: u64,
        first: &[u8],
        rest: &mut dyn Read,
    ) -> Result<Data> {
        claim.cover(first.len() as u64)?;
        let folder = &self.inner.folder;
        fs::create_dir_all(folder).map_err(|error| place::failed(folder, &error))?;
        let path = folder.join(format!("{}-{id}.{SUFFIX}", std::process::id()));
        let mut spilled = Spilled { path, size: 0 };
        let failed = |error: io::Error| place::failed(&spilled.path, &error);
        let mut file = File::create(&spilled.path).map_err(failed)?;
        file.write_all(first).map_err(failed)?;
        spilled.size = first.len() as u64;
        let mut chunk = vec![0; CHUNK];
        loop {
            let got = match rest.read(&mut chunk) {
                Ok(0) => break,
                Ok(got) => got,
                Err(error) if error.kind() == io::ErrorKind::Interrupted => continue,
                Err(error) => return Err(unread(&error)),
            };
            spilled.size += got as u64;
            claim.cover(spilled.size)?;
            file.write_all(&chunk[..got]).map_err(failed)?;
        }
        Ok(Data::Spilled(Arc::new(spilled)))
    }

    fn find(&self, owner: &str, id: u64) -> Result<Data> {
        match self.lock().held.get(&id) {
            Some((held_by, data)) if held_by == owner => Ok(data.clone()),
            _ => Err(missing(id)),
        }
    }

    fn lock(&self) -> MutexGuard<'_, Book> {
        self.inner
            .book
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
    }
}

fn slice_range(size: u64, offset: u64, length: Option<u64>) -> Result<(u64, u64)> {
    let offset = offset.min(size);
    let rest = size - offset;
    let length = length.map_or(rest, |wanted| wanted.min(rest));
    if length > MAX_READ {
        return Err(Error::invalid(format!(
            "one read gives at most {MAX_READ} bytes"
        )));
    }
    Ok((offset, length))
}

fn missing(id: u64) -> Error {
    Error::not_found(format!("there is no blob {id}"))
}

fn unread(error: &io::Error) -> Error {
    Error::failed(format!("the data could not be read: {error}"))
}

fn clear_leftovers(folder: &Path) {
    let Ok(entries) = fs::read_dir(folder) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        if path.extension().is_some_and(|found| found == SUFFIX) {
            let _ = fs::remove_file(path);
        }
    }
}

#[cfg(test)]
mod tests;
