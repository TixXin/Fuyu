use serde::{Deserialize, Serialize};
use std::{
    collections::{BTreeMap, BTreeSet},
    fs, io,
    path::{Path, PathBuf},
    thread,
    time::Duration,
};

use super::{
    config::SyncCategory,
    layout::Doc,
    older_versions::OlderUntil,
    stored_file::{self, LoadError},
    target::{may_be_same_target, same_target, FolderIds},
};

pub const DIR_NAME: &str = "sync-state";
const STATE_FILE: &str = "state.json";
pub const ENCRYPTED_TARGETS_FILE: &str = "sync-encrypted.json";
pub const UNKNOWN_KEY_ID: &str = "unknown";
const LOST_TARGETS: &str = "damaged";
pub const LAN_TARGET: &str = "lan";
const NO_TARGET: &str = "off";
const RETRY_WAITS: [Duration; 3] = [Duration::from_millis(50), Duration::from_millis(100), Duration::from_millis(150)];

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct State {
    #[serde(default)]
    pub synced_once: bool,
    #[serde(default)]
    pub backed_up: bool,
    #[serde(default)]
    pub last_sync_at: u64,
    #[serde(default)]
    pub device_info_at: u64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub encrypted_key_id: Option<String>,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub known_plain: bool,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub seen_writes: BTreeMap<String, u64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub target: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub plain_agreed: Option<BTreeSet<String>>,
    #[serde(default, skip_serializing_if = "BTreeSet::is_empty")]
    pub restarted: BTreeSet<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub older_until: Option<OlderUntil>,
}

impl State {
    pub fn no_longer_sealed(&mut self, path: &str) {
        if let Some(agreed) = &mut self.plain_agreed {
            agreed.remove(path);
        }
    }
}

#[derive(Debug, Clone, Copy)]
pub struct Place<'a> {
    pub home: &'a Path,
    pub target: &'a str,
}

fn write(path: &Path, bytes: &[u8]) -> Result<(), String> {
    if let Some(dir) = path.parent() {
        fs::create_dir_all(dir).map_err(|error| format!("Could not create {}: {error}", dir.display()))?;
    }
    fuyu_base::fs_write::replace_file(path, bytes).map_err(|error| format!("Could not write {}: {error}", path.display()))
}

fn when_free<T>(mut step: impl FnMut() -> io::Result<T>) -> io::Result<Option<T>> {
    let mut waits = RETRY_WAITS.iter();
    loop {
        match step() {
            Ok(done) => return Ok(Some(done)),
            Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(None),
            Err(error) => match waits.next() {
                Some(wait) => thread::sleep(*wait),
                None => return Err(error),
            },
        }
    }
}

fn read_when_free(path: &Path) -> Result<Option<Vec<u8>>, String> {
    when_free(|| fs::read(path)).map_err(|error| format!("Could not read {}: {error}", path.display()))
}

fn remove(path: &Path) -> Result<(), String> {
    when_free(|| if path.is_dir() { fs::remove_dir_all(path) } else { fs::remove_file(path) })
        .map(|_| ())
        .map_err(|error| format!("Could not remove {}: {error}", path.display()))
}

fn stored_state(dir: &Path) -> Result<Option<State>, String> {
    Ok(read_when_free(&dir.join(STATE_FILE))?.map(|bytes| {
        serde_json::from_slice(&bytes).unwrap_or_else(|_| State {
            encrypted_key_id: Some(UNKNOWN_KEY_ID.into()),
            ..State::default()
        })
    }))
}

pub fn read_state(dir: &Path) -> Result<State, String> {
    stored_state(dir).map(Option::unwrap_or_default)
}

pub fn state_at(place: Place, unexplained_key_id: Option<&str>) -> Result<State, String> {
    if let Some(mut state) = stored_state(&place.home.join(DIR_NAME))? {
        let here = state.target.as_deref().is_none_or(|target| {
            target == place.target || same_target(target, place.target, &FolderIds::probe([target, place.target]))
        });
        if here {
            state.target = Some(place.target.to_owned());
            return Ok(state);
        }
    }
    let ids = probe_with_records(place.home, [place.target]);
    enter(place.home, Some(place.target), unexplained_key_id, &ids)
}

pub fn load_state(dir: &Path) -> State {
    fs::read(dir.join(STATE_FILE)).ok().and_then(|bytes| serde_json::from_slice(&bytes).ok()).unwrap_or_default()
}

