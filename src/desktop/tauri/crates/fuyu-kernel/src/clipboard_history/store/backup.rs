use rusqlite::Connection;
use serde_json::Value;
use sha2::{Digest, Sha256};
use std::{
    collections::HashSet,
    fs,
    path::{Path, PathBuf},
};

use super::sqlite::{clear_backup, key, meta, meta_json, set_meta};
use super::PersistedClipboardHistory;
use crate::clipboard_history::snippets::ClipboardSnippet;

pub const WINDOW_MS: i64 = 7 * 24 * 60 * 60 * 1000;
pub const WINDOW_OPENS: u32 = 3;

pub fn sha256_of(bytes: &[u8]) -> String {
    Sha256::digest(bytes).iter().map(|byte| format!("{byte:02x}")).collect()
}

pub fn snippet_ids(snippets: &[ClipboardSnippet]) -> HashSet<String> {
    snippets
        .iter()
        .filter_map(|snippet| serde_json::to_value(snippet).ok())
        .filter_map(|value| value.get("id").and_then(Value::as_str).map(str::to_string))
        .collect()
}

pub fn item_hashes(history: &PersistedClipboardHistory) -> HashSet<String> {
    history.items.iter().map(|item| item.hash.clone()).collect()
}

pub struct Backup {
    path: PathBuf,
    hashes: HashSet<String>,
    snippets: HashSet<String>,
}

pub struct Recorded {
    pub sha: String,
    pub hashes: HashSet<String>,
    pub snippets: HashSet<String>,
    pub since: i64,
    pub opens: u32,
}

pub fn recorded(conn: &Connection) -> Result<Option<Recorded>, String> {
    let Some(sha) = meta(conn, key::BACKUP_SHA)? else { return Ok(None) };
    Ok(Some(Recorded {
        sha,
        hashes: meta_json(conn, key::BACKUP_HASHES)?.unwrap_or_default(),
        snippets: meta_json(conn, key::BACKUP_SNIPPETS)?.unwrap_or_default(),
        since: meta(conn, key::BACKUP_SINCE)?.and_then(|text| text.parse().ok()).unwrap_or(0),
        opens: meta(conn, key::BACKUP_OPENS)?.and_then(|text| text.parse().ok()).unwrap_or(0),
    }))
}

fn json_set(set: &HashSet<String>) -> Result<String, String> {
    let mut sorted: Vec<&String> = set.iter().collect();
    sorted.sort();
    serde_json::to_string(&sorted).map_err(|error| error.to_string())
}

pub fn record(conn: &Connection, recorded: &Recorded) -> Result<(), String> {
    set_meta(conn, key::BACKUP_SHA, &recorded.sha)?;
    set_meta(conn, key::BACKUP_HASHES, &json_set(&recorded.hashes)?)?;
    set_meta(conn, key::BACKUP_SNIPPETS, &json_set(&recorded.snippets)?)?;
    set_meta(conn, key::BACKUP_SINCE, &recorded.since.to_string())?;
    set_meta(conn, key::BACKUP_OPENS, &recorded.opens.to_string())
}

pub fn count_open(conn: &Connection, path: &Path, recorded: &mut Recorded, now: i64) -> Result<bool, String> {
    recorded.opens = recorded.opens.saturating_add(1);
    if recorded.opens >= WINDOW_OPENS && now.saturating_sub(recorded.since) >= WINDOW_MS {
        match fs::remove_file(path) {
            Ok(()) => {}
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => {}
            Err(error) => return Err(format!("could not remove the old clipboard history backup: {error}")),
        }
        clear_backup(conn)?;
        return Ok(false);
    }
    set_meta(conn, key::BACKUP_OPENS, &recorded.opens.to_string())?;
    Ok(true)
}

impl Backup {
    pub fn new(path: PathBuf, recorded: Recorded) -> Self {
        Self { path, hashes: recorded.hashes, snippets: recorded.snippets }
    }

    pub fn shrink(&mut self, conn: &Connection, history: &PersistedClipboardHistory) -> Result<(), String> {
        let current = item_hashes(history);
        let current_snippets = snippet_ids(&history.snippets);
        let gone: HashSet<String> = self.hashes.difference(&current).cloned().collect();
        let gone_snippets: HashSet<String> = self.snippets.difference(&current_snippets).cloned().collect();
        if gone.is_empty() && gone_snippets.is_empty() {
            return Ok(());
        }
        let bytes = match fs::read(&self.path) {
            Ok(bytes) => bytes,
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
                self.hashes.clear();
                self.snippets.clear();
                return clear_backup(conn);
            }
            Err(error) => return Err(format!("could not read the old clipboard history backup: {error}")),
        };
        let mut file: Value = serde_json::from_slice(&bytes).map_err(|error| format!("the old clipboard history backup is not JSON: {error}"))?;
        let keep = |list: &mut Value, field: &str, drop: &HashSet<String>| {
            if let Some(entries) = list.as_array_mut() {
                entries.retain(|entry| !entry.get(field).and_then(Value::as_str).is_some_and(|value| drop.contains(value)));
            }
        };
        if let Some(items) = file.get_mut("items") {
            keep(items, "hash", &gone);
        }
        if let Some(snippets) = file.get_mut("snippets") {
            keep(snippets, "id", &gone_snippets);
        }
        let written = serde_json::to_vec(&file).map_err(|error| error.to_string())?;
        fuyu_base::fs_write::replace_file(&self.path, &written).map_err(|error| format!("could not rewrite the old clipboard history backup: {error}"))?;
        self.hashes.retain(|hash| !gone.contains(hash));
        self.snippets.retain(|id| !gone_snippets.contains(id));
        set_meta(conn, key::BACKUP_SHA, &sha256_of(&written))?;
        set_meta(conn, key::BACKUP_HASHES, &json_set(&self.hashes)?)?;
        set_meta(conn, key::BACKUP_SNIPPETS, &json_set(&self.snippets)?)
    }
}

pub fn merge(own: &mut PersistedClipboardHistory, older: &PersistedClipboardHistory, known: &HashSet<String>, known_snippets: &HashSet<String>) {
    let older_hashes = item_hashes(older);
    let older_snippets = snippet_ids(&older.snippets);
    let knows_snippets = !known_snippets.is_disjoint(&older_snippets);
    if knows_snippets || !known.is_disjoint(&older_hashes) {
        own.items.retain(|item| !(known.contains(&item.hash) && !older_hashes.contains(&item.hash)));
    }
    for item in &older.items {
        match own.items.iter_mut().find(|mine| mine.hash == item.hash) {
            Some(mine) if item.copied_at > mine.copied_at => {
                mine.copied_at = item.copied_at;
                if known.contains(&item.hash) {
                    mine.favorite = item.favorite;
                    mine.note = item.note.clone();
                    mine.tags = item.tags.clone();
                }
            }
            Some(_) => {}
            None if !known.contains(&item.hash) => own.items.push(item.clone()),
            None => {}
        }
    }
    own.items.sort_by_key(|item| std::cmp::Reverse(item.copied_at));
    let own_ids = snippet_ids(&own.snippets);
    if knows_snippets {
        let doomed: HashSet<String> = known_snippets.difference(&older_snippets).cloned().collect();
        own.snippets.retain(|snippet| !snippet_ids(std::slice::from_ref(snippet)).iter().any(|id| doomed.contains(id)));
    }
    for snippet in &older.snippets {
        let ids = snippet_ids(std::slice::from_ref(snippet));
        if ids.iter().all(|id| !own_ids.contains(id) && !known_snippets.contains(id)) {
            own.snippets.push(snippet.clone());
        }
    }
}
