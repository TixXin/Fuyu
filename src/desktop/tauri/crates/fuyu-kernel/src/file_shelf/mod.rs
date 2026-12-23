mod availability;
pub mod convert;
#[cfg(test)]
mod list_file_tests;
mod store;
#[cfg(test)]
mod tests;
pub mod thumbnail;

use serde::{Deserialize, Serialize};
use std::{
    fs,
    path::{Path, PathBuf},
    sync::{
        atomic::{AtomicU64, Ordering},
        Mutex, MutexGuard, PoisonError,
    },
    time::{SystemTime, UNIX_EPOCH},
};

use fuyu_base::user_error::UserError;

pub use availability::{Availability, Presence};
pub use store::{FileShelfOptions, FILE_SHELF_FILE_NAME};
use store::{insert_items, load_items, prune, save_items};
pub use thumbnail::Thumbnails;

pub const MAX_PATHS: usize = 20;

static NEXT_ID: AtomicU64 = AtomicU64::new(0);

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts-rs", derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub struct FileShelfItem {
    pub id: String,
    pub path: String,
    pub name: String,
    #[serde(default)]
    pub is_dir: bool,
    #[serde(default)]
    #[cfg_attr(feature = "ts-rs", ts(type = "number"))]
    pub size: u64,
    #[serde(default)]
    #[cfg_attr(feature = "ts-rs", ts(type = "number"))]
    pub added_at: i64,
    #[serde(default)]
    pub pinned: bool,
}

#[derive(Debug, Clone, Serialize)]
#[cfg_attr(feature = "ts-rs", derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub struct FileShelfEntry {
    #[serde(flatten)]
    pub item: FileShelfItem,
    pub missing: bool,
    pub unreachable: bool,
}

