mod edit;
mod leads;
mod service;
#[cfg(any(windows, test))]
mod shortcut;
mod stat;
mod transfer;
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
    files,
    ledger::Ledger,
    path::to_slash,
    place::{self, Place, Places},
    replace,
    reply::{Call, Calls},
    trace::Touch,
};
use fuyu_system_base::{Bytes, Content, blob::MAX_READ};
use fuyu_system_data::fs::{
    Contents, Entry, Kind, KnownDirs, Listing, MAX_ENTRIES, Put, Read as Range, Remove, Rename,
};

pub use service::FsService;

pub trait Bin: Send + Sync {
    fn put(&self, path: &Path) -> Result<()>;

    fn put_for(&self, path: &Path, call: &Call) -> Result<()> {
        call.check()?;
        self.put(path)
    }
}

struct SystemBin;

impl Bin for SystemBin {
    fn put(&self, path: &Path) -> Result<()> {
        self.put_for(path, &Call::default())
    }

    fn put_for(&self, path: &Path, call: &Call) -> Result<()> {
        system::trash(path, call)
    }
}

struct Inner {
    places: Places,
    blobs: Blobs,
    ledger: Arc<dyn Ledger>,
    editing: Mutex<()>,
    calls: Calls,
    transfers: Calls,
    bin: Arc<dyn Bin>,
    disks: stat::Disks,
    stat_wait: Duration,
    scans: watch::Scans,
    watches: Mutex<HashMap<u64, watch::Watching>>,
    next: AtomicU64,
}

