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
    path::to_slash,
    place::{self, Places},
    replace,
    trace::Touch,
};

pub use service::BlobService;

const SPILL: usize = 8 * 1024 * 1024;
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

struct Inner {
    folder: PathBuf,
    places: Places,
    next: AtomicU64,
    held: Mutex<HashMap<u64, (String, Data)>>,
}

#[derive(Clone)]
pub struct Blobs {
    inner: Arc<Inner>,
}

impl Blobs {
    pub fn new(folder: PathBuf, places: Places) -> Self {
        clear_leftovers(&folder);
        let inner = Inner {
            folder,
            places,
            next: AtomicU64::new(1),
            held: Mutex::default(),
        };
        Self {
            inner: Arc::new(inner),
        }
    }

    pub fn put(&self, owner: &str, bytes: Vec<u8>) -> Result<u64> {
        if bytes.len() <= SPILL {
            return Ok(self.keep(owner, Data::Memory(Arc::new(bytes))));
        }
        let id = self.inner.next.fetch_add(1, Ordering::SeqCst);
        let spilled = self.spill(id, &bytes, &mut io::empty())?;
        self.lock().insert(id, (owner.to_owned(), spilled));
        Ok(id)
    }

    pub fn put_from(&self, owner: &str, source: &mut dyn Read) -> Result<u64> {
        let unread =
            |error: io::Error| Error::failed(format!("the data could not be read: {error}"));
        let mut first = Vec::new();
        source
            .take(SPILL as u64 + 1)
            .read_to_end(&mut first)
            .map_err(unread)?;
        if first.len() <= SPILL {
            return self.put(owner, first);
        }
        let id = self.inner.next.fetch_add(1, Ordering::SeqCst);
        let spilled = self.spill(id, &first, source)?;
        self.lock().insert(id, (owner.to_owned(), spilled));
        Ok(id)
    }

    pub fn size(&self, owner: &str, id: u64) -> Result<u64> {
        Ok(self.find(owner, id)?.size())
    }

    pub fn read(&self, owner: &str, id: u64, offset: u64, length: Option<u64>) -> Result<Vec<u8>> {
        let data = self.find(owner, id)?;
        let offset = offset.min(data.size());
        let rest = data.size() - offset;
        let length = length.map_or(rest, |wanted| wanted.min(rest));
        if length > MAX_READ {
            return Err(Error::invalid(format!(
                "one read gives at most {MAX_READ} bytes"
            )));
        }
        data.range(offset, length)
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
        let mut data = self.reader(owner, id)?;
        let place = self.inner.places.reach(owner, path, Touch::Write)?;
        replace::refuse_link(&place.path)?;
        replace::whole(&place.path, !place.outside, |file| {
            io::copy(&mut data, file).map(drop)
        })
        .map_err(|error| place::failed(&place.path, &error))?;
        Ok(to_slash(&place.path))
    }

    pub fn remove(&self, owner: &str, id: u64) -> bool {
        let gone = {
            let mut held = self.lock();
            match held.get(&id) {
                Some((held_by, _)) if held_by == owner => held.remove(&id),
                _ => None,
            }
        };
        gone.is_some()
    }

    pub fn release(&self, owner: &str) {
        let gone: Vec<(String, Data)> = {
            let mut held = self.lock();
            let ids: Vec<u64> = held
                .iter()
                .filter(|(_, (held_by, _))| held_by == owner)
                .map(|(id, _)| *id)
                .collect();
            ids.iter().filter_map(|id| held.remove(id)).collect()
        };
        drop(gone);
    }

    fn keep(&self, owner: &str, data: Data) -> u64 {
        let id = self.inner.next.fetch_add(1, Ordering::SeqCst);
        self.lock().insert(id, (owner.to_owned(), data));
        id
    }

    fn spill(&self, id: u64, first: &[u8], rest: &mut dyn Read) -> Result<Data> {
        let folder = &self.inner.folder;
        fs::create_dir_all(folder).map_err(|error| place::failed(folder, &error))?;
        let path = folder.join(format!("{}-{id}.{SUFFIX}", std::process::id()));
        let mut spilled = Spilled { path, size: 0 };
        let written = File::create(&spilled.path).and_then(|mut file| {
            file.write_all(first)?;
            Ok(first.len() as u64 + io::copy(rest, &mut file)?)
        });
        spilled.size = written.map_err(|error| place::failed(&spilled.path, &error))?;
        Ok(Data::Spilled(Arc::new(spilled)))
    }

    fn find(&self, owner: &str, id: u64) -> Result<Data> {
        match self.lock().get(&id) {
            Some((held_by, data)) if held_by == owner => Ok(data.clone()),
            _ => Err(Error::not_found(format!("there is no blob {id}"))),
        }
    }

    fn lock(&self) -> MutexGuard<'_, HashMap<u64, (String, Data)>> {
        self.inner
            .held
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
    }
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
