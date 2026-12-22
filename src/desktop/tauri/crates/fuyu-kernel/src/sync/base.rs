use serde::{Deserialize, Serialize};
use std::{collections::BTreeMap, fs, path::Path};

use super::layout::Doc;

pub const DIR_NAME: &str = "sync-state";
const STATE_FILE: &str = "state.json";
pub const ENCRYPTED_TARGETS_FILE: &str = "sync-encrypted.json";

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

enum LoadedTargets {
    Clean(BTreeMap<String, String>),
    Damaged,
}

fn load_encrypted_targets(path: &Path) -> LoadedTargets {
    match fs::read(path) {
        Ok(bytes) => serde_json::from_slice(&bytes)
            .map(LoadedTargets::Clean)
            .unwrap_or(LoadedTargets::Damaged),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
            LoadedTargets::Clean(BTreeMap::new())
        }
        Err(_) => LoadedTargets::Damaged,
    }
}

pub fn retarget(home: &Path, previous: Option<&str>, next: Option<&str>) -> Result<(), String> {
    retarget_with_fallback(home, previous, next, None)
}

pub fn retarget_with_fallback(
    home: &Path,
    previous: Option<&str>,
    next: Option<&str>,
    fallback_previous_key_id: Option<&str>,
) -> Result<(), String> {
    let dir = home.join(DIR_NAME);
    let path = home.join(ENCRYPTED_TARGETS_FILE);
    let (mut encrypted, damaged) = match load_encrypted_targets(&path) {
        LoadedTargets::Clean(map) => (map, false),
        LoadedTargets::Damaged => (BTreeMap::new(), true),
    };
    if let Some(previous) = previous {
        let effective_key_id = load_state(&dir)
            .encrypted_key_id
            .or_else(|| fallback_previous_key_id.map(str::to_owned));
        let matching: Vec<String> = encrypted
            .keys()
            .filter(|stored| super::config::targets_match(stored, previous))
            .cloned()
            .collect();
        let mut changed = false;
        for old_key in matching {
            encrypted.remove(&old_key);
            changed = true;
        }
        if let Some(key_id) = effective_key_id {
            encrypted.insert(super::config::normalize_target_key(previous), key_id);
            changed = true;
        }
        if changed && (!damaged || !encrypted.is_empty()) {
            write(&path, &serde_json::to_vec_pretty(&encrypted).map_err(|error| error.to_string())?)?;
        }
    }
    forget(&dir);
    let restored_key_id = next.and_then(|next| {
        encrypted
            .iter()
            .find(|(stored, _)| super::config::targets_match(stored, next))
            .map(|(_, key_id)| key_id.clone())
            .or_else(|| damaged.then(|| String::from("unknown")))
    });
    match restored_key_id {
        Some(key_id) => save_state(&dir, &State { encrypted_key_id: Some(key_id), ..State::default() }),
        None => Ok(()),
    }
}

pub fn forget(dir: &Path) {
    let _ = fs::remove_dir_all(dir);
}
