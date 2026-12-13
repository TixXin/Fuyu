use base64::{engine::general_purpose, Engine as _};
use std::{collections::HashSet, fs};

pub use fuyu_kernel::clipboard_history::transfer::ImportReport;
use fuyu_kernel::clipboard_history::transfer::{free_path, parse_export, ExportFile, ExportedEntry, APP, MAX_IMPORT_BYTES, VERSION};
use crate::user_error::UserError;
use super::{current_unix_millis, ClipboardHistoryItemKind, ClipboardHistoryService};

impl ClipboardHistoryService {
    pub(super) fn export(&self) -> Result<String, UserError> {
        let _ = self.flush_persisted();
        let (items, snippets) = {
            let state = self.state.lock().map_err(|error| UserError::new("internal", "Something went wrong inside the island.").detail(error))?;
            (state.items.clone(), state.snippets.clone())
        };
        let items = items
            .into_iter()
            .map(|item| {
                let image_png = item
                    .image
                    .as_ref()
                    .and_then(|image| fs::read(&image.original_path).ok())
                    .map(|bytes| general_purpose::STANDARD.encode(bytes));
                ExportedEntry { item, image_png }
            })
            .collect();
        let file = ExportFile { app: APP.into(), version: VERSION, exported_at: current_unix_millis(), items, snippets };
        let content = serde_json::to_string(&file).map_err(|error| UserError::new("internal", "Something went wrong inside the island.").detail(error))?;
        let dir = crate::system::downloads_dir().ok_or_else(|| UserError::new("file.noDownloads", "The Downloads folder was not found."))?;
        let stamp = chrono::Local::now().format("%Y-%m-%d-%H%M").to_string();
        let path = free_path(&dir, &stamp);
        fs::write(&path, content).map_err(|error| {
            UserError::new("file.write", format!("Could not write {}.", path.display()))
                .arg("path", path.display().to_string())
                .detail(error)
        })?;
        Ok(path.to_string_lossy().into_owned())
    }

    pub(super) fn import(&self, content: &str) -> Result<ImportReport, UserError> {
        if content.len() > MAX_IMPORT_BYTES {
            return Err(UserError::new("clipboard.importTooLarge", "The clipboard file is too large."));
        }
        let file = parse_export(content)?;
        let mut seen: HashSet<String> = self
            .state
            .lock()
            .map_err(|error| UserError::new("internal", "Something went wrong inside the island.").detail(error))?
            .items
            .iter()
            .map(|item| item.hash.clone())
            .collect();
        let mut added = Vec::new();
        for ExportedEntry { mut item, image_png } in file.items {
            if seen.contains(&item.hash) {
                continue;
            }
            if item.kind == ClipboardHistoryItemKind::Image {
                let Some(rgba) = image_png
                    .and_then(|png| general_purpose::STANDARD.decode(png).ok())
                    .and_then(|bytes| image::load_from_memory(&bytes).ok())
                    .map(|image| image.to_rgba8())
                else {
                    continue;
                };
                let (width, height) = (rgba.width() as usize, rgba.height() as usize);
                item.image = Some(self.persist_image(&item.hash, width, height, rgba.into_raw())?);
            }
            seen.insert(item.hash.clone());
            added.push(item);
        }

        let mut state = self.state.lock().map_err(|error| UserError::new("internal", "Something went wrong inside the island.").detail(error))?;
        let items = added.len();
        let mut snippets = 0;
        let state_ref = &mut *state;
        let mut sync_changed = false;
        crate::sync::clock::with(|clock, wall| {
            sync_changed |= super::favorites_sync::on_imported(&mut added, &mut state_ref.favorite_tombstones, clock, wall);
            for snippet in file.snippets {
                if !state_ref.snippets.iter().any(|kept| kept.text() == snippet.text()) {
                    super::snippets::adopt(&mut state_ref.snippets, &mut state_ref.snippet_tombstones, snippet, clock, wall);
                    snippets += 1;
                    sync_changed = true;
                }
            }
        });
        state_ref.items.extend(added);
        state_ref.items.sort_by_key(|item| std::cmp::Reverse(item.copied_at));
        self.enforce_limit_locked(&mut state);
        self.persist_locked(&state)?;
        drop(state);
        self.flush_persisted()?;
        self.emit_changed();
        if sync_changed {
            crate::sync::notify_local_change();
        }
        Ok(ImportReport { items, snippets })
    }
}
