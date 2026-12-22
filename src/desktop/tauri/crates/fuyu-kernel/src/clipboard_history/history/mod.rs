use std::{
    collections::HashSet,
    fs,
    path::{Path, PathBuf},
    sync::{atomic::AtomicU64, Arc, Mutex, MutexGuard, OnceLock, Weak},
    time::{Duration, SystemTime},
};

use image::RgbaImage;
use serde_json::Value;

use super::{
    current_unix_millis,
    edit::Edit,
    persist::HistoryWriter,
    store::{self, encode_png, make_thumbnail, PersistedClipboardHistory, MAX_IMAGE_PNG_BYTES},
    ClipboardHistoryImage, ClipboardHistoryItem,
};
use crate::{events::Target, runtime::KernelEnv};

mod announce;
mod capture;
mod changes;
mod recent;
mod snapshot;
mod sync;
mod transfer;

pub use announce::{captured_event, changed_event, ClipboardCaptured, ClipboardChanged, CAPTURED_HOST_EVENT, CHANGED_HOST_EVENT};
pub use capture::{Captured, Inserted};
pub use recent::{ClipboardRecent, ClipboardRecentItem};
pub use snapshot::{ClipboardHistorySnapshot, HistoryState};
pub use sync::SyncFavorites;

pub const HISTORY_CHANGED_EVENT: &str = "clipboard-history-changed";
pub const SHORT_DUPLICATE_WINDOW_MS: i64 = 2_000;
const UNDO_DELETE_WINDOW: Duration = Duration::from_secs(10);
const SWEEP_GRACE: Duration = Duration::from_secs(2);

const DAY_MS: i64 = 24 * 60 * 60 * 1000;

pub trait HistoryHost: Send + Sync {
    fn watching_changes(&self) -> bool;
}

pub struct HistoryCore {
    me: Weak<HistoryCore>,
    env: KernelEnv,
    host: Arc<dyn HistoryHost>,
    history_path: PathBuf,
    image_dir: PathBuf,
    started_at: SystemTime,
    loaded: OnceLock<bool>,
    writer: HistoryWriter,
    state: Mutex<HistoryState>,
    last_edit: Mutex<Option<Edit>>,
    delete_generation: AtomicU64,
}

pub fn is_expired(copied_at: i64, cutoff: i64) -> bool {
    copied_at < cutoff
}

pub fn remove_unreferenced_images(dir: &Path, kept: &HashSet<String>, before: SystemTime) {
    let Ok(entries) = fs::read_dir(dir) else { return };
    for entry in entries.flatten() {
        let path = entry.path();
        let unreferenced_png = path.extension().is_some_and(|ext| ext.eq_ignore_ascii_case("png"))
            && !path.file_name().is_some_and(|file| kept.contains(&file.to_string_lossy().to_lowercase()));
        let older_than_start = entry
            .metadata()
            .ok()
            .and_then(|meta| meta.modified().ok())
            .is_some_and(|modified| modified < before);
        if unreferenced_png && older_than_start {
            let _ = fs::remove_file(path);
        }
    }
}

impl HistoryCore {
    pub fn new(env: KernelEnv, host: Arc<dyn HistoryHost>, history_path: PathBuf, image_dir: PathBuf, debounce: Duration) -> Arc<Self> {
        let started_at = SystemTime::now().checked_sub(SWEEP_GRACE).unwrap_or_else(SystemTime::now);
        Arc::new_cyclic(|me| Self {
            me: me.clone(),
            env,
            host,
            writer: HistoryWriter::new(history_path.clone(), debounce),
            history_path,
            image_dir,
            started_at,
            loaded: OnceLock::new(),
            state: Mutex::new(HistoryState::default()),
            last_edit: Mutex::new(None),
            delete_generation: AtomicU64::new(0),
        })
    }

    pub fn image_dir(&self) -> &Path {
        &self.image_dir
    }

