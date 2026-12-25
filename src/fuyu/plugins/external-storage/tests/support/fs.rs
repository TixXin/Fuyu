#![allow(dead_code)]

use std::collections::{BTreeMap, BTreeSet};
use std::sync::{Mutex, PoisonError};

use external_storage::services::Fs as SlimFs;
use fuyu_plugin::Failure;
use fuyu_plugin::api::{BoxFuture, Caller};
use fuyu_system_base::{Bytes, Content};
use fuyu_system_data::fs::{
    At, Contents, Edit, Entry as FsEntry, Fs, Kind, KnownDirs, Listing, Put, Read, Remove, Rename, Stat, State, Status,
};

#[derive(Clone)]
struct FileNode {
    bytes: Vec<u8>,
    modified_ms: Option<i64>,
}

#[derive(Default)]
struct FsState {
    files: BTreeMap<String, FileNode>,
    dirs: BTreeSet<String>,
    links: BTreeSet<String>,
    unreadable_dirs: BTreeSet<String>,
    truncated_dirs: BTreeSet<String>,
    hidden_from_list: BTreeSet<String>,
    unreachable_paths: BTreeSet<String>,
    rename_calls: Vec<(String, String, bool)>,
    remove_calls: Vec<String>,
}

#[derive(Default)]
pub struct MockFs {
    state: Mutex<FsState>,
}

fn clean_path(path: &str) -> String {
    let p = path.replace('\\', "/");
    if p == "/" {
        return "/".to_owned();
    }
    if p.len() == 3 && p.ends_with(":/") {
        return p;
    }
    p.trim_end_matches('/').to_owned()
}

fn dir_prefix(path: &str) -> String {
    if path.ends_with('/') { path.to_owned() } else { format!("{path}/") }
}

fn ensure_ancestors(dirs: &mut BTreeSet<String>, key: &str) {
    let mut cur = key.to_owned();
    while let Some(idx) = cur.rfind('/') {
        if idx == 0 {
            dirs.insert("/".to_owned());
            break;
        }
        let parent = &cur[..idx];
        if parent.len() == 2 && parent.ends_with(':') {
            dirs.insert(format!("{parent}/"));
            break;
        }
        dirs.insert(parent.to_owned());
        cur = parent.to_owned();
    }
}