#[derive(Clone)]
pub struct Fs {
    inner: Arc<Inner>,
    call: Call,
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
            calls: Calls::new(16),
            transfers: Calls::new(4),
            bin,
            disks: stat::Disks::default(),
            stat_wait,
            scans: watch::Scans::default(),
            watches: Mutex::default(),
            next: AtomicU64::new(1),
        };
        Self {
            inner: Arc::new(inner),
            call: Call::default(),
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
        let mut source = Reading {
            reader: file.take(length),
            call: &self.call,
        };
        let content = if request.blob {
            let id = self.inner.blobs.put_from(owner, &mut source)?;
            if let Err(error) = self.call.check() {
                self.inner.blobs.remove(owner, id);
                return Err(error);
            }
            Content::Blob(id)
        } else {
            let mut bytes = Vec::new();
            source
                .take(MAX_READ + 1)
                .read_to_end(&mut bytes)
                .map_err(failed)?;
            if bytes.len() as u64 > MAX_READ {
                return Err(Error::invalid(format!(
                    "one read gives at most {MAX_READ} bytes; ask for a range or a blob"
                )));
            }
            Content::Bytes(Bytes(bytes))
        };
        Ok(Contents::new(content, found.len()))
    }

    pub fn write(&self, owner: &str, request: Put) -> Result<()> {
        let mut data = self.source(owner, request.content)?;
        let place = self.writable(owner, &request.path)?;
        replace::publish(&place.path, !place.outside, true, &self.call, |file| {
            replace::copy(&mut data, file, &self.call)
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
        replace::retrying(|| {
            self.call.check_io()?;
            options.open(&place.path)
        })
        .and_then(|mut file| replace::copy(&mut data, &mut file, &self.call))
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
        let mut entries = Vec::new();
        let mut truncated = false;
        for found in fs::read_dir(&path).map_err(failed)? {
            self.call.check()?;
            let Ok(found) = found else { continue };
            let Ok(metadata) = found.metadata() else {
                continue;
            };
            entries.push(Entry::new(found.file_name().to_string_lossy().into_owned(), kind(&metadata), size(&metadata)).with_modified_ms(modified_ms(&metadata)));
            if entries.len() == 2 * MAX_ENTRIES {
                entries.sort_by(|one, two| one.name.cmp(&two.name));
                entries.truncate(MAX_ENTRIES);
                truncated = true;
            }
        }
        self.call.check()?;
        entries.sort_by(|one, two| one.name.cmp(&two.name));
        truncated |= entries.len() > MAX_ENTRIES;
        entries.truncate(MAX_ENTRIES);
        Ok(Listing::new(entries, truncated))
    }

    pub fn create_dir(&self, owner: &str, path: &str) -> Result<()> {
        let path = self.inner.places.reach(owner, path, Touch::Write)?.path;
        self.call.check()?;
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
        if from == to {
            return Ok(());
        }
        match replace::move_to(&from, &to, request.replace, &self.call) {
            Err(error) if error.kind() == io::ErrorKind::CrossesDevices => {
                carry_over(&from, &to, &found, request.replace, &self.call)
            }
            Err(error)
                if !request.replace
                    && error.kind() == io::ErrorKind::AlreadyExists
                    && files::same_path(&from, &to)
                    && !found.is_symlink()
                    && fs::symlink_metadata(&to).is_ok_and(|other| !other.is_symlink())
                    && files::identity(&from).is_ok_and(|source| {
                        files::identity(&to).is_ok_and(|dest| source.is_same_file(&dest))
                    }) =>
            {
                change_case(&from, &to, &self.call).map_err(|error| place::failed(&from, &error))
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
        self.call.check()?;
        if !request.permanent && (owner.is_empty() || place.outside) {
            return self.inner.bin.put_for(path, &self.call);
        }
        let done = if found.file_type().is_symlink() {
            fs::remove_file(path).or_else(|_| {
                self.call.check_io()?;
                fs::remove_dir(path)
            })
        } else if !found.is_dir() {
            replace::retrying(|| {
                self.call.check_io()?;
                fs::remove_file(path)
            })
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
        self.call.check()?;
        self.inner.bin.put_for(&path, &self.call)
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
        self.inner.calls.release(owner);
        self.inner.transfers.release(owner);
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
    KnownDirs::new()
        .with_home(at(&[]))
        .with_desktop(at(&["Desktop"]))
        .with_documents(at(&["Documents"]))
        .with_downloads(at(&["Downloads"]))
        .with_pictures(at(&["Pictures"]))
        .with_music(at(&["Music"]))
        .with_videos(videos)
        .with_config(config)
        .with_local_data(local_data)
        .with_temp(temp)
        .with_data(None)
}

struct Reading<'a, R> {
    reader: R,
    call: &'a Call,
}

impl<R: Read> Read for Reading<'_, R> {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        self.call.check_io()?;
        self.reader.read(buf)
    }
}

fn change_case(from: &Path, to: &Path, call: &Call) -> io::Result<()> {
    let parent = from.parent().ok_or(io::ErrorKind::InvalidInput)?;
    call.check_io()?;
    let folder = tempfile::tempdir_in(parent)?.keep();
    let staged = folder.join("original");
    let result = replace::move_to(from, &staged, false, call).and_then(|()| {
        if let Err(error) = replace::move_to(&staged, to, false, call) {
            replace::move_to(&staged, from, false, &Call::default()).map_err(|rollback| {
                io::Error::other(format!(
                    "{error}; original kept at {}: {rollback}",
                    staged.display()
                ))
            })?;
            return Err(error);
        }
        Ok(())
    });
    let _ = fs::remove_dir(folder);
    result
}

fn not_a_drive(path: &Path) -> Result<()> {
    if path.file_name().is_none() {
        return Err(Error::invalid("a whole drive is not moved or removed"));
    }
    Ok(())
}

fn carry_over(
    from: &Path,
    to: &Path,
    found: &fs::Metadata,
    replace: bool,
    call: &Call,
) -> Result<()> {
    if !found.is_file() {
        return Err(Error::unsupported(
            "a folder or a link cannot be moved to another drive yet",
        ));
    }
    let failed = |error: io::Error| place::failed(from, &error);
    let mut source = File::open(from).map_err(failed)?;
    let original = files::file_identity(&source).map_err(failed)?;
    replace::publish(to, false, replace, call, |file| {
        replace::copy(&mut source, file, call)
    })
    .map_err(|error| place::failed(to, &error))?;
    remove_original(from, original, found, call)
}

fn remove_original(
    from: &Path,
    original: files::Identity,
    found: &fs::Metadata,
    call: &Call,
) -> Result<()> {
    replace::retrying(|| {
        call.check_io()?;
        let current = fs::symlink_metadata(from)?;
        if !current.is_file()
            || current.len() != found.len()
            || current.modified().ok() != found.modified().ok()
            || !files::identity(from)?.is_same_file(&original)
        {
            return Err(io::Error::new(
                io::ErrorKind::ResourceBusy,
                "the source changed during the move",
            ));
        }
        call.check_io()?;
        fs::remove_file(from)
    })
    .map_err(|error| place::failed(from, &error))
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