    pub fn ensure_loaded(&self) -> bool {
        *self.loaded.get_or_init(|| {
            let opened = store::open::open_history(&self.history_path, current_unix_millis());
            self.writer.use_sink(opened.sink);
            let persisted = opened.history;
            let stored_enabled = persisted.settings.enabled;
            let referenced = store::referenced_image_names(&persisted.items);
            if !referenced.is_empty() {
                let dir = self.image_dir.clone();
                let before = self.started_at;
                let _ = std::thread::Builder::new()
                    .name("clipboard-image-sweep".into())
                    .spawn(move || remove_unreferenced_images(&dir, &referenced, before));
            }
            if let Ok(mut state) = self.state.lock() {
                state.settings = persisted.settings.normalized();
                state.items = persisted.items;
                state.snippets = persisted.snippets;
                state.snippet_tombstones = persisted.snippet_tombstones;
                state.favorite_tombstones = persisted.favorite_tombstones;
                state.storage_notice = persisted.storage_notice;
            }
            stored_enabled
        })
    }

    pub fn is_loaded(&self) -> bool {
        self.loaded.get().is_some()
    }

    fn lock(&self) -> Result<MutexGuard<'_, HistoryState>, String> {
        let _ = self.ensure_loaded();
        self.state.lock().map_err(|error| error.to_string())
    }

    pub fn read<R>(&self, read: impl FnOnce(&HistoryState) -> R) -> Result<R, String> {
        Ok(read(&*self.lock()?))
    }

    pub fn snapshot(&self) -> Result<ClipboardHistorySnapshot, String> {
        Ok(self.lock()?.snapshot())
    }

    pub fn recent(&self) -> Result<ClipboardRecent, String> {
        Ok(self.lock()?.recent())
    }

    pub fn flush(&self) -> Result<(), String> {
        self.writer.flush()
    }

    pub fn checkpoint(&self) -> Result<(), String> {
        self.writer.checkpoint()
    }

    pub fn shutdown(&self) {
        self.writer.shutdown();
    }

    pub fn emit_changed(&self) {
        self.env.events.send(Target::Everywhere, HISTORY_CHANGED_EVENT, Value::Null);
        if !self.host.watching_changes() {
            return;
        }
        let event = match self.state.try_lock() {
            Ok(guard) => changed_event(Some(&guard)),
            Err(_) => changed_event(None),
        };
        if let Ok(data) = serde_json::to_value(event) {
            self.env.events.send(Target::PluginHost, CHANGED_HOST_EVENT, data);
        }
    }

    fn announce_captured(&self, event: Option<ClipboardCaptured>) {
        if let Some(data) = event.and_then(|event| serde_json::to_value(event).ok()) {
            self.env.events.send(Target::PluginHost, CAPTURED_HOST_EVENT, data);
        }
    }

    fn sync_changed(&self) {
        self.env.hooks.notify_sync_change();
    }

    fn persist_locked(&self, state: &HistoryState) -> Result<(), String> {
        let mut items = state.items.clone();
        store::strip_disk_backed_thumbnails(&mut items);
        let history = PersistedClipboardHistory {
            version: store::HISTORY_VERSION,
            settings: state.settings.clone(),
            items,
            snippets: state.snippets.clone(),
            snippet_tombstones: state.snippet_tombstones.clone(),
            favorite_tombstones: state.favorite_tombstones.clone(),
            storage_notice: state.storage_notice.clone(),
        };
        self.writer.schedule(history)
    }

    fn enforce_limit_locked(&self, state: &mut HistoryState) {
        let days = state.settings.retention_days;
        if days > 0 {
            let cutoff = current_unix_millis().saturating_sub(i64::from(days) * DAY_MS);
            let (kept, expired): (Vec<_>, Vec<_>) = std::mem::take(&mut state.items)
                .into_iter()
                .partition(|item| item.favorite || !is_expired(item.copied_at, cutoff));
            for item in &expired {
                remove_item_files(item);
            }
            state.items = kept;
        }
        while state.items.len() > state.settings.max_items {
            let removal_index = state
                .items
                .iter()
                .rposition(|item| !item.favorite)
                .or_else(|| state.items.len().checked_sub(1));
            let Some(removal_index) = removal_index else {
                break;
            };

            let item = state.items.remove(removal_index);
            remove_item_files(&item);
        }
    }

    pub fn persist_image(&self, hash: &str, width: usize, height: usize, rgba: Vec<u8>) -> Result<ClipboardHistoryImage, String> {
        let rgba_image = RgbaImage::from_raw(width as u32, height as u32, rgba)
            .ok_or_else(|| "Clipboard image data is invalid.".to_string())?;
        let original_bytes = encode_png(&rgba_image)?;

        if original_bytes.len() > MAX_IMAGE_PNG_BYTES {
            return Err("Clipboard image is larger than the history limit.".to_string());
        }

        let thumbnail = make_thumbnail(&rgba_image);
        let thumbnail_bytes = encode_png(&thumbnail)?;
        let safe_hash = hash.chars().take(24).collect::<String>();
        let original_path = self.image_dir.join(format!("{safe_hash}.png"));
        let thumbnail_path = self.image_dir.join(format!("{safe_hash}-thumb.png"));

        fs::write(&original_path, &original_bytes)
            .map_err(|error| format!("Failed to write clipboard image: {error}"))?;
        fs::write(&thumbnail_path, &thumbnail_bytes)
            .map_err(|error| format!("Failed to write clipboard image thumbnail: {error}"))?;

        Ok(ClipboardHistoryImage {
            width,
            height,
            byte_size: original_bytes.len() as u64,
            original_path: original_path.to_string_lossy().to_string(),
            thumbnail_path: thumbnail_path.to_string_lossy().to_string(),
            thumbnail_data_url: None,
        })
    }
}