impl MockFs {
    fn lock(&self) -> std::sync::MutexGuard<'_, FsState> {
        self.state.lock().unwrap_or_else(PoisonError::into_inner)
    }

    pub fn put_file(&self, path: &str, bytes: impl Into<Vec<u8>>) {
        self.put_file_meta(path, bytes, 1_700_000_000_000);
    }

    pub fn put_file_meta(&self, path: &str, bytes: impl Into<Vec<u8>>, modified_ms: i64) {
        let key = clean_path(path);
        let mut state = self.lock();
        ensure_ancestors(&mut state.dirs, &key);
        state.files.insert(key, FileNode { bytes: bytes.into(), modified_ms: Some(modified_ms) });
    }

    pub fn put_dir(&self, path: &str) {
        let key = clean_path(path);
        let mut state = self.lock();
        ensure_ancestors(&mut state.dirs, &key);
        state.dirs.insert(key);
    }

    pub fn put_link(&self, path: &str) {
        let key = clean_path(path);
        let mut state = self.lock();
        ensure_ancestors(&mut state.dirs, &key);
        state.links.insert(key);
    }

    pub fn mark_unreadable(&self, path: &str) {
        self.lock().unreadable_dirs.insert(clean_path(path));
    }

    pub fn mark_truncated(&self, path: &str) {
        self.lock().truncated_dirs.insert(clean_path(path));
    }

    pub fn hide_from_list(&self, path: &str) {
        self.lock().hidden_from_list.insert(clean_path(path));
    }

    pub fn mark_unreachable(&self, path: &str) {
        self.lock().unreachable_paths.insert(clean_path(path));
    }

    pub fn rename_calls(&self) -> Vec<(String, String, bool)> {
        self.lock().rename_calls.clone()
    }

    pub fn remove_calls(&self) -> Vec<String> {
        self.lock().remove_calls.clone()
    }

    pub fn file_bytes(&self, path: &str) -> Option<Vec<u8>> {
        self.lock().files.get(&clean_path(path)).map(|node| node.bytes.clone())
    }

    pub fn has_entry(&self, path: &str) -> bool {
        let key = clean_path(path);
        let state = self.lock();
        state.files.contains_key(&key) || state.dirs.contains(&key) || state.links.contains(&key)
    }

    fn do_read(&self, request: Read) -> Result<Contents, Failure> {
        let path = clean_path(&request.path);
        let state = self.lock();
        let Some(node) = state.files.get(&path) else {
            return Err(Failure::new(Failure::NOT_FOUND, "not found"));
        };
        let total = node.bytes.len() as u64;
        let start = node.bytes.len().min(request.offset as usize);
        let want = request.length.unwrap_or(u64::MAX) as usize;
        let end = node.bytes.len().min(start.saturating_add(want));
        Ok(Contents {
            content: Content::Bytes(Bytes(node.bytes[start..end].to_vec())),
            size: total,
        })
    }

    fn do_list(&self, request: At) -> Result<Listing, Failure> {
        let path = clean_path(&request.path);
        let state = self.lock();
        if state.unreadable_dirs.contains(&path) || state.unreachable_paths.contains(&path) || !state.is_dir(&path) {
            return Err(Failure::new(Failure::NOT_FOUND, "cannot read directory"));
        }
        let prefix = dir_prefix(&path);
        let mut found: BTreeMap<String, FsEntry> = BTreeMap::new();
        for key in state.under(&path) {
            let Some(rest) = key.strip_prefix(&prefix) else {
                continue;
            };
            if rest.is_empty() {
                continue;
            }
            let name = rest.split('/').next().unwrap_or(rest);
            let child = format!("{prefix}{name}");
            if state.hidden_from_list.contains(&child) {
                continue;
            }
            if state.links.contains(&child) {
                found.insert(
                    name.to_owned(),
                    FsEntry { name: name.to_owned(), kind: Kind::Link, size: 0, modified_ms: None },
                );
            } else if let Some(node) = state.files.get(&child) {
                found.insert(
                    name.to_owned(),
                    FsEntry {
                        name: name.to_owned(),
                        kind: Kind::File,
                        size: node.bytes.len() as u64,
                        modified_ms: node.modified_ms,
                    },
                );
            } else {
                found.entry(name.to_owned()).or_insert(FsEntry {
                    name: name.to_owned(),
                    kind: Kind::Dir,
                    size: 0,
                    modified_ms: None,
                });
            }
        }
        Ok(Listing {
            entries: found.into_values().collect(),
            truncated: state.truncated_dirs.contains(&path),
        })
    }

    fn do_stat(&self, request: Stat) -> Result<Vec<Status>, Failure> {
        let state = self.lock();
        let statuses = request
            .paths
            .iter()
            .map(|raw| {
                let path = clean_path(raw);
                if state.unreachable_paths.contains(&path) {
                    return Status {
                        state: State::Unreachable,
                        kind: None,
                        link: false,
                        size: 0,
                        modified_ms: None,
                        others_can_write: None,
                        remote: false,
                        real: None,
                    };
                }
                let is_link = state.links.contains(&path);
                if let Some(node) = state.files.get(&path) {
                    Status {
                        state: State::Present,
                        kind: Some(Kind::File),
                        link: is_link,
                        size: node.bytes.len() as u64,
                        modified_ms: node.modified_ms,
                        others_can_write: None,
                        remote: false,
                        real: None,
                    }
                } else if state.is_dir(&path) {
                    Status {
                        state: State::Present,
                        kind: Some(Kind::Dir),
                        link: is_link,
                        size: 0,
                        modified_ms: None,
                        others_can_write: None,
                        remote: false,
                        real: None,
                    }
                } else if is_link {
                    Status {
                        state: State::Present,
                        kind: Some(Kind::Link),
                        link: true,
                        size: 0,
                        modified_ms: None,
                        others_can_write: None,
                        remote: false,
                        real: None,
                    }
                } else {
                    Status {
                        state: State::Missing,
                        kind: None,
                        link: false,
                        size: 0,
                        modified_ms: None,
                        others_can_write: None,
                        remote: false,
                        real: None,
                    }
                }
            })
            .collect();
        Ok(statuses)
    }

    fn do_rename(&self, request: Rename) -> Result<(), Failure> {
        let from = clean_path(&request.from);
        let to = clean_path(&request.to);
        let mut state = self.lock();
        state.rename_calls.push((from.clone(), to.clone(), request.replace));
        let moved = state.under(&from);
        if moved.is_empty() {
            return Err(Failure::new(Failure::NOT_FOUND, "missing"));
        }
        if !request.replace && from != to && !state.under(&to).is_empty() {
            return Err(Failure::new("invalid", "already exists"));
        }
        for key in moved {
            let suffix = &key[from.len()..];
            let next = format!("{to}{suffix}");
            if let Some(node) = state.files.remove(&key) {
                state.files.insert(next.clone(), node);
            }
            if state.dirs.remove(&key) {
                state.dirs.insert(next.clone());
            }
            if state.links.remove(&key) {
                state.links.insert(next);
            }
        }
        Ok(())
    }

    fn do_remove(&self, request: Remove) -> Result<(), Failure> {
        let path = clean_path(&request.path);
        let mut state = self.lock();
        state.remove_calls.push(path.clone());
        let under = state.under(&path);
        if under.is_empty() {
            return Err(Failure::new(Failure::NOT_FOUND, "missing"));
        }
        if !request.recursive && under.iter().any(|key| key != &path) {
            return Err(Failure::new("invalid", "not empty"));
        }
        for key in under {
            state.files.remove(&key);
            state.dirs.remove(&key);
            state.links.remove(&key);
        }
        Ok(())
    }
}

