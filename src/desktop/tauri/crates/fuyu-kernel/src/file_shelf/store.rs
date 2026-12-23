use serde::{Deserialize, Serialize};
use std::{collections::HashSet, fs, io::ErrorKind, path::Path};

use super::{availability::Presence, FileShelfItem};
use crate::todos::{recovery::set_aside, store::backup_path};
use fuyu_base::{
    fs_write::{replace_file, replace_file_durably},
    user_error::UserError,
};

pub const FILE_SHELF_FILE_NAME: &str = "file-shelf.json";

pub const MAX_ITEMS: usize = 100;
pub const MIN_MAX_ITEMS: usize = 20;
pub const MAX_MAX_ITEMS: usize = 200;

const DAY_MILLIS: i64 = 24 * 60 * 60 * 1_000;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct FileShelfOptions {
    pub max_items: usize,
    pub max_age_days: u32,
    pub remove_missing: bool,
}

impl Default for FileShelfOptions {
    fn default() -> Self {
        Self {
            max_items: MAX_ITEMS,
            max_age_days: 0,
            remove_missing: false,
        }
    }
}

impl FileShelfOptions {
    pub fn before_settings() -> Self {
        Self {
            max_items: MAX_MAX_ITEMS,
            ..Self::default()
        }
    }

    pub fn normalized(mut self) -> Self {
        self.max_items = self.max_items.clamp(MIN_MAX_ITEMS, MAX_MAX_ITEMS);
        self
    }
}

#[derive(Deserialize)]
struct StoredFileShelf {
    #[serde(default)]
    items: Vec<serde_json::Value>,
}

#[derive(Serialize)]
struct StoredFileShelfRef<'a> {
    items: &'a [FileShelfItem],
}

#[derive(Debug)]
enum Stored {
    Items(Vec<FileShelfItem>, Vec<u8>),
    Absent,
    Damaged,
}

fn read_stored(path: &Path) -> Result<Stored, UserError> {
    let bytes = match fs::read(path) {
        Ok(bytes) => bytes,
        Err(error) if error.kind() == ErrorKind::NotFound => return Ok(Stored::Absent),
        Err(error) => return Err(unreadable(format!("{}: {error}", path.display()))),
    };
    Ok(match parse_items(&bytes) {
        Some(items) => Stored::Items(items, bytes),
        None => Stored::Damaged,
    })
}

fn unreadable(detail: String) -> UserError {
    UserError::new("fileShelf.unreadable", "The file shelf list can't be read right now; Fuyu tries again every minute.").detail(detail)
}

pub fn load_items(path: &Path) -> Result<Vec<FileShelfItem>, UserError> {
    let damaged = match read_stored(path)? {
        Stored::Items(items, bytes) => {
            keep_backup(path, &bytes);
            return Ok(items);
        }
        Stored::Absent => false,
        Stored::Damaged => true,
    };
    let backup = match read_stored(&backup_path(path))? {
        Stored::Items(items, bytes) => Some((items, bytes)),
        Stored::Absent | Stored::Damaged => None,
    };
    let kept = if damaged { Some(set_aside(path).map_err(unreadable)?) } else { None };
    let Some((items, bytes)) = backup else {
        return Ok(Vec::new());
    };
    if let Err(error) = replace_file(path, &bytes) {
        if let Some(Err(problem)) = kept.map(|kept| fs::rename(kept, path)) {
            eprintln!("failed to put {} back: {problem}", path.display());
        }
        return Err(unreadable(format!("{}: {error}", path.display())));
    }
    Ok(items)
}

pub fn parse_items(content: &[u8]) -> Option<Vec<FileShelfItem>> {
    let stored = serde_json::from_slice::<StoredFileShelf>(content).ok()?;
    let items = stored
        .items
        .into_iter()
        .filter_map(|value| serde_json::from_value::<FileShelfItem>(value).ok())
        .filter(|item| !item.id.is_empty() && !item.path.is_empty())
        .collect();
    Some(normalize(items, MAX_MAX_ITEMS))
}

pub fn insert_items(
    existing: Vec<FileShelfItem>,
    added: Vec<FileShelfItem>,
    max_items: usize,
) -> Vec<FileShelfItem> {
    let pinned: HashSet<String> = existing
        .iter()
        .filter(|item| item.pinned)
        .map(|item| path_key(&item.path))
        .collect();
    let added = added.into_iter().map(|mut item| {
        item.pinned = pinned.contains(&path_key(&item.path));
        item
    });
    normalize(added.chain(existing).collect(), max_items)
}

pub fn prune(
    items: Vec<FileShelfItem>,
    options: FileShelfOptions,
    now: i64,
    presence: impl Fn(&str) -> Presence,
) -> Vec<FileShelfItem> {
    let max_age = i64::from(options.max_age_days) * DAY_MILLIS;
    let kept = items
        .into_iter()
        .filter(|item| item.pinned || max_age == 0 || now - item.added_at <= max_age)
        .filter(|item| !options.remove_missing || presence(&item.path) != Presence::Missing)
        .collect();
    normalize(kept, options.max_items)
}

fn normalize(items: Vec<FileShelfItem>, max_items: usize) -> Vec<FileShelfItem> {
    let mut seen = HashSet::new();
    let (pinned, rest): (Vec<_>, Vec<_>) = items
        .into_iter()
        .filter(|item| seen.insert(path_key(&item.path)))
        .partition(|item| item.pinned);
    pinned.into_iter().chain(rest.into_iter().take(max_items)).collect()
}

pub fn path_key(path: &str) -> String {
    path.replace('/', "\\").to_lowercase()
}

pub fn save_items(path: &Path, items: &[FileShelfItem]) -> Result<(), String> {
    let content = serde_json::to_vec_pretty(&StoredFileShelfRef { items })
        .map_err(|error| format!("Failed to encode the file shelf: {error}"))?;
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)
            .map_err(|error| format!("Failed to create {}: {error}", parent.display()))?;
    }
    replace_file_durably(path, &content).map_err(|error| format!("Failed to replace {}: {error}", path.display()))?;
    keep_backup(path, &content);
    Ok(())
}

fn keep_backup(path: &Path, content: &[u8]) {
    let backup = backup_path(path);
    if fs::read(&backup).is_ok_and(|saved| saved == content) {
        return;
    }
    if let Err(error) = replace_file(&backup, content) {
        eprintln!("failed to back up {}: {error}", path.display());
    }
}
