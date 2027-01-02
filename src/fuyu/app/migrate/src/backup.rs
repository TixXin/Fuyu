use std::collections::BTreeMap;
use std::fs;
use std::io;
use std::path::{Component, Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::files::{self, sha256};
use crate::keys::kept_in_backup;

pub const FOLDER: &str = "backups";
const PREFIX: &str = "pre-update-";
const STAGING: &str = ".tmp-";
const KEEP: usize = 3;
const OWN: &str = "fuyu-next";
const RETURN: &str = "fuyu-next-rollback";
const MANIFEST: &str = "manifest.json";
const LOCAL_STORAGE: &str = "local-storage.json";
const FILES_DIR: &str = "files";
const TIMES: &str = "settings-sync-meta.json";
const PENDING: &str = "restore-pending.json";
const PROGRESS: &str = "restore-progress.json";

pub(crate) const FILES: [&str; 14] = [
    "settings.json",
    "todos.json",
    "plugins.json",
    "dev-plugins.json",
    "file-shelf.json",
    "clipboard-history.json",
    "clipboard-history.db",
    "clipboard-links.json",
    "settings-window.json",
    "tray-icon.json",
    "desktop-forms.json",
    "ssh-tunnels.json",
    "agent-remote-hosts.json",
    "plugins-v3/plugins.yml",
];
pub(crate) const DIRS: [&str; 5] = ["plugins-data", "plugins", "sound-packs", "pets", "fonts"];

#[derive(Debug, Clone, Copy)]
pub struct Limits {
    pub file: u64,
    pub total: u64,
    pub snapshot: usize,
}

impl Default for Limits {
    fn default() -> Self {
        Limits { file: 32 << 20, total: 256 << 20, snapshot: 64 << 20 }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Entry {
    pub path: String,
    pub size: u64,
    pub sha256: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Manifest {
    pub version: u32,
    pub from_version: String,
    pub to_version: String,
    pub created_at: u64,
    pub local_storage: Entry,
    pub files: Vec<Entry>,
    pub skipped: Vec<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub settings_times: Option<Entry>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub keeps: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub by: Option<String>,
}

pub struct Request<'a> {
    pub from_version: &'a str,
    pub to_version: &'a str,
    pub now_ms: u64,
    pub local_storage: &'a BTreeMap<String, String>,
    pub replaced: &'a [(&'a str, &'a [u8])],
    pub limits: Limits,
}

pub fn create(home: &Path, request: &Request) -> io::Result<String> {
    create_ready(home, home, request, false, |_| Ok(()))
}

pub(crate) fn create_ready(
    home: &Path,
    destination: &Path,
    request: &Request,
    only_replaced: bool,
    finish: impl FnOnce(&Path) -> io::Result<()>,
) -> io::Result<String> {
    let root = destination.join(FOLDER);
    if !root.try_exists()? {
        files::folders(&root)?;
        files::keep_private(&root)?;
    }
    if !fs::symlink_metadata(&root)?.is_dir() {
        return Err(io::Error::other("invalid backup directory"));
    }
    let version: String = request
        .from_version
        .chars()
        .filter(|c| c.is_ascii_alphanumeric() || *c == '.' || *c == '-')
        .take(40)
        .collect();
    let base = format!("{PREFIX}{version}-{}", request.now_ms);
    let id = (1..100)
        .map(|n| if n == 1 { base.clone() } else { format!("{base}-{n}") })
        .find(|id| !root.join(id).exists() && !root.join(format!("{STAGING}{id}")).exists())
        .ok_or_else(|| io::Error::other("too many backups of one moment"))?;
    let staging = root.join(format!("{STAGING}{id}"));
    files::new_folder(&staging)?;
    let filled = fill(home, &staging, request, only_replaced)
        .and_then(|()| finish(&staging))
        .and_then(|()| fs::rename(&staging, root.join(&id)));
    if let Err(error) = filled {
        let _ = fs::remove_dir_all(&staging);
        return Err(error);
    }
    if !root.join(PROGRESS).try_exists()? {
        prune(&root, &id, if only_replaced { RETURN } else { OWN });
    }
    Ok(id)
}

pub fn available(home: &Path) -> io::Result<()> {
    for name in [PROGRESS, PENDING] {
        match fs::symlink_metadata(home.join(FOLDER).join(name)) {
            Ok(_) => return Err(io::Error::new(io::ErrorKind::AlreadyExists, "旧版有未完成的恢复 / A restore is already pending")),
            Err(error) if error.kind() == io::ErrorKind::NotFound => {}
            Err(error) => return Err(error),
        }
    }
    Ok(())
}

pub fn ask_restore(home: &Path, id: &str) -> io::Result<()> {
    let root = home.join(FOLDER);
    if !is_id(id) || manifest(&root.join(id)).is_none() {
        return Err(io::Error::new(io::ErrorKind::NotFound, "no such backup"));
    }
    available(home)?;
    let stamp = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap_or_default().as_nanos();
    let temporary = root.join(format!(".restore-{}-{stamp}", std::process::id()));
    files::write(&temporary, &serde_json::to_vec(&serde_json::json!({ "id": id }))?)?;
    let done = available(home).and_then(|()| fs::hard_link(&temporary, root.join(PENDING)));
    let _ = files::remove(&temporary);
    done
}

pub fn manifest(folder: &Path) -> Option<Manifest> {
    let bytes = files::read(&folder.join(MANIFEST)).ok()??;
    serde_json::from_slice::<Manifest>(&bytes).ok().filter(|manifest| manifest.version == 1)
}

pub fn old_version(home: &Path, current: &str) -> String {
    let version = files::read(&home.join("version-start.json")).ok().flatten()
        .and_then(|bytes| serde_json::from_slice::<serde_json::Value>(&bytes).ok())
        .and_then(|value| value["version"].as_str().map(str::to_owned));
    version.or_else(|| newest_first(&home.join(FOLDER)).into_iter()
        .find(|(_, manifest)| manifest.to_version == current && !matches!(manifest.by.as_deref(), Some(OWN | RETURN)))
        .map(|(_, manifest)| manifest.from_version)).unwrap_or_else(|| "unknown".to_owned())
}

pub fn remaining_ms(destination: &Path, now_ms: u64) -> u64 {
    let last = newest_first(&destination.join(FOLDER)).into_iter()
        .find(|(_, manifest)| manifest.by.as_deref() == Some(RETURN) && manifest.created_at <= now_ms);
    last.map_or(0, |(_, manifest)| (24 * 60 * 60 * 1000u64).saturating_sub(now_ms - manifest.created_at))
}

pub fn taken_for(home: &Path, to_version: &str) -> io::Result<Option<(u64, BTreeMap<String, String>)>> {
    let root = home.join(FOLDER);
    for (id, manifest) in newest_first(&root) {
        if manifest.to_version != to_version || manifest.by.as_deref() == Some(RETURN) {
            continue;
        }
        let entry = &manifest.local_storage;
        let Some(bytes) = files::read(&root.join(&id).join(LOCAL_STORAGE))? else { continue };
        if bytes.len() as u64 != entry.size || sha256(&bytes) != entry.sha256 {
            continue;
        }
        if let Ok(keys) = serde_json::from_slice::<BTreeMap<String, String>>(&bytes) {
            return Ok(Some((manifest.created_at, keys)));
        }
    }
    Ok(None)
}

fn fill(home: &Path, folder: &Path, request: &Request, only_replaced: bool) -> io::Result<()> {
    let keys: BTreeMap<&String, &String> = request
        .local_storage
        .iter()
        .filter(|(key, _)| kept_in_backup(key) && key.as_str() != "fuyu-community-copy")
        .collect();
    let snapshot = serde_json::to_vec_pretty(&keys)?;
    if snapshot.len() > request.limits.snapshot {
        return Err(io::Error::new(io::ErrorKind::InvalidData, "the settings snapshot is too big"));
    }
    let local_storage = copy_in(folder, LOCAL_STORAGE, LOCAL_STORAGE, &snapshot)?;
    let settings_times = match files::read(&home.join(TIMES))? {
        Some(bytes) => Some(copy_in(folder, &format!("{FILES_DIR}/{TIMES}"), TIMES, &bytes)?),
        None => None,
    };
    let mut copied = Vec::new();
    let mut skipped = Vec::new();
    let mut total = 0u64;
    let paths = if only_replaced {
        request.replaced.iter().map(|(path, _)| (*path).to_owned()).collect()
    } else {
        if home.join("clipboard-history.db-wal").try_exists()? && !home.join("clipboard-history.db").try_exists()? {
            return Err(io::Error::other("the clipboard database is missing"));
        }
        sources(home, request.replaced)
    };
    for relative in paths {
        let replaced = request.replaced.iter().find(|(path, _)| *path == relative).map(|(_, bytes)| bytes.to_vec());
        let bytes = match replaced {
            Some(bytes) => bytes,
            None if relative == "clipboard-history.db" && home.join("clipboard-history.db-wal").try_exists()? => {
                let bytes = crate::rollback::clipboard(home, &crate::rollback::NoExports)?
                    .ok_or_else(|| io::Error::other("the clipboard database disappeared"))?;
                if bytes.len() as u64 > request.limits.file || total + bytes.len() as u64 > request.limits.total {
                    skipped.push(relative);
                    continue;
                }
                bytes
            }
            None => {
                let file = home.join(&relative);
                let too_big = fs::metadata(&file)
                    .map(|meta| meta.len() > request.limits.file || total + meta.len() > request.limits.total);
                match (too_big, files::read(&file)) {
                    (Ok(false), Ok(Some(bytes))) => bytes,
                    _ => {
                        skipped.push(relative);
                        continue;
                    }
                }
            }
        };
        if only_replaced && (!FILES.contains(&relative.as_str()) || bytes.len() as u64 > request.limits.file
            || total + bytes.len() as u64 > request.limits.total)
        {
            return Err(io::Error::new(io::ErrorKind::InvalidData, "cannot include this file in a rollback"));
        }
        total += bytes.len() as u64;
        copied.push(copy_in(folder, &format!("{FILES_DIR}/{relative}"), &relative, &bytes)?);
    }
    let manifest = Manifest {
        version: 1,
        from_version: request.from_version.to_owned(),
        to_version: request.to_version.to_owned(),
        created_at: request.now_ms,
        local_storage,
        files: copied,
        skipped,
        settings_times,
        keeps: None,
        by: Some(if only_replaced { RETURN } else { OWN }.to_owned()),
    };
    files::write(&folder.join(MANIFEST), &serde_json::to_vec_pretty(&manifest)?)
}

fn copy_in(folder: &Path, at: &str, listed: &str, bytes: &[u8]) -> io::Result<Entry> {
    let target = folder.join(at);
    files::write(&target, bytes)?;
    let expected = sha256(bytes);
    if files::read(&target)?.is_none_or(|written| sha256(&written) != expected) {
        return Err(io::Error::other("the copy did not match after writing"));
    }
    Ok(Entry { path: listed.to_owned(), size: bytes.len() as u64, sha256: expected })
}

fn sources(home: &Path, replaced: &[(&str, &[u8])]) -> Vec<String> {
    let is_file = |path: &str| fs::symlink_metadata(home.join(path)).is_ok_and(|meta| meta.is_file());
    let mut found: Vec<String> = FILES
        .iter()
        .filter(|path| is_file(path) || replaced.iter().any(|(other, _)| other == *path))
        .map(|path| (*path).to_owned())
        .collect();
    let mut folders: Vec<PathBuf> = DIRS.iter().map(PathBuf::from).collect();
    while let Some(folder) = folders.pop() {
        let Ok(entries) = fs::read_dir(home.join(&folder)) else { continue };
        for entry in entries.flatten() {
            let child = folder.join(entry.file_name());
            match entry.file_type() {
                Ok(kind) if kind.is_dir() && entry.file_name() != "node_modules" => folders.push(child),
                Ok(kind) if kind.is_file() => found.push(slashed(&child)),
                _ => {}
            }
        }
    }
    found.sort();
    found
}

fn slashed(path: &Path) -> String {
    let parts: Vec<_> = path
        .components()
        .filter_map(|part| match part {
            Component::Normal(name) => Some(name.to_string_lossy()),
            _ => None,
        })
        .collect();
    parts.join("/")
}

pub(crate) fn verify_return(destination: &Path, id: &str) -> io::Result<()> {
    let damaged = || io::Error::new(io::ErrorKind::InvalidData, "invalid return copy");
    if !is_id(id) {
        return Err(damaged());
    }
    let root = destination.join(FOLDER);
    let folder = root.join(id);
    if !fs::symlink_metadata(&root)?.is_dir() || !fs::symlink_metadata(&folder)?.is_dir()
        || !fs::symlink_metadata(folder.join(FILES_DIR))?.is_dir()
    {
        return Err(damaged());
    }
    let copy = manifest(&folder).filter(|copy| copy.by.as_deref() == Some(RETURN)).ok_or_else(damaged)?;
    let check = |at: PathBuf, entry: &Entry| {
        if !fs::symlink_metadata(&at)?.is_file() {
            return Err(damaged());
        }
        let bytes = files::read(&at)?.ok_or_else(damaged)?;
        if bytes.len() as u64 != entry.size || sha256(&bytes) != entry.sha256 {
            return Err(damaged());
        }
        Ok(())
    };
    if copy.local_storage.path != LOCAL_STORAGE || !copy.skipped.is_empty()
        || !copy.files.iter().any(|entry| entry.path == "settings.json")
    {
        return Err(damaged());
    }
    check(folder.join(LOCAL_STORAGE), &copy.local_storage)?;
    if let Some(times) = copy.settings_times {
        if times.path != TIMES {
            return Err(damaged());
        }
        check(folder.join(FILES_DIR).join(TIMES), &times)?;
    }
    for file in copy.files {
        if !matches!(file.path.as_str(), "settings.json" | "todos.json" | "clipboard-links.json" | "clipboard-history.db") {
            return Err(damaged());
        }
        check(folder.join(FILES_DIR).join(&file.path), &file)?;
    }
    Ok(())
}

pub(crate) fn is_id(id: &str) -> bool {
    id.starts_with(PREFIX) && id.len() <= 120 && id.chars().all(|c| c.is_ascii_alphanumeric() || c == '.' || c == '-')
}

fn newest_first(root: &Path) -> Vec<(String, Manifest)> {
    let mut found: Vec<(String, Manifest)> = fs::read_dir(root)
        .into_iter()
        .flatten()
        .flatten()
        .filter_map(|entry| {
            let id = entry.file_name().to_string_lossy().into_owned();
            let manifest = is_id(&id).then(|| manifest(&entry.path())).flatten()?;
            Some((id, manifest))
        })
        .collect();
    found.sort_by(|a, b| b.1.created_at.cmp(&a.1.created_at).then_with(|| b.0.cmp(&a.0)));
    found
}

fn waiting(root: &Path) -> Option<String> {
    let bytes = files::read(&root.join(PENDING)).ok()??;
    let value: serde_json::Value = serde_json::from_slice(&bytes).ok()?;
    value["id"].as_str().map(str::to_owned)
}

fn prune(root: &Path, created: &str, by: &str) {
    let found = newest_first(root);
    let mut wanted: Vec<String> = found.iter().take(KEEP).filter_map(|(_, manifest)| manifest.keeps.clone()).collect();
    wanted.extend(waiting(root));
    wanted.push(created.to_owned());
    let own = found.iter().filter(|(_, manifest)| manifest.by.as_deref() == Some(by));
    for (id, _) in own.skip(1).filter(|(id, _)| !wanted.contains(id)) {
        let _ = fs::remove_dir_all(root.join(id));
    }
}
