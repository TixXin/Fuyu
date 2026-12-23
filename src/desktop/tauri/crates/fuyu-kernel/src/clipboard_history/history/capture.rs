use std::path::Path;

use super::super::{
    capture::ClipboardCapture,
    current_unix_millis, file_image, privacy,
    secrets::{holds_secret, looks_like_secret, mask},
    store::create_item_id,
    ClipboardFileImage, ClipboardHistoryItem, ClipboardHistoryItemKind, ClipboardSource, SecretHandling,
};
use super::{captured_event, ClipboardHistorySnapshot, HistoryCore, SHORT_DUPLICATE_WINDOW_MS};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Inserted {
    pub id: String,
    pub ocr: Option<(String, String)>,
    pub file_image: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Captured {
    Skipped,
    Stored { inserted: Option<Inserted>, shared: Option<String> },
}

impl HistoryCore {
    pub fn capture(&self, capture: ClipboardCapture, source: Option<ClipboardSource>, private: bool, remote: bool, secrets: SecretHandling) -> Result<Captured, String> {
        let secret = matches!(&capture, ClipboardCapture::Text { text, .. } if looks_like_secret(text));
        if secret && secrets == SecretHandling::Skip {
            return Ok(Captured::Skipped);
        }
        let masked = secret && secrets == SecretHandling::Mask;
        let shared = match &capture {
            ClipboardCapture::Text { text, .. } if !secret && !private && !remote => Some(text.clone()),
            _ => None,
        };
        let inserted = self.insert(capture, source, masked, private)?;
        Ok(Captured::Stored { inserted, shared })
    }

    pub fn insert_capture(&self, capture: ClipboardCapture, source: Option<ClipboardSource>, masked: bool) -> Result<Option<Inserted>, String> {
        self.insert(capture, source, masked, false)
    }

    fn insert(&self, capture: ClipboardCapture, source: Option<ClipboardSource>, masked: bool, private: bool) -> Result<Option<Inserted>, String> {
        let now = current_unix_millis();
        let hash = capture.hash().to_string();
        let mut state = self.lock()?;

        if state.last_capture_hash.as_deref() == Some(hash.as_str()) {
            return Ok(None);
        }
        state.last_capture_hash = Some(hash.clone());

        if let Some(first) = state.items.first() {
            if first.hash == hash && now.saturating_sub(first.copied_at) <= SHORT_DUPLICATE_WINDOW_MS {
                return Ok(None);
            }
        }

        if let Some(index) = state.items.iter().position(|item| item.hash == hash) {
            let mut item = state.items.remove(index);
            item.copied_at = now;
            item.from_sync = false;
            if private {
                item.private = true;
            }
            if let ClipboardCapture::Image { hash, width, height, rgba } = capture {
                let there = |path: &str| Path::new(path).is_file();
                if !item.image.as_ref().is_some_and(|image| there(&image.original_path) && there(&image.thumbnail_path)) {
                    match self.persist_image(&hash, width, height, rgba) {
                        Ok(image) => item.image = Some(image),
                        Err(error) => eprintln!("failed to write the files of a copied image again: {error}"),
                    }
                }
            }
            let id = item.id.clone();
            let ocr = (state.settings.ocr && item.ocr_text.is_none())
                .then(|| file_image::item_image_path(&item).map(|path| (id.clone(), path.to_string())))
                .flatten();
            state.items.insert(0, item);
            self.persist_locked(&state)?;
            drop(state);
            self.emit_changed();
            return Ok(Some(Inserted { id, ocr, file_image: None }));
        }

        let text_limit = state.settings.privacy.max_text_bytes();
        let base = |hash: String, kind, preview| ClipboardHistoryItem {
            id: create_item_id(now, &hash),
            kind,
            hash,
            created_at: now,
            copied_at: now,
            favorite: false,
            note: String::new(),
            preview,
            text: None,
            image: None,
            html: None,
            files: None,
            file_image: None,
            source: source.clone(),
            tags: Vec::new(),
            ocr_text: None,
            masked: false,
            pin_key: None,
            pin_order: None,
            truncated: false,
            edited_at: None,
            private,
            from_sync: false,
            updated_at: None,
            device_id: None,
            missing: false,
        };
        let item = match capture {
            ClipboardCapture::Text { hash, text, preview, html } => {
                let (text, html, truncated) = privacy::cap_text(text, html, text_limit);
                ClipboardHistoryItem {
                    preview: if masked { mask(&text) } else { preview },
                    text: Some(text),
                    html,
                    masked,
                    truncated,
                    ..base(hash, ClipboardHistoryItemKind::Text, String::new())
                }
            }
            ClipboardCapture::Files { hash, paths, preview, pixels } => ClipboardHistoryItem {
                file_image: pixels.and_then(|(width, height, rgba)| file_image::from_pixels(paths.first()?, width, height, rgba)),
                files: Some(paths),
                ..base(hash, ClipboardHistoryItemKind::Files, preview)
            },
            ClipboardCapture::Image { hash, width, height, rgba } => {
                let image = self.persist_image(&hash, width, height, rgba)?;
                ClipboardHistoryItem {
                    image: Some(image),
                    ..base(hash, ClipboardHistoryItemKind::Image, format!("{width} x {height} image"))
                }
            }
        };

        let file_image = file_image::single_image_file(&item).map(|_| item.id.clone());
        let ocr = state
            .settings
            .ocr
            .then(|| file_image::item_image_path(&item).map(|path| (item.id.clone(), path.to_string())))
            .flatten();
        let id = item.id.clone();
        let captured = captured_event(&item);
        state.items.insert(0, item);
        self.enforce_limit_locked(&mut state);
        self.persist_locked(&state)?;
        drop(state);
        self.announce_captured(captured);

        self.emit_changed();
        Ok(Some(Inserted { id, ocr, file_image }))
    }

    pub fn find_item(&self, id: &str) -> Result<ClipboardHistoryItem, String> {
        let state = self.lock()?;
        state.items.iter().find(|item| item.id == id).cloned().ok_or_else(|| "Clipboard history item was not found.".to_string())
    }

    pub fn find_id_by_hash(&self, hash: &str) -> Option<String> {
        let state = self.lock().ok()?;
        state.items.iter().find(|item| item.hash == hash).map(|item| item.id.clone())
    }

    pub fn note_copied(&self, item: &ClipboardHistoryItem) -> Result<ClipboardHistorySnapshot, String> {
        let mut state = self.lock()?;
        state.last_capture_hash = Some(item.hash.clone());
        if let Some(index) = state.items.iter().position(|history_item| history_item.hash == item.hash) {
            let mut moved_item = state.items.remove(index);
            moved_item.copied_at = current_unix_millis();
            moved_item.from_sync = false;
            state.items.insert(0, moved_item);
            self.persist_locked(&state)?;
        }
        let snapshot = state.snapshot();
        drop(state);

        self.emit_changed();
        Ok(snapshot)
    }

    pub fn image_path_for(&self, id: &str) -> Result<String, String> {
        let state = self.lock().map_err(|_| "Clipboard history is unavailable.".to_string())?;
        let item = state.items.iter().find(|item| item.id == id).ok_or_else(|| "That clipboard entry is gone.".to_string())?;
        file_image::item_image_path(item).map(str::to_string).ok_or_else(|| "Not an image entry.".to_string())
    }

    pub fn drag_paths(&self, id: &str) -> Result<Vec<String>, String> {
        let state = self.lock().map_err(|_| "Clipboard history is unavailable.".to_string())?;
        let item = state.items.iter().find(|item| item.id == id).ok_or_else(|| "That clipboard entry is gone.".to_string())?;
        let paths: Vec<String> = match (&item.image, &item.files) {
            (Some(image), _) => vec![image.original_path.clone()],
            (None, Some(files)) => files.iter().filter(|path| std::path::Path::new(path).exists()).cloned().collect(),
            (None, None) => Vec::new(),
        };
        if paths.is_empty() {
            return Err("Only images and files can be dragged out.".to_string());
        }
        Ok(paths)
    }

    fn set_file_images(&self, found: Vec<(String, ClipboardFileImage)>) {
        let Ok(mut state) = self.lock() else {
            return;
        };
        let mut changed = false;
        for (id, image) in found {
            if let Some(item) = state.items.iter_mut().find(|item| item.id == id) {
                item.file_image = Some(image);
                changed = true;
            }
        }
        if changed && self.persist_locked(&state).is_ok() {
            drop(state);
            self.emit_changed();
        }
    }

    pub fn fill_file_images(&self, only: Option<String>) {
        let me = self.me.clone();
        std::thread::spawn(move || {
            let Some(core) = me.upgrade() else {
                return;
            };
            let wanted: Vec<(String, String)> = match core.lock() {
                Ok(state) => state
                    .items
                    .iter()
                    .filter(|item| only.as_ref().is_none_or(|id| *id == item.id))
                    .filter_map(|item| file_image::single_image_file(item).map(|path| (item.id.clone(), path.to_string())))
                    .take(file_image::BACKFILL_LIMIT)
                    .collect(),
                Err(_) => return,
            };
            if wanted.is_empty() {
                return;
            }
            let found: Vec<_> = wanted
                .into_iter()
                .filter_map(|(id, path)| file_image::read(&path).map(|image| (id, image)))
                .collect();
            if !found.is_empty() {
                core.set_file_images(found);
            }
        });
    }

    pub fn set_ocr_text(&self, id: &str, text: String) {
        let Ok(mut state) = self.lock() else {
            return;
        };
        let Some(item) = state.items.iter_mut().find(|item| item.id == id) else {
            return;
        };
        item.masked |= holds_secret(&text);
        item.ocr_text = Some(text);
        if self.persist_locked(&state).is_ok() {
            drop(state);
            self.emit_changed();
        }
    }

    pub fn set_ocr_text_for_image(&self, id: &str, path: &str, text: String) {
        let Ok(mut state) = self.lock() else { return };
        let still_this_image = |item: &&mut ClipboardHistoryItem| item.id == id && item.image.as_ref().is_some_and(|image| image.original_path == path);
        let Some(item) = state.items.iter_mut().find(still_this_image) else { return };
        item.masked |= holds_secret(&text);
        item.ocr_text = Some(text);
        if self.persist_locked(&state).is_ok() {
            drop(state);
            self.emit_changed();
        }
    }

    pub fn mirror_enabled(&self, enabled: bool) {
        {
            let Ok(mut state) = self.lock() else {
                return;
            };
            if state.settings.enabled == enabled {
                return;
            }
            state.settings.enabled = enabled;
            if let Err(error) = self.persist_locked(&state) {
                eprintln!("failed to save the clipboard switch: {error}");
            }
        }
        self.emit_changed();
    }

    pub fn forget_cleared(&self, now: i64) {
        let Ok(mut state) = self.lock() else {
            return;
        };
        let forget = state
            .items
            .first()
            .is_some_and(|item| privacy::should_forget(item, state.last_capture_hash.as_deref(), now));
        if !forget {
            return;
        }
        let item = state.items.remove(0);
        state.last_capture_hash = None;
        state.remove_unused_files([&item]);
        if let Err(error) = self.persist_locked(&state) {
            eprintln!("failed to forget the cleared clipboard entry: {error}");
        }
        drop(state);
        self.emit_changed();
    }

    pub fn expire_secrets(&self, now: i64) {
        let Ok(mut state) = self.lock() else {
            return;
        };
        let minutes = state.settings.privacy.secret_expiry_minutes;
        let cutoff = privacy::retention_cutoff(state.settings.retention_days, now);
        let due = |item: &ClipboardHistoryItem| privacy::secret_expired(item, minutes, now) || privacy::past_retention(item, cutoff);
        if !state.items.iter().any(due) {
            return;
        }
        let (expired, kept): (Vec<_>, Vec<_>) = std::mem::take(&mut state.items).into_iter().partition(|item| due(item));
        state.items = kept;
        state.remove_unused_files(&expired);
        if let Err(error) = self.persist_locked(&state) {
            eprintln!("failed to remove expired secret clipboard entries: {error}");
        }
        drop(state);
        self.emit_changed();
    }
}
