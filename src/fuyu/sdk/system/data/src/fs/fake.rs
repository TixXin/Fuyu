use std::{
    collections::{BTreeMap, BTreeSet},
    sync::{Mutex, MutexGuard, PoisonError},
};

use fuyu_api::{BoxFuture, Caller, Failure, Out};
use fuyu_system_base::{Bytes, Content, Error};

use super::{
    At, Contents, Edit, Entry, Fs, Kind, KnownDirs, Listing, Put, Read, Remove, Rename, Stat,
    State, Status, Transfer, TransferPhase, TransferProgress,
    owed::{After, Owed},
};

#[derive(Default)]
struct Held {
    files: BTreeMap<String, Vec<u8>>,
    dirs: BTreeSet<String>,
    trashed: Vec<String>,
    outside: BTreeMap<String, Vec<Vec<u8>>>,
    owed: BTreeMap<(String, String), Owed>,
    known: KnownDirs,
    links: BTreeMap<String, String>,
    remote: BTreeSet<String>,
    silent: BTreeSet<String>,
}

/// Files in memory for plugin tests. A relative path lives under `data/<plugin>/`, folders are not
/// required to exist before a file is written, and blobs are not supported.
#[derive(Default)]
pub struct FakeFs {
    held: Mutex<Held>,
}

type Answer<'a, T> = BoxFuture<'a, Result<T, Failure>>;

impl FakeFs {
    /// Someone else writes the file just before an edit of it lands, once for each text, in order.
    pub fn write_before_edits(&self, path: &str, texts: &[&str]) {
        let texts = texts.iter().rev().map(|text| text.as_bytes().to_vec()).collect();
        self.lock().outside.insert(path.to_owned(), texts);
    }

    /// Put a file there, by its full path (`data/<plugin>/...` for a plugin's own).
    pub fn put(&self, path: &str, bytes: impl Into<Vec<u8>>) {
        self.lock().files.insert(path.to_owned(), bytes.into());
    }

    /// The content of a file, by its full path.
    pub fn file(&self, path: &str) -> Option<Vec<u8>> {
        self.lock().files.get(path).cloned()
    }

    /// Everything sent to the recycle bin.
    pub fn trashed(&self) -> Vec<String> {
        self.lock().trashed.clone()
    }

    /// From here on `stat` follows `path`, and what lies below it, to `target`.
    pub fn link(&self, path: &str, target: &str) {
        self.lock().links.insert(path.to_owned(), target.to_owned());
    }

    /// From here on `stat` says this folder, and what lies below it, is on a network volume.
    pub fn on_network(&self, folder: &str) {
        self.lock().remote.insert(folder.to_owned());
    }

    /// From here on `stat` says the disk of this folder, and of what lies below it, does not answer.
    pub fn silent(&self, folder: &str) {
        self.lock().silent.insert(folder.to_owned());
    }

    /// What `known_dirs` answers.
    pub fn set_known(&self, known: KnownDirs) {
        self.lock().known = known;
    }

    /// Undo every edit of a plugin, as Fuyu does when the user turns it off.
    pub fn turned_off(&self, plugin: &str) -> Result<(), Failure> {
        let mut held = self.lock();
        let owed: Vec<_> = held.owed.keys().cloned().collect();
        for (owner, path) in owed.into_iter().filter(|(owner, _)| owner == plugin) {
            held.undo(owner, path)?;
        }
        Ok(())
    }

