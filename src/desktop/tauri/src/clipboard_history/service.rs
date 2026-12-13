use image::RgbaImage;
use std::{collections::HashSet, fs, path::Path, time::Duration};
use tauri::Emitter;

use super::clipboard_io::{
    quoted_path, read_clipboard_capture, write_clipboard_file, write_clipboard_files,
    write_clipboard_html, write_clipboard_image, write_clipboard_text, CaptureKinds,
    ClipboardCapture,
};
use super::secrets::{looks_like_secret, mask};
use super::hotkey::{request_hotkey_refresh, HOTKEY_EVENT};
use super::store::{
    create_item_id, encode_png, make_thumbnail, PersistedClipboardHistory, MAX_IMAGE_PNG_BYTES,
};
use super::{
    current_unix_millis, ClipboardFileImage, ClipboardHistoryImage, ClipboardHistoryItem, ClipboardSource, SecretHandling,
    ClipboardHistoryItemKind, ClipboardHistoryService, CopyAs, ClipboardHistorySettings,
    ClipboardHistorySnapshot, ClipboardHistoryState, HISTORY_CHANGED_EVENT,
    SHORT_DUPLICATE_WINDOW_MS,
};

const DAY_MS: i64 = 24 * 60 * 60 * 1000;

pub(super) fn is_expired(copied_at: i64, cutoff: i64) -> bool {
    copied_at < cutoff
}

const TEXT_FILE_KEEP: Duration = Duration::from_secs(60 * 60);

pub(super) fn remove_files_older_than(dir: &Path, age: Duration) {
    let Ok(entries) = fs::read_dir(dir) else { return };
    for entry in entries.flatten() {
        let old = entry.metadata().ok().filter(|meta| meta.is_file()).and_then(|meta| meta.modified().ok()).and_then(|time| time.elapsed().ok()).is_some_and(|elapsed| elapsed > age);
        if old {
            let _ = fs::remove_file(entry.path());
        }
    }
}

pub(super) fn remove_unreferenced_images(dir: &Path, kept: &HashSet<String>) {
    let Ok(entries) = fs::read_dir(dir) else { return };
    for entry in entries.flatten() {
        let path = entry.path();
        if path.extension().is_some_and(|ext| ext.eq_ignore_ascii_case("png")) && !path.file_name().is_some_and(|file| kept.contains(&file.to_string_lossy().to_lowercase())) {
            let _ = fs::remove_file(path);
        }
    }
}

const PATH_CAPTURE_PAUSE: Duration = Duration::from_millis(800);