pub fn save_state(dir: &Path, state: &State) -> Result<(), String> {
    let bytes = serde_json::to_vec_pretty(state).map_err(|error| error.to_string())?;
    write(&dir.join(STATE_FILE), &bytes)
}

fn doc_path(dir: &Path, category: &str) -> PathBuf {
    dir.join(format!("{category}.json"))
}

pub fn load(dir: &Path, category: &str) -> Result<Option<Doc>, LoadError> {
    stored_file::load(&doc_path(dir, category))
}

pub fn keep_damaged(dir: &Path, category: &str) -> Result<(), String> {
    crate::todos::recovery::set_aside(&doc_path(dir, category)).map(|_| ())
}

pub fn save(dir: &Path, category: &str, doc: &Doc) -> Result<(), String> {
    let bytes = serde_json::to_vec(doc).map_err(|error| error.to_string())?;
    write(&doc_path(dir, category), &bytes)
}

pub fn remember_encryption(dir: &Path, key_id: &str) -> Result<(), String> {
    let mut state = read_state(dir)?;
    state.encrypted_key_id = Some(key_id.to_owned());
    state.known_plain = false;
    state.plain_agreed = None;
    save_state(dir, &state)
}

pub fn forget_encryption(dir: &Path) -> Result<(), String> {
    let mut state = read_state(dir)?;
    if state.encrypted_key_id.take().is_none() && state.known_plain {
        return Ok(());
    }
    state.known_plain = true;
    save_state(dir, &state)
}

fn parse_targets(bytes: &[u8]) -> Option<BTreeMap<String, String>> {
    serde_json::from_slice(bytes).ok()
}

fn salvage_targets(bytes: &[u8]) -> BTreeMap<String, String> {
    String::from_utf8_lossy(bytes)
        .lines()
        .map(|line| line.trim().trim_start_matches('{').trim_end_matches(['}', ',']))
        .filter_map(|entry| parse_targets(format!("{{{entry}}}").as_bytes()))
        .flatten()
        .collect()
}

pub fn encrypted_target_keys(home: &Path) -> Vec<String> {
    match read_when_free(&home.join(ENCRYPTED_TARGETS_FILE)) {
        Ok(Some(bytes)) => parse_targets(&bytes).unwrap_or_else(|| salvage_targets(&bytes)).into_keys().collect(),
        _ => Vec::new(),
    }
}

fn probe_with_records<'a>(home: &Path, targets: impl IntoIterator<Item = &'a str>) -> FolderIds {
    let mut keys = encrypted_target_keys(home);
    keys.extend(targets.into_iter().map(str::to_owned));
    FolderIds::probe(keys.iter().map(String::as_str))
}

struct Records {
    path: PathBuf,
    keys: BTreeMap<String, String>,
    changed: bool,
    never_written: bool,
}

impl Records {
    fn open(home: &Path) -> Result<Self, String> {
        let path = home.join(ENCRYPTED_TARGETS_FILE);
        let Some(bytes) = read_when_free(&path)? else {
            return Ok(Self { path, keys: BTreeMap::new(), changed: false, never_written: true });
        };
        if let Some(keys) = parse_targets(&bytes) {
            return Ok(Self { path, keys, changed: false, never_written: false });
        }
        write(&path.with_extension(format!("damaged-{}.json", super::clock::wall_ms())), &bytes)?;
        let mut keys = salvage_targets(&bytes);
        keys.insert(LOST_TARGETS.into(), UNKNOWN_KEY_ID.into());
        Ok(Self { path, keys, changed: true, never_written: false })
    }

    fn find(&self, target: &str, ids: &FolderIds) -> Option<String> {
        self.keys
            .iter()
            .find(|(stored, _)| same_target(stored, target, ids))
            .or_else(|| self.keys.iter().find(|(stored, _)| may_be_same_target(stored, target, ids)))
            .map(|(_, key_id)| key_id.clone())
    }

    fn set(&mut self, target: &str, key_id: Option<&str>, ids: &FolderIds) {
        let before = self.keys.clone();
        self.keys.retain(|stored, _| !same_target(stored, target, ids));
        if let Some(key_id) = key_id {
            self.keys.insert(target.to_owned(), key_id.to_owned());
        }
        self.changed |= self.keys != before;
    }

    fn save(self) -> Result<(), String> {
        if !self.changed {
            return Ok(());
        }
        write(&self.path, &serde_json::to_vec_pretty(&self.keys).map_err(|error| error.to_string())?)
    }
}