#[derive(Debug, Clone, Serialize)]
#[cfg_attr(feature = "ts-rs", derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub struct FileShelfSnapshot {
    pub items: Vec<FileShelfEntry>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct FileShelfTransformResult {
    pub snapshot: FileShelfSnapshot,
    pub created_path: String,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub left_out: Vec<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum FileShelfActionStatus {
    Ok,
    Missing,
    Unreachable,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct FileShelfActionResult {
    pub status: FileShelfActionStatus,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ResolvedPaths {
    Ready(Vec<String>),
    Missing,
    Unreachable,
}

pub fn classify_action_paths(
    candidates: &[String],
    presence: impl Fn(&str) -> Presence,
) -> ResolvedPaths {
    if candidates.is_empty() {
        return ResolvedPaths::Missing;
    }
    let mut ready = Vec::new();
    let mut saw_unreachable = false;
    for path in candidates {
        match presence(path) {
            Presence::Present => ready.push(path.clone()),
            Presence::Unreachable => saw_unreachable = true,
            Presence::Missing => {}
        }
    }
    if !ready.is_empty() {
        ResolvedPaths::Ready(ready)
    } else if saw_unreachable {
        ResolvedPaths::Unreachable
    } else {
        ResolvedPaths::Missing
    }
}

#[derive(Default)]
struct ShelfItems(Option<Vec<FileShelfItem>>);

impl ShelfItems {
    fn get_mut(&mut self, path: &Path) -> Result<&mut Vec<FileShelfItem>, UserError> {
        let items = match self.0.take() {
            Some(items) => items,
            None => load_items(path)?,
        };
        Ok(self.0.insert(items))
    }
}

pub struct FileShelfService {
    path: PathBuf,
    items: Mutex<ShelfItems>,
    options: Mutex<FileShelfOptions>,
    availability: Availability,
    thumbnails: Thumbnails,
}

impl FileShelfService {
    pub fn new(path: PathBuf) -> Self {
        Self {
            path,
            items: Mutex::new(ShelfItems::default()),
            options: Mutex::new(FileShelfOptions::before_settings()),
            availability: Availability::default(),
            thumbnails: Thumbnails::default(),
        }
    }

    pub fn preload(&self) -> Result<(), UserError> {
        self.items().get_mut(&self.path).map(|_| ())
    }

    pub fn thumbnails(&self) -> &Thumbnails {
        &self.thumbnails
    }

    fn items(&self) -> MutexGuard<'_, ShelfItems> {
        self.items.lock().unwrap_or_else(PoisonError::into_inner)
    }

    pub fn options(&self) -> FileShelfOptions {
        *self.options.lock().unwrap_or_else(PoisonError::into_inner)
    }

    pub fn set_options(&self, options: FileShelfOptions) {
        *self.options.lock().unwrap_or_else(PoisonError::into_inner) = options.normalized();
    }

    pub fn add_paths(&self, paths: &[String]) -> Result<FileShelfSnapshot, UserError> {
        let now = current_unix_millis();
        let added: Vec<FileShelfItem> = paths.iter().filter_map(|path| describe(path, now)).collect();
        let max_items = self.options().max_items;
        self.update(|items| insert_items(items, added, max_items))
    }

    pub fn update(
        &self,
        change: impl FnOnce(Vec<FileShelfItem>) -> Vec<FileShelfItem>,
    ) -> Result<FileShelfSnapshot, UserError> {
        let options = self.options();
        let paths: Vec<String> = self
            .items()
            .get_mut(&self.path)?
            .iter()
            .map(|item| item.path.clone())
            .collect();
        let known = self.availability.check(&paths);
        let presence = |path: &str| {
            known.get(path).copied().unwrap_or_else(|| {
                if Path::new(path).exists() {
                    Presence::Present
                } else {
                    Presence::Missing
                }
            })
        };
        let mut guard = self.items();
        let items = guard.get_mut(&self.path)?;
        let next = prune(change(items.clone()), options, current_unix_millis(), presence);
        if next != *items {
            save_items(&self.path, &next)?;
            *items = next.clone();
        }
        drop(guard);
        Ok(snapshot_of(&next, presence))
    }

    pub fn path_of(&self, id: &str) -> Result<String, UserError> {
        self.items()
            .get_mut(&self.path)?
            .iter()
            .find(|item| item.id == id)
            .map(|item| item.path.clone())
            .ok_or_else(|| UserError::from("This item is no longer on the shelf."))
    }

    fn picked_items(&self, ids: &[String]) -> Result<Vec<FileShelfItem>, UserError> {
        let mut guard = self.items();
        Ok(guard.get_mut(&self.path)?.iter().filter(|item| ids.contains(&item.id)).cloned().collect())
    }

    pub fn picked_paths(&self, ids: &[String]) -> Result<Vec<PathBuf>, UserError> {
        Ok(self.picked_items(ids)?.into_iter().map(|item| PathBuf::from(item.path)).collect())
    }

    pub fn existing_items(&self, ids: &[String]) -> Result<Vec<FileShelfItem>, UserError> {
        let existing: Vec<FileShelfItem> = self
            .picked_items(ids)?
            .into_iter()
            .filter(|item| Path::new(&item.path).exists())
            .collect();
        if existing.is_empty() {
            return Err("These files no longer exist.".into());
        }
        Ok(existing)
    }

    pub fn existing_paths(&self, ids: &[String]) -> Result<Vec<String>, UserError> {
        Ok(self.existing_items(ids)?.into_iter().map(|item| item.path).collect())
    }

    pub fn finish_drag(&self, dragged: &[FileShelfItem], remove: bool) -> Result<FileShelfSnapshot, UserError> {
        self.update(|mut items| {
            if remove {
                items.retain(|item| !dragged.iter().any(|gone| gone.id == item.id));
            }
            items
        })
    }

    pub fn resolve_paths_for_action(&self, ids: &[String]) -> Result<ResolvedPaths, UserError> {
        let candidates: Vec<String> = self
            .items()
            .get_mut(&self.path)?
            .iter()
            .filter(|item| ids.contains(&item.id))
            .map(|item| item.path.clone())
            .collect();
        if candidates.is_empty() {
            return Ok(ResolvedPaths::Missing);
        }
        let known = self.availability.check(&candidates);
        Ok(classify_action_paths(&candidates, |path| {
            known.get(path).copied().unwrap_or_else(|| {
                if Path::new(path).exists() {
                    Presence::Present
                } else {
                    Presence::Missing
                }
            })
        }))
    }
}

pub fn snapshot_of(items: &[FileShelfItem], presence: impl Fn(&str) -> Presence) -> FileShelfSnapshot {
    FileShelfSnapshot {
        items: items
            .iter()
            .map(|item| {
                let presence = presence(&item.path);
                FileShelfEntry {
                    missing: presence == Presence::Missing,
                    unreachable: presence == Presence::Unreachable,
                    item: item.clone(),
                }
            })
            .collect(),
    }
}

pub fn current_unix_millis() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|duration| duration.as_millis() as i64)
        .unwrap_or_default()
}

fn describe(path: &str, now: i64) -> Option<FileShelfItem> {
    let file_path = Path::new(path);
    if !file_path.is_absolute() {
        return None;
    }
    let metadata = fs::metadata(file_path).ok()?;
    let name = file_path
        .file_name()
        .map(|name| name.to_string_lossy().into_owned())
        .unwrap_or_else(|| path.to_string());
    let id = NEXT_ID.fetch_add(1, Ordering::Relaxed);
    Some(FileShelfItem {
        id: format!("{now:x}-{id:x}"),
        path: path.to_string(),
        name,
        is_dir: metadata.is_dir(),
        size: if metadata.is_dir() { 0 } else { metadata.len() },
        added_at: now,
        pinned: false,
    })
}

pub fn validate_drag_paths(paths: &[String]) -> Result<Vec<String>, String> {
    if !(1..=MAX_PATHS).contains(&paths.len()) {
        return Err(format!("paths must hold 1-{MAX_PATHS} paths"));
    }
    let valid: Vec<String> = paths
        .iter()
        .filter(|path| {
            let p = Path::new(path.as_str());
            p.is_absolute() && p.exists()
        })
        .cloned()
        .collect();
    if valid.is_empty() {
        return Err("These files no longer exist.".to_string());
    }
    Ok(valid)
}
