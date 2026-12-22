use serde::{Deserialize, Serialize};
use std::{collections::BTreeMap, fs, io, path::Path, thread, time::Duration};

use super::{
    layout::Doc,
    target::{may_be_same_target, same_target, FolderIds},
};

pub const DIR_NAME: &str = "sync-state";
const STATE_FILE: &str = "state.json";
pub const ENCRYPTED_TARGETS_FILE: &str = "sync-encrypted.json";
pub const UNKNOWN_KEY_ID: &str = "unknown";
const LOST_TARGETS: &str = "damaged";
pub const LAN_TARGET: &str = "lan";
const READ_RETRY_WAITS: [Duration; 3] = [Duration::from_millis(50), Duration::from_millis(100), Duration::from_millis(150)];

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
}

fn write(path: &Path, bytes: &[u8]) -> Result<(), String> {
    if let Some(dir) = path.parent() {
        fs::create_dir_all(dir).map_err(|error| format!("Could not create {}: {error}", dir.display()))?;
    }
    fuyu_base::fs_write::replace_file(path, bytes).map_err(|error| format!("Could not write {}: {error}", path.display()))
}

fn read_when_free(path: &Path) -> Result<Option<Vec<u8>>, String> {
    let mut waits = READ_RETRY_WAITS.iter();
    loop {
        match fs::read(path) {
            Ok(bytes) => return Ok(Some(bytes)),
            Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(None),
            Err(error) => match waits.next() {
                Some(wait) => thread::sleep(*wait),
                None => return Err(format!("Could not read {}: {error}", path.display())),
            },
        }
    }
}

pub fn read_state(dir: &Path) -> Result<State, String> {
    Ok(read_when_free(&dir.join(STATE_FILE))?.map_or_else(State::default, |bytes| {
        serde_json::from_slice(&bytes).unwrap_or_else(|_| State {
            encrypted_key_id: Some(UNKNOWN_KEY_ID.into()),
            ..State::default()
        })
    }))
}

pub fn load_state(dir: &Path) -> State {
    fs::read(dir.join(STATE_FILE)).ok().and_then(|bytes| serde_json::from_slice(&bytes).ok()).unwrap_or_default()
}

pub fn save_state(dir: &Path, state: &State) -> Result<(), String> {
    let bytes = serde_json::to_vec_pretty(state).map_err(|error| error.to_string())?;
    write(&dir.join(STATE_FILE), &bytes)
}

fn doc_path(dir: &Path, category: &str) -> std::path::PathBuf {
    dir.join(format!("{category}.json"))
}

pub fn load(dir: &Path, category: &str) -> Option<Doc> {
    let bytes = fs::read(doc_path(dir, category)).ok()?;
    serde_json::from_slice(&bytes).ok()
}

pub fn save(dir: &Path, category: &str, doc: &Doc) -> Result<(), String> {
    let bytes = serde_json::to_vec(doc).map_err(|error| error.to_string())?;
    write(&doc_path(dir, category), &bytes)
}

pub fn remember_encryption(dir: &Path, key_id: &str) -> Result<(), String> {
    let mut state = load_state(dir);
    state.encrypted_key_id = Some(key_id.to_owned());
    state.known_plain = false;
    save_state(dir, &state)
}

pub fn forget_encryption(dir: &Path) -> Result<(), String> {
    let mut state = load_state(dir);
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

pub fn retarget(home: &Path, previous: Option<&str>, next: Option<&str>) -> Result<(), String> {
    let stored = encrypted_target_keys(home);
    let ids = FolderIds::probe(stored.iter().map(String::as_str).chain(previous).chain(next));
    retarget_with_fallback(home, previous, next, None, &ids)
}

pub fn retarget_with_fallback(
    home: &Path,
    previous: Option<&str>,
    next: Option<&str>,
    fallback_previous_key_id: Option<&str>,
    ids: &FolderIds,
) -> Result<(), String> {
    let dir = home.join(DIR_NAME);
    let path = home.join(ENCRYPTED_TARGETS_FILE);
    let state = read_state(&dir)?;
    let mut changed = false;
    let mut encrypted = match read_when_free(&path)? {
        None => BTreeMap::new(),
        Some(bytes) => match parse_targets(&bytes) {
            Some(targets) => targets,
            None => {
                write(&path.with_extension(format!("damaged-{}.json", super::clock::wall_ms())), &bytes)?;
                changed = true;
                let mut targets = salvage_targets(&bytes);
                targets.insert(LOST_TARGETS.into(), UNKNOWN_KEY_ID.into());
                targets
            }
        },
    };
    if let Some(previous) = previous.filter(|previous| *previous != LAN_TARGET) {
        let before = encrypted.len();
        encrypted.retain(|stored, _| !same_target(stored, previous, ids));
        changed |= encrypted.len() != before;
        if let Some(key_id) = state.encrypted_key_id.or_else(|| fallback_previous_key_id.map(str::to_owned)) {
            encrypted.insert(previous.to_owned(), key_id);
            changed = true;
        }
    }
    let restored_key_id = next.filter(|next| *next != LAN_TARGET).and_then(|next| {
        let known = encrypted
            .iter()
            .find(|(stored, _)| same_target(stored, next, ids))
            .or_else(|| encrypted.iter().find(|(stored, _)| may_be_same_target(stored, next, ids)))
            .map(|(_, key_id)| key_id.clone());
        known.or_else(|| {
            let lost = encrypted.remove(LOST_TARGETS);
            changed |= lost.is_some();
            lost
        })
    });
    if changed {
        write(&path, &serde_json::to_vec_pretty(&encrypted).map_err(|error| error.to_string())?)?;
    }
    forget(&dir);
    match restored_key_id {
        Some(key_id) => save_state(&dir, &State { encrypted_key_id: Some(key_id), ..State::default() }),
        None => Ok(()),
    }
}

pub fn forget(dir: &Path) {
    let _ = fs::remove_dir_all(dir);
}