    fn lock(&self) -> MutexGuard<'_, Held> {
        self.held.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

fn own(caller: &Caller) -> String {
    format!("data/{}", caller.plugin().unwrap_or(""))
}

fn full(caller: &Caller, path: &str) -> String {
    let whole = path.strip_prefix("disk:").filter(|rest| rest.starts_with('/'));
    let path = whole.unwrap_or(path).trim_end_matches('/');
    if path == "." {
        return own(caller);
    }
    let is_full = path.starts_with('/') || path.get(1..3) == Some(":/");
    if is_full {
        path.to_owned()
    } else {
        format!("{}/{path}", own(caller))
    }
}

fn broken(path: &str, error: &fuyu_libs_edits::Broken) -> Failure {
    Error::invalid(format!("{path}: {error}")).into()
}

fn missing(path: &str) -> Failure {
    Error::not_found(format!("{path} is not there")).into()
}

fn bytes(content: Content) -> Result<Vec<u8>, Failure> {
    match content {
        Content::Text(text) => Ok(text.into_bytes()),
        Content::Bytes(bytes) => Ok(bytes.0),
        Content::Blob(_) => Err(Error::unsupported("the fake holds no blobs").into()),
    }
}

fn below<'a>(path: &'a str, folder: &str) -> Option<&'a str> {
    let rest = path.strip_prefix(folder)?;
    (rest.is_empty() || rest.starts_with('/')).then_some(rest)
}

impl Held {
    fn led_to(&self, path: &str) -> Option<String> {
        let mut links = self.links.iter();
        links.find_map(|(from, to)| below(path, from).map(|rest| format!("{to}{rest}")))
    }

    fn is_dir(&self, path: &str) -> bool {
        let below = format!("{path}/");
        self.dirs.contains(path)
            || self.files.keys().any(|key| key.starts_with(&below))
            || self.dirs.iter().any(|key| key.starts_with(&below))
    }

    fn under(&self, path: &str) -> Vec<String> {
        let below = format!("{path}/");
        let all = self.files.keys().chain(&self.dirs);
        all.filter(|key| *key == path || key.starts_with(&below))
            .cloned()
            .collect()
    }

    fn text(&self, path: &str) -> Result<Option<String>, Failure> {
        let text = self.files.get(path).cloned().map(String::from_utf8);
        let text = text.transpose();
        text.map_err(|_| Error::invalid(format!("{path} is not UTF-8")).into())
    }

    fn undo(&mut self, owner: String, path: String) -> Result<bool, Failure> {
        let Some(owed) = self.owed.get(&(owner.clone(), path.clone())) else {
            return Ok(false);
        };
        if let Some(now) = self.text(&path)? {
            match owed.undo(&now).map_err(|error| broken(&path, &error))? {
                After::Leave => {}
                After::Write(text) => drop(self.files.insert(path.clone(), text.into_bytes())),
                After::Remove { folder } => {
                    self.files.remove(&path);
                    let above = path.rsplit_once('/').map(|(above, _)| above);
                    if let Some(above) =
                        above.filter(|above| folder && self.under(above) == [*above])
                    {
                        self.dirs.remove(above);
                    }
                }
            }
        }
        self.owed.remove(&(owner, path));
        Ok(true)
    }

    fn transfer(&mut self, from: &str, to: &str, delete: bool) -> Result<(u64, u32), Failure> {
        let moved = self.under(from);
        if moved.is_empty() {
            return Err(missing(from));
        }
        if !self.under(to).is_empty() {
            return Err(Error::invalid(format!("{to} already exists")).into());
        }
        if below(to, from).is_some() {
            return Err(Error::invalid("a folder cannot be copied into itself").into());
        }
        let (mut bytes, mut files) = (0, 0);
        for key in moved {
            let new = format!("{to}{}", &key[from.len()..]);
            if let Some(content) = self.files.get(&key).cloned() {
                bytes += content.len() as u64;
                files += 1;
                self.files.insert(new, content);
            } else {
                self.dirs.insert(new);
            }
        }
        if delete {
            self.take(from);
        }
        Ok((bytes, files))
    }

    fn take(&mut self, path: &str) {
        for key in self.under(path) {
            self.files.remove(&key);
            self.dirs.remove(&key);
        }
    }
}