impl FsState {
    fn is_dir(&self, path: &str) -> bool {
        let prefix = dir_prefix(path);
        self.dirs.contains(path)
            || self.files.keys().any(|key| key.starts_with(&prefix))
            || self.dirs.iter().any(|key| key.starts_with(&prefix))
            || self.links.iter().any(|key| key.starts_with(&prefix))
    }

    fn under(&self, path: &str) -> Vec<String> {
        let prefix = dir_prefix(path);
        let mut out = Vec::new();
        for key in self.files.keys().chain(&self.dirs).chain(&self.links) {
            if key == path || key.starts_with(&prefix) {
                out.push(key.clone());
            }
        }
        out.sort();
        out.dedup();
        out
    }
}

impl SlimFs for MockFs {
    fn read(&self, _caller: Caller, request: Read) -> BoxFuture<'_, Result<Contents, Failure>> {
        let result = self.do_read(request);
        Box::pin(async move { result })
    }

    fn list(&self, _caller: Caller, request: At) -> BoxFuture<'_, Result<Listing, Failure>> {
        let result = self.do_list(request);
        Box::pin(async move { result })
    }

    fn stat(&self, _caller: Caller, request: Stat) -> BoxFuture<'_, Result<Vec<Status>, Failure>> {
        let result = self.do_stat(request);
        Box::pin(async move { result })
    }

    fn rename(&self, _caller: Caller, request: Rename) -> BoxFuture<'_, Result<(), Failure>> {
        let result = self.do_rename(request);
        Box::pin(async move { result })
    }

    fn remove(&self, _caller: Caller, request: Remove) -> BoxFuture<'_, Result<(), Failure>> {
        let result = self.do_remove(request);
        Box::pin(async move { result })
    }
}

impl Fs for MockFs {
    fn read(&self, _caller: Caller, request: Read) -> BoxFuture<'_, Result<Contents, Failure>> {
        let result = self.do_read(request);
        Box::pin(async move { result })
    }

    fn write(&self, _caller: Caller, _request: Put) -> BoxFuture<'_, Result<(), Failure>> {
        Box::pin(async { Err(Failure::new(Failure::UNSUPPORTED, "unused")) })
    }

    fn edit(&self, _caller: Caller, _request: Edit) -> BoxFuture<'_, Result<(), Failure>> {
        Box::pin(async { Err(Failure::new(Failure::UNSUPPORTED, "unused")) })
    }

    fn undo(&self, _caller: Caller, _request: At) -> BoxFuture<'_, Result<bool, Failure>> {
        Box::pin(async { Ok(false) })
    }

    fn append(&self, _caller: Caller, _request: Put) -> BoxFuture<'_, Result<(), Failure>> {
        Box::pin(async { Err(Failure::new(Failure::UNSUPPORTED, "unused")) })
    }

    fn list(&self, _caller: Caller, request: At) -> BoxFuture<'_, Result<Listing, Failure>> {
        let result = self.do_list(request);
        Box::pin(async move { result })
    }

    fn stat(&self, _caller: Caller, request: Stat) -> BoxFuture<'_, Result<Vec<Status>, Failure>> {
        let result = self.do_stat(request);
        Box::pin(async move { result })
    }

    fn create_dir(&self, _caller: Caller, _request: At) -> BoxFuture<'_, Result<(), Failure>> {
        Box::pin(async { Err(Failure::new(Failure::UNSUPPORTED, "unused")) })
    }

    fn rename(&self, _caller: Caller, request: Rename) -> BoxFuture<'_, Result<(), Failure>> {
        let result = self.do_rename(request);
        Box::pin(async move { result })
    }

    fn remove(&self, _caller: Caller, request: Remove) -> BoxFuture<'_, Result<(), Failure>> {
        let result = self.do_remove(request);
        Box::pin(async move { result })
    }

    fn trash(&self, _caller: Caller, request: At) -> BoxFuture<'_, Result<(), Failure>> {
        let result = self.do_remove(Remove { path: request.path, recursive: true, permanent: false });
        Box::pin(async move { result })
    }

    fn known_dirs(&self, _caller: Caller, _request: ()) -> BoxFuture<'_, Result<KnownDirs, Failure>> {
        Box::pin(async { Ok(KnownDirs::default()) })
    }
}