fn remove_item_files(item: &ClipboardHistoryItem) {
    if let Some(image) = &item.image {
        let _ = fs::remove_file(&image.original_path);
        let _ = fs::remove_file(&image.thumbnail_path);
    }
}

#[cfg(test)]
mod core_tests;

#[cfg(test)]
mod tests {
    use super::{is_expired, remove_unreferenced_images};
    use crate::clipboard_history::ClipboardHistoryItem;
    use std::{
        fs,
        time::{Duration, SystemTime},
    };

    #[test]
    fn entries_expire_after_the_retention_cutoff() {
        assert!(is_expired(999, 1000));
        assert!(!is_expired(1000, 1000));
    }

    #[test]
    fn only_images_no_entry_refers_to_and_older_than_cutoff_are_swept() {
        let dir = std::env::temp_dir().join(format!("fuyu-clip-sweep-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).expect("dir");
        let cutoff = SystemTime::now() - Duration::from_secs(10);
        let prior = cutoff - Duration::from_secs(30);
        for name in ["kept.png", "kept-thumb.png", "orphan.png", "notes.txt"] {
            let path = dir.join(name);
            fs::write(&path, b"x").expect("file");
            fs::OpenOptions::new().write(true).open(&path).expect("open").set_modified(prior).expect("mtime");
        }
        fs::write(dir.join("fresh.png"), b"x").expect("fresh file");
        let old = |name: &str| std::path::Path::new("old").join(name).to_string_lossy().into_owned();
        let item: ClipboardHistoryItem = serde_json::from_value(serde_json::json!({
            "id": "a", "kind": "image", "hash": "a", "createdAt": 0, "copiedAt": 0, "preview": "p", "text": null,
            "image": { "width": 1, "height": 1, "byteSize": 1, "originalPath": old("Kept.png"), "thumbnailPath": old("kept-thumb.png") }
        }))
        .expect("item");
        let kept = crate::clipboard_history::store::referenced_image_names(&[item]);
        remove_unreferenced_images(&dir, &kept, cutoff);
        let mut left: Vec<String> = fs::read_dir(&dir).expect("read").flatten().map(|entry| entry.file_name().to_string_lossy().into_owned()).collect();
        left.sort();
        let _ = fs::remove_dir_all(&dir);
        assert_eq!(left, ["fresh.png", "kept-thumb.png", "kept.png", "notes.txt"]);
    }
}