impl Fs for FakeFs {
    fn read(&self, caller: Caller, request: Read) -> Answer<'_, Contents> {
        Box::pin(async move {
            let path = full(&caller, &request.path);
            let held = self.lock();
            let file = held.files.get(&path).ok_or_else(|| missing(&path))?;
            if request.blob {
                return Err(Error::unsupported("the fake holds no blobs").into());
            }
            let start = file
                .len()
                .min(request.offset.try_into().unwrap_or(usize::MAX));
            let wanted = request.length.unwrap_or(u64::MAX);
            let taken = file[start..]
                .len()
                .min(wanted.try_into().unwrap_or(usize::MAX));
            Ok(Contents {
                content: Content::Bytes(Bytes(file[start..start + taken].to_vec())),
                size: file.len() as u64,
            })
        })
    }

    fn write(&self, caller: Caller, request: Put) -> Answer<'_, ()> {
        Box::pin(async move {
            let path = full(&caller, &request.path);
            let content = bytes(request.content)?;
            self.lock().files.insert(path, content);
            Ok(())
        })
    }

    fn edit(&self, caller: Caller, request: Edit) -> Answer<'_, ()> {
        Box::pin(async move {
            let path = full(&caller, &request.path);
            let owner = caller.plugin().unwrap_or("").to_owned();
            let mut held = self.lock();
            if let Some(theirs) = held.outside.get_mut(&path).and_then(Vec::pop) {
                held.files.insert(path.clone(), theirs);
            }
            let now = held.text(&path)?;
            if let Some(from) = &request.from
                && now.as_deref().unwrap_or_default() != from
            {
                return Err(Error::busy(format!("{path} changed after it was read")).into());
            }
            let above = path.rsplit_once('/').map_or("", |(above, _)| above);
            let made = !held.is_dir(above);
            let key = (owner, path.clone());
            let earlier = held.owed.get(&key).cloned();
            let owed = Owed::after(earlier, now.as_deref(), made, &request);
            held.owed
                .insert(key, owed.map_err(|error| broken(&path, &error))?);
            held.dirs.insert(above.to_owned());
            held.files.insert(path, request.content.into_bytes());
            Ok(())
        })
    }

    fn undo(&self, caller: Caller, request: At) -> Answer<'_, bool> {
        Box::pin(async move {
            let path = full(&caller, &request.path);
            let owner = caller.plugin().unwrap_or("").to_owned();
            self.lock().undo(owner, path)
        })
    }

    fn append(&self, caller: Caller, request: Put) -> Answer<'_, ()> {
        Box::pin(async move {
            let path = full(&caller, &request.path);
            let content = bytes(request.content)?;
            self.lock().files.entry(path).or_default().extend(content);
            Ok(())
        })
    }

    fn list(&self, caller: Caller, request: At) -> Answer<'_, Listing> {
        Box::pin(async move {
            let path = full(&caller, &request.path);
            let held = self.lock();
            if !held.is_dir(&path) {
                return Err(missing(&path));
            }
            let mut found = BTreeMap::new();
            for key in held.under(&path) {
                let Some(rest) = key.strip_prefix(&format!("{path}/")) else {
                    continue;
                };
                let name = rest.split('/').next().unwrap_or(rest);
                let child = format!("{path}/{name}");
                let size = held.files.get(&child).map(Vec::len);
                found.insert(
                    name.to_owned(),
                    Entry {
                        name: name.to_owned(),
                        kind: size.map_or(Kind::Dir, |_| Kind::File),
                        size: size.unwrap_or(0) as u64,
                        modified_ms: None,
                    },
                );
            }
            Ok(Listing {
                entries: found.into_values().collect(),
                truncated: false,
            })
        })
    }

    fn stat(&self, caller: Caller, request: Stat) -> Answer<'_, Vec<Status>> {
        Box::pin(async move {
            let held = self.lock();
            let look = |path: &String| {
                let written = full(&caller, path);
                let real = held.led_to(&written);
                let path = real.clone().unwrap_or_else(|| written.clone());
                let remote = held.remote.iter().any(|folder| below(&path, folder).is_some());
                if held.silent.iter().any(|folder| below(&path, folder).is_some()) {
                    return Status {
                        state: State::Unreachable,
                        kind: None,
                        link: false,
                        size: 0,
                        modified_ms: None,
                        others_can_write: None,
                        remote,
                        real,
                    };
                }
                let size = held.files.get(&path).map(Vec::len);
                let kind = match size {
                    Some(_) => Some(Kind::File),
                    None => held.is_dir(&path).then_some(Kind::Dir),
                };
                Status {
                    state: kind.map_or(State::Missing, |_| State::Present),
                    kind,
                    link: held.links.contains_key(&written),
                    size: size.unwrap_or(0) as u64,
                    modified_ms: None,
                    others_can_write: None,
                    remote,
                    real,
                }
            };
            Ok(request.paths.iter().map(look).collect())
        })
    }

    fn create_dir(&self, caller: Caller, request: At) -> Answer<'_, ()> {
        Box::pin(async move {
            let path = full(&caller, &request.path);
            let mut held = self.lock();
            if held.files.contains_key(&path) {
                return Err(Error::invalid(format!("{path} is a file")).into());
            }
            held.dirs.insert(path);
            Ok(())
        })
    }

    fn rename(&self, caller: Caller, request: Rename) -> Answer<'_, ()> {
        Box::pin(async move {
            let (from, to) = (full(&caller, &request.from), full(&caller, &request.to));
            let mut held = self.lock();
            let moved = held.under(&from);
            if moved.is_empty() {
                return Err(missing(&from));
            }
            if !request.replace && !held.under(&to).is_empty() {
                return Err(Error::invalid(format!("{to} already exists")).into());
            }
            for key in moved {
                let new = format!("{to}{}", &key[from.len()..]);
                if let Some(content) = held.files.remove(&key) {
                    held.files.insert(new, content);
                } else if held.dirs.remove(&key) {
                    held.dirs.insert(new);
                }
            }
            Ok(())
        })
    }

    fn transfer(
        &self,
        caller: Caller,
        request: Transfer,
        out: Out<TransferProgress>,
    ) -> Answer<'_, ()> {
        Box::pin(async move {
            let (from, to) = (full(&caller, &request.from), full(&caller, &request.to));
            let (bytes, files) = self.lock().transfer(&from, &to, request.delete_source)?;
            for phase in [TransferPhase::Copying, TransferPhase::Done] {
                let done = phase == TransferPhase::Done;
                out.send(
                    &TransferProgress::new(phase)
                        .with_bytes(if done { bytes } else { 0 })
                        .with_of_bytes(bytes)
                        .with_files(if done { files } else { 0 })
                        .with_of_files(files),
                )?;
            }
            Ok(())
        })
    }

    fn remove(&self, caller: Caller, request: Remove) -> Answer<'_, ()> {
        Box::pin(async move {
            let path = full(&caller, &request.path);
            let mut held = self.lock();
            if held.under(&path).is_empty() {
                return Err(missing(&path));
            }
            if !request.recursive && held.under(&path).iter().any(|key| *key != path) {
                return Err(Error::invalid(format!("{path} is not empty")).into());
            }
            if !request.permanent && !path.starts_with(&format!("{}/", own(&caller))) {
                held.trashed.push(path.clone());
            }
            held.take(&path);
            Ok(())
        })
    }

    fn trash(&self, caller: Caller, request: At) -> Answer<'_, ()> {
        Box::pin(async move {
            let path = full(&caller, &request.path);
            let mut held = self.lock();
            if held.under(&path).is_empty() {
                return Err(missing(&path));
            }
            held.trashed.push(path.clone());
            held.take(&path);
            Ok(())
        })
    }

    fn known_dirs(&self, _caller: Caller, _request: ()) -> Answer<'_, KnownDirs> {
        Box::pin(async move { Ok(self.lock().known.clone()) })
    }
}
