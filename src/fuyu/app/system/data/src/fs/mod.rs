mod edit;
mod leads;
mod service;
#[cfg(any(windows, test))]
mod shortcut;
mod stat;
mod watch;

#[cfg(target_os = "macos")]
mod mac;
#[cfg(windows)]
mod win;

#[cfg(target_os = "macos")]
use mac as system;
#[cfg(windows)]
use win as system;

use std::{
    collections::HashMap,
    fs::{self, File},
    io::{self, Read, Seek},
    path::Path,
    sync::{
        Arc, Mutex, MutexGuard, PoisonError,
        atomic::{AtomicU64, Ordering},
    },
    time::{Duration, UNIX_EPOCH},
};

use app_system_base::{
    Error, Result,
    blob::Blobs,
    ledger::Ledger,
    path::to_slash,
    place::{self, Place, Places},
    replace,
    trace::Touch,
};
use fuyu_system_base::{Bytes, Content, blob::MAX_READ};
use fuyu_system_data::fs::{
    Contents, Entry, Kind, KnownDirs, Listing, MAX_ENTRIES, Put, Read as Range, Remove, Rename,
};

pub use service::FsService;

pub trait Bin: Send + Sync {
    fn put(&self, path: &Path) -> Result<()>;
}

struct SystemBin;

impl Bin for SystemBin {
    fn put(&self, path: &Path) -> Result<()> {
        system::trash(path)
    }
}

struct Inner {
    places: Places,
    blobs: Blobs,
    ledger: Arc<dyn Ledger>,
    editing: Mutex<()>,
    bin: Arc<dyn Bin>,
    disks: stat::Disks,
    stat_wait: Duration,
    watches: Mutex<HashMap<u64, watch::Watching>>,
    next: AtomicU64,
}

#[derive(Clone)]
pub struct Fs {
    inner: Arc<Inner>,
}

impl Fs {
    pub fn new(places: Places, blobs: Blobs, ledger: Arc<dyn Ledger>) -> Self {
        Self::build(places, blobs, ledger, Arc::new(SystemBin), stat::WAIT)
    }

    fn build(
        places: Places,
        blobs: Blobs,
        ledger: Arc<dyn Ledger>,
        bin: Arc<dyn Bin>,
        stat_wait: Duration,
    ) -> Self {
        let inner = Inner {
            places,
            blobs,
            ledger,
            editing: Mutex::new(()),
            bin,
            disks: stat::Disks::default(),
            stat_wait,
            watches: Mutex::default(),
            next: AtomicU64::new(1),
        };
        Self {
            inner: Arc::new(inner),
        }
    }

    pub fn read(&self, owner: &str, request: &Range) -> Result<Contents> {
        let places = &self.inner.places;
        let path = places.follow(owner, &request.path, Touch::Read)?.path;
        let failed = |error: io::Error| place::failed(&path, &error);
        let found = match fs::metadata(&path) {
            Ok(found) => found,
            #[cfg(target_os = "macos")]
            Err(error)
                if error.kind() == io::ErrorKind::NotFound && mac::is_icloud_placeholder(&path) =>
            {
                return Err(Error::unreachable(format!(
                    "{} has not been downloaded from iCloud yet",
                    path.display()
                )));
            }
            Err(error) => return Err(failed(error)),
        };
        if !found.is_file() {
            return Err(Error::invalid(format!("{} is not a file", path.display())));
        }
        let mut file = File::open(&path).map_err(failed)?;
        file.seek(io::SeekFrom::Start(request.offset.min(found.len())))
            .map_err(failed)?;
        let length = request.length.unwrap_or(u64::MAX);
        let content = if request.blob {
            Content::Blob(self.inner.blobs.put_from(owner, &mut file.take(length))?)
        } else {
            let mut bytes = Vec::new();
            file.take(length.min(MAX_READ + 1))
                .read_to_end(&mut bytes)
                .map_err(failed)?;
            if bytes.len() as u64 > MAX_READ {
                return Err(Error::invalid(format!(
                    "one read gives at most {MAX_READ} bytes; ask for a range or a blob"
                )));
            }
            Content::Bytes(Bytes(bytes))
        };
        Ok(Contents {
            content,
            size: found.len(),
        })
    }

    pub fn write(&self, owner: &str, request: Put) -> Result<()> {
        let mut data = self.source(owner, request.content)?;
        let place = self.writable(owner, &request.path)?;
        replace::whole(&place.path, !place.outside, |file| {
            io::copy(&mut data, file).map(drop)
        })
        .map_err(|error| place::failed(&place.path, &error))
    }

