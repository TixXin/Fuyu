use std::{
    collections::{BTreeMap, BTreeSet},
    sync::{Mutex, MutexGuard, PoisonError},
};

use fuyu_api::{BoxFuture, Caller, Failure};
use fuyu_system_base::{Bytes, Content, Error};

use super::{
    At, Contents, Entry, Fs, Kind, KnownDirs, Listing, Put, Read, Remove, Rename, Stat, State,
    Status,
};

#[derive(Default)]
struct Held {
    files: BTreeMap<String, Vec<u8>>,
    dirs: BTreeSet<String>,
    trashed: Vec<String>,
    known: KnownDirs,
}

/// Files in memory for plugin tests. A relative path lives under `data/<plugin>/`, folders are not
/// required to exist before a file is written, and blobs are not supported.
#[derive(Default)]
pub struct FakeFs {
    held: Mutex<Held>,
}

type Answer<'a, T> = BoxFuture<'a, Result<T, Failure>>;

impl FakeFs {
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

    /// What `known_dirs` answers.
    pub fn set_known(&self, known: KnownDirs) {
        self.lock().known = known;
    }

    fn lock(&self) -> MutexGuard<'_, Held> {
        self.held.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

fn own(caller: &Caller) -> String {
    format!("data/{}", caller.plugin().unwrap_or(""))
}

fn full(caller: &Caller, path: &str) -> String {
    let path = path.trim_end_matches('/');
    let is_full = path.starts_with('/') || path.get(1..3) == Some(":/");
    if is_full {
        path.to_owned()
    } else {
        format!("{}/{path}", own(caller))
    }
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

impl Held {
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
                let path = full(&caller, path);
                let size = held.files.get(&path).map(Vec::len);
                let kind = match size {
                    Some(_) => Some(Kind::File),
                    None => held.is_dir(&path).then_some(Kind::Dir),
                };
                Status {
                    state: kind.map_or(State::Missing, |_| State::Present),
                    kind,
                    link: false,
                    size: size.unwrap_or(0) as u64,
                    modified_ms: None,
                    others_can_write: None,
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