impl ClipboardHistoryService {
    pub(super) fn ensure_loaded(&self) -> bool {
        *self.loaded.get_or_init(|| {
            let opened = super::store::open::open_history(&self.history_path, current_unix_millis());
            self.writer.use_sink(opened.sink);
            let persisted = opened.history;
            let stored_enabled = persisted.settings.enabled;
            let referenced = super::store::referenced_image_names(&persisted.items);
            if !referenced.is_empty() {
                let dir = self.image_dir.clone();
                let _ = std::thread::Builder::new()
                    .name("clipboard-image-sweep".into())
                    .spawn(move || remove_unreferenced_images(&dir, &referenced));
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

    pub(super) fn snapshot(&self) -> Result<ClipboardHistorySnapshot, String> {
        let state = self.state.lock().map_err(|error| error.to_string())?;
        Ok(Self::snapshot_locked(&state))
    }

    pub(super) fn set_settings(
        &self,
        settings: ClipboardHistorySettings,
    ) -> Result<ClipboardHistorySnapshot, String> {
        let mut state = self.state.lock().map_err(|error| error.to_string())?;
        let windows_before = state.settings.windows;
        state.settings = settings.normalized();
        self.enforce_limit_locked(&mut state);
        self.persist_locked(&state)?;
        let snapshot = Self::snapshot_locked(&state);
        let windows_after = state.settings.windows;
        drop(state);
        super::background::follow_prewarm(&self.app, windows_before, windows_after);

        self.emit_changed();
        request_hotkey_refresh();
        Ok(snapshot)
    }

    pub(super) fn copy_item(&self, id: &str) -> Result<ClipboardHistorySnapshot, String> {
        self.copy_item_as(id, CopyAs::Original)
    }

    pub(super) fn copy_item_as(&self, id: &str, copy_as: CopyAs) -> Result<ClipboardHistorySnapshot, String> {
        let item = {
            let state = self.state.lock().map_err(|error| error.to_string())?;
            state
                .items
                .iter()
                .find(|item| item.id == id)
                .cloned()
                .ok_or_else(|| "Clipboard history item was not found.".to_string())?
        };

        match (item.kind, copy_as) {
            (ClipboardHistoryItemKind::Text, copy_as) => {
                let text = item
                    .text
                    .clone()
                    .ok_or_else(|| "Clipboard text item has no text.".to_string())?;
                match (&item.html, copy_as) {
                    (_, CopyAs::TextFile) => write_clipboard_file(&self.write_text_file(&text)?)?,
                    (Some(html), CopyAs::Original) => write_clipboard_html(html, &text)?,
                    _ => write_clipboard_text(&text)?,
                }
            }
            (ClipboardHistoryItemKind::Image | ClipboardHistoryItemKind::Files, CopyAs::Text) => {
                let text = item.ocr_text.clone().ok_or_else(|| "No text was read in this image.".to_string())?;
                write_clipboard_text(&text)?;
            }
            (ClipboardHistoryItemKind::Files, copy_as) => {
                let files = item.files.clone().unwrap_or_default();
                let by_path = copy_as == CopyAs::Plain || copy_as == CopyAs::Path;
                if !by_path && !files.is_empty() && files.iter().all(|path| !Path::new(path).exists()) {
                    return Err("The file for this entry is no longer there.".to_string());
                }
                if by_path {
                    super::suspend_clipboard_capture(PATH_CAPTURE_PAUSE);
                    let quoted: Vec<String> = files.iter().map(|path| quoted_path(Path::new(path))).collect();
                    write_clipboard_text(&quoted.join(" "))?;
                } else if let Some(rgba) = cfg!(windows).then(|| super::file_image::pixels(&files)).flatten() {
                    write_clipboard_image(rgba.width() as usize, rgba.height() as usize, &rgba)?;
                    write_clipboard_file(Path::new(&files[0]))?;
                } else {
                    write_clipboard_files(&files)?;
                }
            }
            (ClipboardHistoryItemKind::Image, copy_as) => {
                let image = item
                    .image
                    .as_ref()
                    .ok_or_else(|| "Clipboard image item has no image.".to_string())?;
                if copy_as == CopyAs::Path || copy_as == CopyAs::Plain {
                    super::suspend_clipboard_capture(PATH_CAPTURE_PAUSE);
                    write_clipboard_text(&quoted_path(Path::new(&image.original_path)))?;
                } else {
                    let rgba = image::open(&image.original_path)
                        .map_err(|error| format!("Failed to load clipboard image: {error}"))?
                        .to_rgba8();
                    write_clipboard_image(rgba.width() as usize, rgba.height() as usize, &rgba)?;
                    if copy_as == CopyAs::File {
                        write_clipboard_file(Path::new(&image.original_path))?;
                    }
                }
            }
        }

        let mut state = self.state.lock().map_err(|error| error.to_string())?;
        state.last_capture_hash = Some(item.hash.clone());
        if let Some(index) = state
            .items
            .iter()
            .position(|history_item| history_item.hash == item.hash)
        {
            let mut moved_item = state.items.remove(index);
            moved_item.copied_at = current_unix_millis();
            moved_item.from_sync = false;
            state.items.insert(0, moved_item);
            self.persist_locked(&state)?;
        }
        let snapshot = Self::snapshot_locked(&state);
        drop(state);

        self.emit_changed();
        Ok(snapshot)
    }

    pub(super) fn toggle_favorite(&self, id: &str) -> Result<ClipboardHistorySnapshot, String> {
        let mut state = self.state.lock().map_err(|error| error.to_string())?;
        let state_ref = &mut *state;
        let item = state_ref
            .items
            .iter_mut()
            .find(|item| item.id == id)
            .ok_or_else(|| "Clipboard history item was not found.".to_string())?;
        item.favorite = !item.favorite;
        let sync_changed = crate::sync::clock::with(|clock, wall| {
            super::favorites_sync::on_favorite_toggled(item, &mut state_ref.favorite_tombstones, clock, wall)
        });
        self.persist_locked(&state)?;
        let snapshot = Self::snapshot_locked(&state);
        drop(state);

        self.emit_changed();
        if sync_changed {
            crate::sync::notify_local_change();
        }
        Ok(snapshot)
    }

    pub(super) fn set_note(
        &self,
        id: &str,
        note: &str,
    ) -> Result<ClipboardHistorySnapshot, String> {
        let mut state = self.state.lock().map_err(|error| error.to_string())?;
        let item = state
            .items
            .iter_mut()
            .find(|item| item.id == id)
            .ok_or_else(|| "Clipboard history item was not found.".to_string())?;
        let (old_note, old_tags) = (item.note.clone(), item.tags.clone());
        let (note, tags) = super::split_note_tags(note);
        item.note = note;
        item.tags = tags;
        let sync_changed = crate::sync::clock::with(|clock, wall| {
            super::favorites_sync::on_note_changed(item, &old_note, &old_tags, clock, wall)
        });
        self.persist_locked(&state)?;
        let snapshot = Self::snapshot_locked(&state);
        drop(state);

        self.emit_changed();
        if sync_changed {
            crate::sync::notify_local_change();
        }
        Ok(snapshot)
    }

    pub(super) fn clear(&self) -> Result<ClipboardHistorySnapshot, String> {
        let mut state = self.state.lock().map_err(|error| error.to_string())?;
        for item in state.items.iter().filter(|item| !item.favorite) {
            self.remove_item_files(item);
        }
        state.items.retain(|item| item.favorite);
        self.persist_locked(&state)?;
        let snapshot = Self::snapshot_locked(&state);
        drop(state);
        self.flush_persisted()?;

        self.emit_changed();
        Ok(snapshot)
    }

    fn write_text_file(&self, text: &str) -> Result<std::path::PathBuf, String> {
        let dir = self.image_dir.with_file_name("clipboard-text");
        fs::create_dir_all(&dir).map_err(|error| format!("Failed to create the text file folder: {error}"))?;
        remove_files_older_than(&dir, TEXT_FILE_KEEP);
        let path = dir.join(format!("{}.txt", text_file_stem(text)));
        fs::write(&path, text).map_err(|error| format!("Failed to write the text file: {error}"))?;
        Ok(path)
    }

    pub(super) fn capture_current_clipboard(&self) {
        if super::clipboard_capture_suspended() {
            return;
        }
        if super::capture_pause::skips_capture(current_unix_millis()) {
            return;
        }

        let settings = match self.state.lock() {
            Ok(state) => state.settings.clone(),
            Err(error) => {
                eprintln!("failed to lock clipboard history state: {error}");
                return;
            }
        };

        if !settings.enabled {
            return;
        }
        let private_capture = super::system::is_marked_private();
        if settings.skip_sensitive && private_capture {
            return;
        }
        if settings.privacy.forget_cleared() && super::system::is_empty() {
            self.forget_if_cleared();
            return;
        }

        let remote = super::system::is_remote();
        if remote && !settings.privacy.record_remote() {
            return;
        }
        let source = if remote { Some(super::privacy::other_device_source()) } else { source_app() };
        if source.as_ref().is_some_and(|source| is_excluded(&settings.excluded_apps, &source.path)) {
            return;
        }

        let kinds = CaptureKinds { images: settings.capture_images, files: settings.capture_files, html: settings.capture_html, text_limit: settings.privacy.max_text_bytes() };
        let capture = match read_clipboard_capture(kinds) {
            Ok(Some(capture)) => capture,
            Ok(None) => return,
            Err(error) => {
                eprintln!("failed to read clipboard: {error}");
                return;
            }
        };

        let secret = matches!(&capture, ClipboardCapture::Text { text, .. } if looks_like_secret(text));
        if secret && settings.secrets == SecretHandling::Skip {
            return;
        }
        let masked = secret && settings.secrets == SecretHandling::Mask;
        let shared = match &capture {
            ClipboardCapture::Text { text, .. } if !secret && !private_capture && !remote => Some(text.clone()),
            _ => None,
        };

        if let Err(error) = self.insert_capture_inner(capture, source, masked, private_capture) {
            eprintln!("failed to store clipboard history item: {error}");
        } else if let Some(text) = shared {
            crate::sync::lan::clip::offer(&text);
        }
    }

    pub(super) fn insert_capture(&self, capture: ClipboardCapture, source: Option<ClipboardSource>, masked: bool) -> Result<(), String> {
        self.insert_capture_inner(capture, source, masked, false)
    }

    fn insert_capture_inner(&self, capture: ClipboardCapture, source: Option<ClipboardSource>, masked: bool, private: bool) -> Result<(), String> {
        let now = current_unix_millis();
        let hash = capture.hash().to_string();
        let mut state = self.state.lock().map_err(|error| error.to_string())?;

        if state.last_capture_hash.as_deref() == Some(hash.as_str()) {
            return Ok(());
        }
        state.last_capture_hash = Some(hash.clone());

        if let Some(first) = state.items.first() {
            if first.hash == hash
                && now.saturating_sub(first.copied_at) <= SHORT_DUPLICATE_WINDOW_MS
            {
                return Ok(());
            }
        }

        if let Some(index) = state.items.iter().position(|item| item.hash == hash) {
            let mut item = state.items.remove(index);
            item.copied_at = now;
            item.from_sync = false;
            if private {
                item.private = true;
            }
            let id = item.id.clone();
            let ocr_job = (state.settings.ocr && item.ocr_text.is_none())
                .then(|| super::file_image::item_image_path(&item).map(|path| (id.clone(), path.to_string())))
                .flatten();
            state.items.insert(0, item);
            self.persist_locked(&state)?;
            drop(state);
            self.emit_changed();
            super::copy_notice::notify_captured(&id);
            if let Some((id, path)) = ocr_job {
                spawn_ocr_job(id, path);
            }
            return Ok(());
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
                let (text, html, truncated) = super::privacy::cap_text(text, html, text_limit);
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
                file_image: pixels.and_then(|(width, height, rgba)| super::file_image::from_pixels(paths.first()?, width, height, rgba)),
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

        let file_image_job = super::file_image::single_image_file(&item).map(|_| item.id.clone());
        let ocr_job = state
            .settings
            .ocr
            .then(|| super::file_image::item_image_path(&item).map(|path| (item.id.clone(), path.to_string())))
            .flatten();
        let id = item.id.clone();
        let captured = super::host::captured_event(&item);
        state.items.insert(0, item);
        self.enforce_limit_locked(&mut state);
        self.persist_locked(&state)?;
        drop(state);
        super::host::announce_captured(captured);

        self.emit_changed();
        super::copy_notice::notify_captured(&id);
        if file_image_job.is_some() {
            fill_file_images(file_image_job);
        }
        if let Some((id, path)) = ocr_job {
            spawn_ocr_job(id, path);
        }
        Ok(())
    }

    pub(super) fn image_path_for(&self, id: &str) -> Result<String, String> {
        let state = self.state.lock().map_err(|_| "Clipboard history is unavailable.".to_string())?;
        let item = state
            .items
            .iter()
            .find(|item| item.id == id)
            .ok_or_else(|| "That clipboard entry is gone.".to_string())?;
        super::file_image::item_image_path(item)
            .map(str::to_string)
            .ok_or_else(|| "Not an image entry.".to_string())
    }

    pub(super) fn drag_paths(&self, id: &str) -> Result<Vec<String>, String> {
        let state = self.state.lock().map_err(|_| "Clipboard history is unavailable.".to_string())?;
        let item = state.items.iter().find(|item| item.id == id).ok_or_else(|| "That clipboard entry is gone.".to_string())?;
        let paths: Vec<String> = match (&item.image, &item.files) {
            (Some(image), _) => vec![image.original_path.clone()],
            (None, Some(files)) => files.iter().filter(|path| Path::new(path).exists()).cloned().collect(),
            (None, None) => Vec::new(),
        };
        if paths.is_empty() {
            return Err("Only images and files can be dragged out.".to_string());
        }
        Ok(paths)
    }

    fn set_file_images(&self, found: Vec<(String, ClipboardFileImage)>) {
        let Ok(mut state) = self.state.lock() else {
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

    pub(super) fn set_ocr_text(&self, id: &str, text: String) {
        let Ok(mut state) = self.state.lock() else {
            return;
        };
        let Some(item) = state.items.iter_mut().find(|item| item.id == id) else {
            return;
        };
        item.ocr_text = Some(text);
        if self.persist_locked(&state).is_ok() {
            drop(state);
            self.emit_changed();
        }
    }

    pub(super) fn persist_image(
        &self,
        hash: &str,
        width: usize,
        height: usize,
        rgba: Vec<u8>,
    ) -> Result<ClipboardHistoryImage, String> {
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

    pub(super) fn enforce_limit_locked(&self, state: &mut ClipboardHistoryState) {
        let days = state.settings.retention_days;
        if days > 0 {
            let cutoff = current_unix_millis().saturating_sub(i64::from(days) * DAY_MS);
            let (kept, expired): (Vec<_>, Vec<_>) = std::mem::take(&mut state.items)
                .into_iter()
                .partition(|item| item.favorite || !is_expired(item.copied_at, cutoff));
            for item in &expired {
                self.remove_item_files(item);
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
            self.remove_item_files(&item);
        }
    }

    pub(super) fn persist_locked(&self, state: &ClipboardHistoryState) -> Result<(), String> {
        let mut items = state.items.clone();
        super::store::strip_disk_backed_thumbnails(&mut items);
        let history = PersistedClipboardHistory {
            version: super::store::HISTORY_VERSION,
            settings: state.settings.clone(),
            items,
            snippets: state.snippets.clone(),
            snippet_tombstones: state.snippet_tombstones.clone(),
            favorite_tombstones: state.favorite_tombstones.clone(),
            storage_notice: state.storage_notice.clone(),
        };
        self.writer.schedule(history)
    }

    pub(super) fn flush_persisted(&self) -> Result<(), String> {
        self.writer.flush()
    }

    pub(super) fn checkpoint_persisted(&self) -> Result<(), String> {
        self.writer.checkpoint()
    }

    pub(super) fn dismiss_storage_notice(&self) -> Result<ClipboardHistorySnapshot, String> {
        let mut state = self.state.lock().map_err(|error| error.to_string())?;
        if state.storage_notice.take().is_some() {
            self.persist_locked(&state)?;
        }
        let snapshot = Self::snapshot_locked(&state);
        drop(state);
        self.emit_changed();
        Ok(snapshot)
    }

    pub(super) fn remove_item_files(&self, item: &ClipboardHistoryItem) {
        if let Some(image) = &item.image {
            let _ = fs::remove_file(&image.original_path);
            let _ = fs::remove_file(&image.thumbnail_path);
        }
    }

    pub(super) fn snapshot_locked(state: &ClipboardHistoryState) -> ClipboardHistorySnapshot {
        ClipboardHistorySnapshot {
            settings: state.settings.clone(),
            items: state.items.iter().map(super::store::item_with_protocol_thumbnail).collect(),
            snippets: state.snippets.clone(),
            capture: super::capture_pause::status(current_unix_millis()),
            storage_notice: state.storage_notice.clone(),
        }
    }

    pub(super) fn emit_changed(&self) {
        let _ = self.app.emit(HISTORY_CHANGED_EVENT, ());
        super::host::announce_changed_from_state(&self.state);
    }

    pub(super) fn emit_shortcut(&self) {
        let settings = self.state.lock().map(|state| state.settings.clone()).ok();
        if let Some(settings) = settings.filter(|settings| settings.open_in == super::OpenIn::Window) {
            if let Err(error) = super::popup::toggle(&self.app, &settings) {
                eprintln!("failed to open the clipboard window: {error}");
            }
            return;
        }
        let _ = crate::island::entry::open(&self.app, crate::island::entry::Reveal::Shortcut, HOTKEY_EVENT, ());
    }
}


fn spawn_ocr_job(id: String, path: String) {
    std::thread::spawn(move || {
        if let Some(text) = read_image_text(&path) {
            if let Ok(service) = super::service() {
                service.set_ocr_text(&id, text);
            }
        }
    });
}

fn load_ocr_image(path: &str) -> Result<(image::RgbaImage, f32, f32), String> {
    const OCR_MAX_SIDE: u32 = 4000;
    let image = image::open(path).map_err(|error| format!("Failed to load the image: {error}"))?;
    let (orig_w, orig_h) = (image.width().max(1), image.height().max(1));
    let image = if orig_w > OCR_MAX_SIDE || orig_h > OCR_MAX_SIDE {
        image.resize(OCR_MAX_SIDE, OCR_MAX_SIDE, image::imageops::FilterType::Triangle)
    } else {
        image
    };
    let rgba = image.to_rgba8();
    let (w, h) = (rgba.width().max(1), rgba.height().max(1));
    Ok((rgba, orig_w as f32 / w as f32, orig_h as f32 / h as f32))
}

pub(super) fn read_image_words(path: &str) -> Result<Vec<Vec<crate::platform::ocr::OcrWord>>, String> {
    let (rgba, scale_x, scale_y) = load_ocr_image(path)?;
    let mut lines = crate::platform::ocr::recognize_words(rgba.width(), rgba.height(), rgba.as_raw()).unwrap_or_default();
    if (scale_x - 1.0).abs() > f32::EPSILON || (scale_y - 1.0).abs() > f32::EPSILON {
        for line in &mut lines {
            for word in line {
                word.x *= scale_x;
                word.y *= scale_y;
                word.width *= scale_x;
                word.height *= scale_y;
            }
        }
    }
    Ok(lines)
}

pub(super) fn read_image_text(path: &str) -> Option<String> {
    let (rgba, _, _) = load_ocr_image(path).ok()?;
    match crate::platform::ocr::recognize_words(rgba.width(), rgba.height(), rgba.as_raw()) {
        Some(lines) => {
            let text = crate::screenshot::ocr_layout::lay_out(&lines);
            (!text.trim().is_empty()).then_some(text)
        }
        None => super::system::recognize_text(rgba.width(), rgba.height(), rgba.as_raw()),
    }
}

pub(super) fn fill_file_images(only: Option<String>) {
    std::thread::spawn(move || {
        let Ok(service) = super::service() else {
            return;
        };
        let wanted: Vec<(String, String)> = match service.state.lock() {
            Ok(state) => state
                .items
                .iter()
                .filter(|item| only.as_ref().is_none_or(|id| *id == item.id))
                .filter_map(|item| super::file_image::single_image_file(item).map(|path| (item.id.clone(), path.to_string())))
                .take(super::file_image::BACKFILL_LIMIT)
                .collect(),
            Err(_) => return,
        };
        if wanted.is_empty() {
            return;
        }
        let found: Vec<_> = wanted
            .into_iter()
            .filter_map(|(id, path)| super::file_image::read(&path).map(|image| (id, image)))
            .collect();
        if !found.is_empty() {
            if let Ok(service) = super::service() {
                service.set_file_images(found);
            }
        }
    });
}

fn source_app() -> Option<ClipboardSource> {
    let path = super::system::source_app_path()?;
    let name = Path::new(&path).file_stem()?.to_string_lossy().into_owned();
    Some(ClipboardSource { path, name })
}

pub(super) fn text_file_stem(text: &str) -> String {
    let stem: String = text
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
        .chars()
        .filter(|c| !matches!(c, '<' | '>' | ':' | '"' | '/' | '\\' | '|' | '?' | '*') && !c.is_control())
        .take(40)
        .collect();
    let stem = stem.trim().trim_end_matches('.').to_string();
    if stem.is_empty() { "clipboard".to_string() } else { stem }
}

#[cfg(test)]
#[test]
fn text_files_are_named_by_their_first_words() {
    assert_eq!(text_file_stem("  hello: world?\nsecond line"), "hello world second line");
    assert_eq!(text_file_stem("..."), "clipboard");
    assert_eq!(text_file_stem(&"字".repeat(60)).chars().count(), 40);
}

pub(super) fn is_excluded(excluded: &[String], path: &str) -> bool {
    let name = Path::new(path).file_name().map(|name| name.to_string_lossy().to_lowercase());
    name.is_some_and(|name| excluded.contains(&name))
}

#[cfg(test)]
#[test]
fn excluded_apps_match_by_executable_name() {
    let path = |parts: &[&str]| parts.iter().collect::<std::path::PathBuf>().to_string_lossy().into_owned();
    let excluded = vec!["keepass.exe".to_string(), "1password.app".to_string()];
    assert!(is_excluded(&excluded, &path(&["Program Files", "KeePass", "KeePass.exe"])));
    assert!(!is_excluded(&excluded, &path(&["Windows", "notepad.exe"])));
    assert!(is_excluded(&excluded, "/Applications/1Password.app"));
}

#[cfg(test)]
#[test]
fn entries_expire_after_the_retention_cutoff() {
    assert!(is_expired(999, 1000));
    assert!(!is_expired(1000, 1000));
}

#[cfg(test)]
#[test]
fn only_images_no_entry_refers_to_are_swept() {
    let dir = std::env::temp_dir().join(format!("fuyu-clip-sweep-{}", std::process::id()));
    fs::create_dir_all(&dir).expect("dir");
    for name in ["kept.png", "kept-thumb.png", "orphan.png", "notes.txt"] {
        fs::write(dir.join(name), b"x").expect("file");
    }
    let old = |name: &str| std::path::Path::new("old").join(name).to_string_lossy().into_owned();
    let item: ClipboardHistoryItem = serde_json::from_value(serde_json::json!({
        "id": "a", "kind": "image", "hash": "a", "createdAt": 0, "copiedAt": 0, "preview": "p", "text": null,
        "image": { "width": 1, "height": 1, "byteSize": 1, "originalPath": old("Kept.png"), "thumbnailPath": old("kept-thumb.png") }
    }))
    .expect("item");
    let kept = super::store::referenced_image_names(&[item]);
    remove_unreferenced_images(&dir, &kept);
    let mut left: Vec<String> = fs::read_dir(&dir).expect("read").flatten().map(|entry| entry.file_name().to_string_lossy().into_owned()).collect();
    left.sort();
    let _ = fs::remove_dir_all(&dir);
    assert_eq!(left, ["kept-thumb.png", "kept.png", "notes.txt"]);
}