    pub fn append(&self, owner: &str, request: Put) -> Result<()> {
        let mut data = self.source(owner, request.content)?;
        let place = self.writable(owner, &request.path)?;
        let mut options = fs::OpenOptions::new();
        options.append(true).create(true);
        #[cfg(unix)]
        if !place.outside {
            std::os::unix::fs::OpenOptionsExt::mode(&mut options, 0o600);
        }
        replace::retrying(|| options.open(&place.path))
            .and_then(|mut file| io::copy(&mut data, &mut file))
            .map(drop)
            .map_err(|error| place::failed(&place.path, &error))
    }

    pub fn list(&self, owner: &str, path: &str) -> Result<Listing> {
        let path = self.inner.places.follow(owner, path, Touch::Read)?.path;
        let failed = |error: io::Error| place::failed(&path, &error);
        if !fs::metadata(&path).map_err(failed)?.is_dir() {
            return Err(Error::invalid(format!(
                "{} is not a folder",
                path.display()
            )));
        }
        let mut entries: Vec<Entry> = fs::read_dir(&path)
            .map_err(failed)?
            .filter_map(|found| {
                let found = found.ok()?;
                let metadata = found.metadata().ok()?;
                Some(Entry {
                    name: found.file_name().to_string_lossy().into_owned(),
                    kind: kind(&metadata),
                    size: size(&metadata),
                    modified_ms: modified_ms(&metadata),
                })
            })
            .collect();
        entries.sort_by(|one, two| one.name.cmp(&two.name));
        let truncated = entries.len() > MAX_ENTRIES;
        entries.truncate(MAX_ENTRIES);
        Ok(Listing { entries, truncated })
    }

    pub fn create_dir(&self, owner: &str, path: &str) -> Result<()> {
        let path = self.inner.places.reach(owner, path, Touch::Write)?.path;
        fs::create_dir_all(&path).map_err(|error| place::failed(&path, &error))
    }

    pub fn rename(&self, owner: &str, request: &Rename) -> Result<()> {
        let places = &self.inner.places;
        let from = places.reach(owner, &request.from, Touch::Delete)?;
        let to = places.reach(owner, &request.to, Touch::Write)?;
        if !to.outside {
            places.note(owner, &from, Touch::Read);
        }
        let (from, to) = (from.path, to.path);
        not_a_drive(&from)?;
        not_a_drive(&to)?;
        let found = fs::symlink_metadata(&from).map_err(|error| place::failed(&from, &error))?;
        let same = app_system_base::files::same_path(&from, &to);
        if !request.replace
            && let Ok(existing) = fs::symlink_metadata(&to)
        {
            #[cfg(target_os = "macos")]
            let same = same && same_inode(&found, &existing);
            #[cfg(not(target_os = "macos"))]
            let _ = existing;
            if !same {
                return Err(Error::invalid(format!("{} already exists", to.display())));
            }
        }
        match replace::retrying(|| fs::rename(&from, &to)) {
            Err(error) if error.kind() == io::ErrorKind::CrossesDevices => {
                carry_over(&from, &to, &found)
            }
            done => done.map_err(|error| place::failed(&from, &error)),
        }
    }

    pub fn remove(&self, owner: &str, request: &Remove) -> Result<()> {
        let places = &self.inner.places;
        let place = places.reach(owner, &request.path, Touch::Delete)?;
        let path = &place.path;
        not_a_drive(path)?;
        let failed = |error: io::Error| place::failed(path, &error);
        let found = fs::symlink_metadata(path).map_err(failed)?;
        if found.is_dir()
            && !request.recursive
            && fs::read_dir(path).map_err(failed)?.next().is_some()
        {
            return Err(Error::invalid(format!("{} is not empty", path.display())));
        }
        if !request.permanent && (owner.is_empty() || place.outside) {
            return self.inner.bin.put(path);
        }
        let done = if found.file_type().is_symlink() {
            fs::remove_file(path).or_else(|_| fs::remove_dir(path))
        } else if !found.is_dir() {
            replace::retrying(|| fs::remove_file(path))
        } else if request.recursive {
            fs::remove_dir_all(path)
        } else {
            fs::remove_dir(path)
        };
        done.map_err(failed)
    }

    pub fn trash(&self, owner: &str, path: &str) -> Result<()> {
        let path = self.inner.places.reach(owner, path, Touch::Delete)?.path;
        not_a_drive(&path)?;
        fs::symlink_metadata(&path).map_err(|error| place::failed(&path, &error))?;
        self.inner.bin.put(&path)
    }

