use std::collections::BTreeMap;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::time::UNIX_EPOCH;

use crate::backup;
use crate::keys::{kept_in_backup, kept_in_settings};
use crate::settings::{self, State};
use crate::weblocal::{self, storage};

const WRITTEN_AFTER_SNAPSHOT: u64 = 2 * 60 * 1000;

#[derive(Debug, Clone, Default)]
pub struct Stores {
    pub leveldb: Option<PathBuf>,
    pub sqlite: Option<PathBuf>,
}

impl Stores {
    pub fn under(webview_data: &Path) -> io::Result<Stores> {
        if webview_data.join("WebsiteData").try_exists()? {
            if !weblocal::is_webkit(webview_data) {
                return Err(io::Error::other("cannot open WebsiteData"));
            }
            return Ok(Stores { leveldb: None, sqlite: Some(webview_data.to_path_buf()) });
        }
        let profile = webview_data.join("Default");
        let local = profile.join("Local Storage");
        for folder in [webview_data, profile.as_path(), local.as_path()] {
            if folder.try_exists()? && !folder.is_dir() {
                return Err(io::Error::other("invalid web storage directory"));
            }
        }
        let leveldb = local.join("leveldb");
        let sqlite = profile.join("LocalStorage");
        let has_db = sqlite.try_exists()?;
        let has_log = profile.join("LocalStorage-wal").try_exists()?;
        let has_level = leveldb.try_exists()?;
        if (has_level && !leveldb.is_dir()) || (has_db && !sqlite.is_file()) {
            return Err(io::Error::other("unexpected web storage path"));
        }
        Ok(Stores { leveldb: has_level.then_some(leveldb), sqlite: (has_db || has_log).then_some(sqlite) })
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
    let snapshot = fresh_snapshot(home, stores, new_version)?.map(|mut keys| {
        keys.retain(|key, _| kept_in_backup(key));
        let from = if keys.keys().all(|key| kept_in_settings(key)) { From::SettingsAlone } else { From::InstallSnapshot };
        Old::Found { keys, from }
    });
    let store = match (&stores.leveldb, &stores.sqlite) {
        (Some(_), Some(_)) => return snapshot.ok_or(Trouble::TwoStores),
        (Some(store), None) | (None, Some(store)) => Some(store),
        (None, None) => None,
    };
    let read = store.map(|store| storage::read(store, origin));
    let mut keys = match read {
        Some(Ok(found)) if found.stats.torn_tails > 0 => {
            return snapshot.ok_or_else(|| Trouble::Unreadable(weblocal::Error::Incomplete("LevelDB log".into())));
        }
        Some(Ok(found)) => found
            .items
            .iter()
            .map(|(key, value)| (String::from_utf16_lossy(key), String::from_utf16_lossy(value)))
            .filter(|(key, _)| kept_in_backup(key))
            .collect::<BTreeMap<_, _>>(),
        Some(Err(weblocal::Error::Missing(_))) | None => BTreeMap::new(),
        Some(Err(error)) => return snapshot.ok_or(Trouble::Unreadable(error)),
    };
    if let Some(Old::Found { keys: newer, from }) = snapshot {
        if keys.is_empty() || (from == From::InstallSnapshot && keys != newer) {
            return Ok(Old::Found { keys: newer, from });
        }
        if newer.iter().any(|(key, value)| keys.get(key) != Some(value)) {
            keys.extend(newer);
            return Ok(Old::Found { keys, from: From::InstallSnapshot });
        }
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
    Ok(changed.is_none_or(|changed| changed <= taken.saturating_add(WRITTEN_AFTER_SNAPSHOT)).then_some(keys))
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
