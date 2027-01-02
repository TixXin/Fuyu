use std::{
    collections::{BTreeMap, BTreeSet},
    fs::{self, File},
    io::{self, Read},
    path::{Path, PathBuf},
    time::UNIX_EPOCH,
};

use app_system_base::replace;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

use crate::{
    backup, files, old::Install, scrub, source::{self, Old, Trouble}, weblocal::storage::OLD_ORIGIN,
};

const RECORD: &str = "sources.json";
const FOLDER: &str = "legacy-sources";
const WEB: &str = "web/";
const CLIPBOARD: &str = "clipboard-history.db";
const JOURNAL: &str = "clipboard-history.db-wal";

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
struct Fingerprint {
    sha256: String,
    modified_ms: Option<u64>,
}

type Sources = BTreeMap<String, Fingerprint>;

#[derive(Default, Serialize, Deserialize)]
struct Record {
    original: Sources,
    latest: Sources,
    changed: BTreeSet<String>,
    portable: bool,
}

pub(crate) fn belongs(name: &str) -> bool {
    let name = name.strip_suffix(".bak").unwrap_or(name);
    backup::FILES.contains(&name) || backup::DIRS.contains(&name)
        || name.starts_with("todos.before-reimport-") || name.starts_with("todos-migration-backup")
        || matches!(name, JOURNAL | "plugins-v3" | "clipboard-images" | "clipboard-text" | "screenshots"
            | "screenshot-pins" | "todo" | "todo-reminder-seen.json" | "timer-standby.json" | "pomodoro.json"
            | "settings-sync-meta.json" | "calendar-sources.json" | "network-proxy.json" | "ssh" | "mcp-servers.json"
            | "github-mirrors.json" | "agent-config-dirs.json" | "agent-providers.json" | "agent-third-party"
            | "media-custom-players.json" | "ui-language.json" | "notice-pause.json" | "quick-launch-network.json"
            | "desktop-widget-media.json" | "webview-gpu.json" | "cc-connect" | "local-api.json"
            | "agent-token-history.json" | "sync-config.json" | "sync-device.json" | "sync-encrypted.json"
            | "sync-lan-peers.json" | "sync-state")
}

fn inventory(home: &Path) -> io::Result<BTreeMap<String, PathBuf>> {
    let mut files = BTreeMap::new();
    let mut folders = vec![home.to_path_buf()];
    while let Some(folder) = folders.pop() {
        for item in fs::read_dir(&folder)? {
            let item = item?;
            let raw = item.file_name();
            if folder == home {
                if raw.to_str().is_none_or(|name| !belongs(name) || matches!(name, "node_modules" | "plugin-secrets.json")) {
                    continue;
                }
            } else {
                let name = raw.into_string().map_err(|_| io::ErrorKind::InvalidData)?;
                if matches!(name.as_str(), "node_modules" | "plugin-secrets.json") {
                    continue;
                }
            }
            let path = item.path();
            let kind = item.file_type()?;
            if kind.is_dir() {
                folders.push(path);
            } else if kind.is_file() {
                let relative = path.strip_prefix(home).map_err(io::Error::other)?;
                let key = relative.iter().map(|part| part.to_string_lossy()).collect::<Vec<_>>().join("/");
                files.insert(key, path);
            } else {
                return Err(io::Error::other("cannot copy a linked or special legacy file"));
            }
        }
    }
    Ok(files)
}

pub(crate) fn digest(path: &Path) -> io::Result<String> {
    let mut file = File::open(path)?;
    let mut hash = Sha256::new();
    let mut buffer = [0; 32 * 1024];
    loop {
        let read = file.read(&mut buffer)?;
        if read == 0 {
            return Ok(files::hex(hash.finalize().as_slice()));
        }
        hash.update(&buffer[..read]);
    }
}

fn fingerprint(path: &Path) -> io::Result<Fingerprint> {
    let modified_ms = fs::metadata(path)?.modified()?.duration_since(UNIX_EPOCH)
        .ok().and_then(|time| u64::try_from(time.as_millis()).ok());
    Ok(Fingerprint { sha256: digest(path)?, modified_ms })
}

fn directory(folder: &Path) -> io::Result<()> {
    if !folder.try_exists()? {
        files::folders(folder)?;
    }
    if !fs::symlink_metadata(folder)?.is_dir() {
        return Err(io::Error::other("invalid legacy backup directory"));
    }
    Ok(())
}

fn preserve(root: &Path, hash: &str, source: &Path) -> io::Result<()> {
    let folder = root.join("contents");
    directory(&folder)?;
    let destination = folder.join(hash);
    if !destination.try_exists()? {
        replace::whole(&destination, true, |copy| io::copy(&mut File::open(source)?, copy).map(drop))?;
    }
    if !fs::symlink_metadata(&destination)?.is_file() || digest(&destination)? != hash {
        return Err(io::Error::other("the legacy copy does not match"));
    }
    Ok(())
}