    pub fn known_dirs(&self, owner: &str) -> Result<KnownDirs> {
        let mut known = match self.inner.places.user_home() {
            Some(home) => under(home),
            None => system::known_dirs(),
        };
        if !owner.is_empty() {
            known.data = Some(to_slash(&self.inner.places.data_folder(owner)?));
        }
        Ok(known)
    }

    pub fn release(&self, owner: &str) {
        self.watches().retain(|_, watching| {
            let theirs = watching.owner == owner;
            if theirs {
                watching.stop.set();
            }
            !theirs
        });
    }

    fn writable(&self, owner: &str, path: &str) -> Result<Place> {
        let place = self.inner.places.reach(owner, path, Touch::Write)?;
        replace::refuse_link(&place.path)?;
        if place.path.is_dir() {
            return Err(Error::invalid(format!(
                "{} is a folder",
                place.path.display()
            )));
        }
        Ok(place)
    }

    fn source(&self, owner: &str, content: Content) -> Result<Box<dyn Read + Send>> {
        Ok(match content {
            Content::Text(text) => Box::new(io::Cursor::new(text.into_bytes())),
            Content::Bytes(bytes) => Box::new(io::Cursor::new(bytes.0)),
            Content::Blob(id) => self.inner.blobs.reader(owner, id)?,
        })
    }

    fn editing(&self) -> MutexGuard<'_, ()> {
        let editing = &self.inner.editing;
        editing.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn watches(&self) -> MutexGuard<'_, HashMap<u64, watch::Watching>> {
        self.inner
            .watches
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
    }

    fn number(&self) -> u64 {
        self.inner.next.fetch_add(1, Ordering::SeqCst)
    }
}

fn under(home: &Path) -> KnownDirs {
    let at = |parts: &[&str]| {
        let path = parts.iter().fold(home.to_owned(), |path, part| path.join(part));
        Some(to_slash(&path))
    };
    let (videos, config, local_data, temp) = if cfg!(target_os = "macos") {
        let support = ["Library", "Application Support"];
        (at(&["Movies"]), at(&support), at(&support), at(&["tmp"]))
    } else {
        (
            at(&["Videos"]),
            at(&["AppData", "Roaming"]),
            at(&["AppData", "Local"]),
            at(&["AppData", "Local", "Temp"]),
        )
    };
    KnownDirs {
        home: at(&[]),
        desktop: at(&["Desktop"]),
        documents: at(&["Documents"]),
        downloads: at(&["Downloads"]),
        pictures: at(&["Pictures"]),
        music: at(&["Music"]),
        videos,
        config,
        local_data,
        temp,
        data: None,
    }
}

#[cfg(target_os = "macos")]
fn same_inode(first: &fs::Metadata, second: &fs::Metadata) -> bool {
    use std::os::unix::fs::MetadataExt;
    first.dev() == second.dev() && first.ino() == second.ino()
}

fn not_a_drive(path: &Path) -> Result<()> {
    if path.file_name().is_none() {
        return Err(Error::invalid("a whole drive is not moved or removed"));
    }
    Ok(())
}

fn carry_over(from: &Path, to: &Path, found: &fs::Metadata) -> Result<()> {
    if !found.is_file() {
        return Err(Error::unsupported(
            "a folder or a link cannot be moved to another drive yet",
        ));
    }
    replace::whole(to, false, |file| {
        io::copy(&mut File::open(from)?, file).map(drop)
    })
    .map_err(|error| place::failed(to, &error))?;
    replace::retrying(|| fs::remove_file(from)).map_err(|error| place::failed(from, &error))
}

fn kind(found: &fs::Metadata) -> Kind {
    let kind = found.file_type();
    if kind.is_symlink() {
        Kind::Link
    } else if kind.is_dir() {
        Kind::Dir
    } else if kind.is_file() {
        Kind::File
    } else {
        Kind::Other
    }
}

fn size(found: &fs::Metadata) -> u64 {
    if found.is_file() { found.len() } else { 0 }
}

fn modified_ms(found: &fs::Metadata) -> Option<i64> {
    let modified = found.modified().ok()?;
    match modified.duration_since(UNIX_EPOCH) {
        Ok(after) => i64::try_from(after.as_millis()).ok(),
        Err(before) => i64::try_from(before.duration().as_millis())
            .ok()
            .map(|millis| -millis),
    }
}

#[cfg(test)]
mod tests;
