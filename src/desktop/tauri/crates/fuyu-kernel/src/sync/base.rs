use serde::{Deserialize, Serialize};
use std::{collections::BTreeMap, fs, path::Path};

use super::layout::Doc;

pub const DIR_NAME: &str = "sync-state";
const STATE_FILE: &str = "state.json";
const ENCRYPTED_TARGETS_FILE: &str = "sync-encrypted.json";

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

pub fn forget_encryption(dir: &Path) -> Result<(), String> {
    let mut state = load_state(dir);
    if state.encrypted_key_id.take().is_none() {
        return Ok(());
    }
    save_state(dir, &state)
}

pub fn retarget(home: &Path, previous: Option<&str>, next: Option<&str>) -> Result<(), String> {
    let dir = home.join(DIR_NAME);
    let path = home.join(ENCRYPTED_TARGETS_FILE);
    let mut encrypted: BTreeMap<String, String> = fs::read(&path).ok().and_then(|bytes| serde_json::from_slice(&bytes).ok()).unwrap_or_default();
    if let Some(previous) = previous {
        let changed = match load_state(&dir).encrypted_key_id {
            Some(key_id) => encrypted.insert(previous.to_string(), key_id.clone()).as_ref() != Some(&key_id),
            None => encrypted.remove(previous).is_some(),
        };
        if changed {
            write(&path, &serde_json::to_vec_pretty(&encrypted).map_err(|error| error.to_string())?)?;
        }
    }
    forget(&dir);
    match next.and_then(|next| encrypted.remove(next)) {
        Some(key_id) => save_state(&dir, &State { encrypted_key_id: Some(key_id), ..State::default() }),
        None => Ok(()),
    }
}

pub fn forget(dir: &Path) {
    let _ = fs::remove_dir_all(dir);
}