fn page(install: &Install, home: &Path) -> io::Result<BTreeMap<String, String>> {
    let stores = install.stores()?;
    match source::read_old(home, &stores, OLD_ORIGIN, &install.version) {
        Ok(Old::Found { keys, .. }) => Ok(keys.into_iter().filter_map(|(key, text)| {
            scrub::setting(&key, text).map(|value| (key, value))
        }).collect()),
        Ok(Old::NeverRan) | Err(Trouble::EmptyButSynced) => Ok(BTreeMap::new()),
        Err(_) => Err(io::Error::other("cannot back up the old web storage")),
    }
}

fn compare(original: &Sources, latest: &Sources) -> BTreeSet<String> {
    original.keys().chain(latest.keys()).filter(|key| {
        original.get(*key).map(|stamp| &stamp.sha256) != latest.get(*key).map(|stamp| &stamp.sha256)
    }).cloned().collect()
}

pub fn record(install: &Install, data: &Path) -> io::Result<BTreeSet<String>> {
    let portable = install.self_contained();
    let identified = install.home();
    let web_only = identified.is_none() && !portable;
    let (home, paths) = match identified {
        Some(home) => {
            let paths = inventory(&home)?;
            (home, paths)
        }
        None if portable => {
            let paths = inventory(data)?;
            if paths.is_empty() {
                return Ok(BTreeSet::new());
            }
            (data.to_owned(), paths)
        }
        None => {
            let Some(base) = &install.app_data else { return Ok(BTreeSet::new()) };
            let stores = install.stores()?;
            if stores.leveldb.is_none() && stores.sqlite.is_none() {
                return Ok(BTreeSet::new());
            }
            (base.clone(), BTreeMap::new())
        }
    };
    let backups = data.join(backup::FOLDER);
    directory(&backups)?;
    let root = backups.join(FOLDER);
    directory(&root)?;
    let file = root.join(RECORD);
    let known = files::read(&file)?.map(|bytes| serde_json::from_slice::<Record>(&bytes)).transpose()?;
    if web_only && known.as_ref().is_some_and(|record| record.latest.keys().any(|name| !name.starts_with(WEB))) {
        return Err(io::Error::other("the previous legacy folder is unavailable"));
    }
    let first_portable = portable && known.as_ref().is_none_or(|record| !record.portable);
    let mut latest = Sources::new();
    for (name, path) in &paths {
        latest.insert(name.clone(), fingerprint(path)?);
    }
    let mut trouble = None;
    let web = match page(install, &home) {
        Ok(web) => web,
        Err(error) if first_portable => return Err(error),
        Err(error) => {
            trouble = Some(error);
            if let Some(previous) = &known {
                for (name, stamp) in &previous.latest {
                    if name.starts_with(WEB) {
                        latest.insert(name.clone(), stamp.clone());
                    }
                }
            }
            BTreeMap::new()
        }
    };
    for (key, value) in &web {
        latest.insert(format!("{WEB}{key}"), Fingerprint { sha256: files::sha256(value.as_bytes()), modified_ms: None });
    }
    let mut record = known.unwrap_or_else(|| Record { original: latest.clone(), ..Record::default() });
    let changed = compare(&record.original, &latest);
    let db_changed = changed.contains(CLIPBOARD) || changed.contains(JOURNAL);
    for (name, path) in &paths {
        if first_portable || changed.contains(name) || (db_changed && matches!(name.as_str(), CLIPBOARD | JOURNAL)) {
            preserve(&root, &latest[name].sha256, path)?;
        }
    }
    for (key, value) in &web {
        let name = format!("{WEB}{key}");
        if first_portable || changed.contains(&name) {
            let folder = root.join("contents");
            directory(&folder)?;
            let destination = folder.join(&latest[&name].sha256);
            if !destination.try_exists()? {
                files::write(&destination, value.as_bytes())?;
            }
            if !fs::symlink_metadata(&destination)?.is_file() || digest(&destination)? != latest[&name].sha256 {
                return Err(io::Error::other("the web copy does not match"));
            }
        }
    }
    if first_portable && (paths != inventory(&home)? || web != page(install, &home)? || paths.iter().any(|(name, path)| {
        fingerprint(path).as_ref().ok() != latest.get(name)
    })) {
        return Err(io::Error::other("the portable data changed during backup"));
    }
    if record.latest != latest || first_portable {
        record.latest = latest;
        record.changed.clone_from(&changed);
        record.portable |= portable;
        let bytes = serde_json::to_vec_pretty(&record)?;
        files::write(&file, &bytes)?;
        if files::read(&file)?.as_ref() != Some(&bytes) {
            return Err(io::Error::other("the legacy backup record does not match"));
        }
    }
    if let Some(error) = trouble {
        return Err(error);
    }
    Ok(changed)
}

pub fn portable_saved(data: &Path) -> bool {
    let record = data.join(backup::FOLDER).join(FOLDER).join(RECORD);
    files::read(&record).ok().flatten().and_then(|bytes| serde_json::from_slice::<Record>(&bytes).ok())
        .is_some_and(|record| record.portable)
}

#[cfg(test)]
mod tests;