pub fn record_encryption(place: Place, key_id: Option<&str>) -> Result<(), String> {
    if place.target == LAN_TARGET {
        return Ok(());
    }
    let mut records = Records::open(place.home)?;
    if records.keys.get(place.target).map(String::as_str) != key_id || key_id.is_none() && !records.keys.is_empty() {
        let ids = probe_with_records(place.home, [place.target]);
        records.set(place.target, key_id, &ids);
    }
    records.save()
}

pub fn another_location_needs_key(home: &Path, key_id: Option<&str>) -> bool {
    match read_when_free(&home.join(ENCRYPTED_TARGETS_FILE)) {
        Ok(None) => false,
        Ok(Some(bytes)) => parse_targets(&bytes).is_none_or(|keys| keys.values().any(|kept| kept == UNKNOWN_KEY_ID || key_id.is_none_or(|key_id| kept == key_id))),
        Err(_) => true,
    }
}

pub fn retarget(home: &Path, previous: Option<&str>, next: Option<&str>) -> Result<(), String> {
    let ids = probe_with_records(home, previous.into_iter().chain(next));
    leave(home, previous, None, &ids)?;
    enter(home, next, None, &ids).map(|_| ())
}

pub fn leave(home: &Path, previous: Option<&str>, fallback_key_id: Option<&str>, ids: &FolderIds) -> Result<(), String> {
    let dir = home.join(DIR_NAME);
    let state = stored_state(&dir)?;
    let mut records = Records::open(home)?;
    let known = state.as_ref().filter(|state| {
        state.target.as_deref().is_none_or(|target| previous.is_some_and(|previous| same_target(target, previous, ids)))
    });
    if let (Some(state), Some(previous)) = (known, previous.filter(|previous| *previous != LAN_TARGET)) {
        records.set(previous, state.encrypted_key_id.as_deref().or(fallback_key_id), ids);
    }
    records.save()?;
    match state {
        Some(state) if state.target.is_none() => {
            save_state(&dir, &State { target: Some(previous.unwrap_or(NO_TARGET).to_owned()), ..state })
        }
        _ => Ok(()),
    }
}

pub fn enter(home: &Path, next: Option<&str>, unexplained_key_id: Option<&str>, ids: &FolderIds) -> Result<State, String> {
    let dir = home.join(DIR_NAME);
    let mut records = Records::open(home)?;
    let mut state = State { target: next.map(str::to_owned), ..State::default() };
    let mut lost = false;
    if let Some(next) = next.filter(|next| *next != LAN_TARGET) {
        state.encrypted_key_id = records.find(next, ids);
        if state.encrypted_key_id.is_none() && records.never_written {
            state.encrypted_key_id = unexplained_key_id.map(str::to_owned);
        }
        if state.encrypted_key_id.is_none() && records.keys.contains_key(LOST_TARGETS) {
            state.encrypted_key_id = Some(UNKNOWN_KEY_ID.to_owned());
            lost = true;
        }
    }
    clear(&dir)?;
    if state.encrypted_key_id.is_some() {
        save_state(&dir, &state)?;
    }
    if lost {
        records.keys.remove(LOST_TARGETS);
        records.changed = true;
    }
    records.save()?;
    Ok(state)
}

pub fn clear(dir: &Path) -> Result<(), String> {
    let entries = match when_free(|| fs::read_dir(dir)) {
        Ok(Some(entries)) => entries,
        Ok(None) => return Ok(()),
        Err(error) => return Err(format!("Could not read {}: {error}", dir.display())),
    };
    for entry in entries.flatten().filter(|entry| entry.file_name() != STATE_FILE) {
        remove(&entry.path())?;
    }
    remove(&dir.join(STATE_FILE))?;
    let _ = fs::remove_dir(dir);
    Ok(())
}

pub fn drop_docs_after_restore(dir: &Path, marker: &Path) -> Result<(), String> {
    if !marker.exists() {
        return Ok(());
    }
    let synced = SyncCategory::ALL.iter().map(|category| category.name()).filter(|name| doc_path(dir, name).exists());
    let synced: BTreeSet<String> = synced.map(str::to_owned).collect();
    if let Some(mut state) = stored_state(dir)?.filter(|_| !synced.is_empty()) {
        state.restarted.extend(synced);
        save_state(dir, &state)?;
    }
    for category in SyncCategory::ALL {
        remove(&doc_path(dir, category.name()))?;
    }
    remove(marker)
}
