use std::collections::BTreeMap;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::time::UNIX_EPOCH;

use crate::backup;
use crate::keys::{BACKUP_KEYS, kept_in_backup, kept_in_settings};
use crate::settings::{self, State};
use crate::weblocal::{self, storage};

const WRITTEN_AFTER_SNAPSHOT: u64 = 2 * 60 * 1000;

#[derive(Debug, Clone, Default)]
pub struct Stores {
    pub leveldb: Option<PathBuf>,
    pub sqlite: Option<PathBuf>,
}

impl Stores {
    pub fn under(webview_data: &Path) -> Stores {
        if weblocal::is_webkit(webview_data) {
            return Stores { leveldb: None, sqlite: Some(webview_data.to_path_buf()) };
        }
        let profile = webview_data.join("Default");
        let leveldb = profile.join("Local Storage").join("leveldb");
        let sqlite = profile.join("LocalStorage");
        Stores { leveldb: leveldb.is_dir().then_some(leveldb), sqlite: sqlite.is_file().then_some(sqlite) }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum From {
    Store,
    InstallSnapshot,
    SettingsAlone,
}

#[derive(Debug)]
pub enum Old {
    Found { keys: BTreeMap<String, String>, from: From },
    NeverRan,
}

#[derive(Debug)]
pub enum Trouble {
    TwoStores,
    Unreadable(weblocal::Error),
    EmptyButSynced,
    Io(io::Error),
}

impl std::convert::From<io::Error> for Trouble {
    fn from(error: io::Error) -> Self {
        Self::Io(error)
    }
}

pub fn read_old(home: &Path, stores: &Stores, origin: &str, new_version: &str) -> Result<Old, Trouble> {
    let snapshot = fresh_snapshot(home, stores, new_version)?;
    let instead = |keys: BTreeMap<String, String>| {
        let from = if keys.keys().all(|key| kept_in_settings(key)) { From::SettingsAlone } else { From::InstallSnapshot };
        Ok(Old::Found { keys, from })
    };
    let store = match (&stores.leveldb, &stores.sqlite) {
        (Some(_), Some(_)) => return snapshot.map_or(Err(Trouble::TwoStores), instead),
        (Some(store), None) | (None, Some(store)) => Some(store),
        (None, None) => None,
    };
    let read = store.map(|store| storage::read(store, origin));
    let mut keys = match read {
        Some(Ok(found)) => found
            .items
            .iter()
            .map(|(key, value)| (String::from_utf16_lossy(key), String::from_utf16_lossy(value)))
            .filter(|(key, _)| kept_in_backup(key))
            .collect::<BTreeMap<_, _>>(),
        Some(Err(weblocal::Error::Missing(_))) | None => BTreeMap::new(),
        Some(Err(error)) => return snapshot.map_or(Err(Trouble::Unreadable(error)), instead),
    };
    if let Some(snapshot) = snapshot
        && BACKUP_KEYS.iter().any(|key| snapshot.get(*key) != keys.get(*key))
    {
        keys.extend(snapshot);
        return Ok(Old::Found { keys, from: From::InstallSnapshot });
    }
    if keys.is_empty() {
        if matches!(settings::read(home)?, State::Loaded(document) if !document.keys().is_empty()) {
            return Err(Trouble::EmptyButSynced);
        }
        return Ok(Old::NeverRan);
    }
    Ok(Old::Found { keys, from: From::Store })
}

fn fresh_snapshot(home: &Path, stores: &Stores, new_version: &str) -> io::Result<Option<BTreeMap<String, String>>> {
    let Some((taken, keys)) = backup::taken_for(home, new_version)? else { return Ok(None) };
    let changed = [&stores.leveldb, &stores.sqlite].into_iter().flatten().filter_map(|store| modified(store)).max();
    Ok(changed.is_none_or(|changed| changed <= taken + WRITTEN_AFTER_SNAPSHOT).then_some(keys))
}

fn modified(path: &Path) -> Option<u64> {
    let own = |path: &Path| {
        let time = fs::metadata(path).ok()?.modified().ok()?;
        u64::try_from(time.duration_since(UNIX_EPOCH).ok()?.as_millis()).ok()
    };
    if weblocal::is_webkit(path) {
        return weblocal::webkit_databases(path).iter().filter_map(|database| modified(database)).max();
    }
    if path.is_dir() {
        return fs::read_dir(path).ok()?.flatten().filter_map(|entry| {
            let name = entry.file_name().to_string_lossy().into_owned();
            (name.ends_with(".log") || name.ends_with(".ldb")).then(|| own(&entry.path())).flatten()
        }).max();
    }
    let mut journal = path.as_os_str().to_owned();
    journal.push("-wal");
    own(path).max(own(Path::new(&journal)))
}
