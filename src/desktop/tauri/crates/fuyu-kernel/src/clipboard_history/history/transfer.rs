use base64::{engine::general_purpose, Engine as _};
use fuyu_base::user_error::UserError;
use std::{collections::HashSet, fs, path::PathBuf};

use super::super::{
    current_unix_millis,
    favorites_sync::{self, unique_item_id},
    snippets,
    transfer::{free_path, parse_export, ExportFile, ExportedEntry, ImportReport, APP, MAX_IMPORT_BYTES, VERSION},
    ClipboardHistoryItemKind,
};
use super::HistoryCore;
use crate::sync::clock;

fn internal(error: impl std::fmt::Display) -> UserError {
    UserError::new("internal", "Something went wrong inside the island.").detail(error)
}

impl HistoryCore {
    pub fn export(&self, downloads: Option<PathBuf>) -> Result<String, UserError> {
        let _ = self.flush();
        let (items, snippets) = {
            let state = self.lock().map_err(internal)?;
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
        let content = serde_json::to_string(&file).map_err(internal)?;
        let dir = downloads.ok_or_else(|| UserError::new("file.noDownloads", "The Downloads folder was not found."))?;
        let stamp = chrono::Local::now().format("%Y-%m-%d-%H%M").to_string();
        let path = free_path(&dir, &stamp);
        fs::write(&path, content).map_err(|error| {
            UserError::new("file.write", format!("Could not write {}.", path.display()))
                .arg("path", path.display().to_string())
                .detail(error)
        })?;
        Ok(path.to_string_lossy().into_owned())
    }

    pub fn import(&self, content: &str) -> Result<ImportReport, UserError> {
        if content.len() > MAX_IMPORT_BYTES {
            return Err(UserError::new("clipboard.importTooLarge", "The clipboard file is too large."));
        }
        let file = parse_export(content)?;
        let mut seen: HashSet<String> = self.lock().map_err(internal)?.items.iter().map(|item| item.hash.clone()).collect();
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

        let mut state = self.lock().map_err(internal)?;
        let items = added.len();
        let mut snippets = 0;
        let state_ref = &mut *state;
        let mut sync_changed = false;
        clock::with(|clock, wall| {
            sync_changed |= favorites_sync::on_imported(&mut added, &mut state_ref.favorite_tombstones, clock, wall);
            for snippet in file.snippets {
                if !state_ref.snippets.iter().any(|kept| kept.text() == snippet.text()) {
                    snippets::adopt(&mut state_ref.snippets, &mut state_ref.snippet_tombstones, snippet, clock, wall);
                    snippets += 1;
                    sync_changed = true;
                }
            }
        });
        let mut used: HashSet<String> = state_ref.items.iter().map(|item| item.id.clone()).collect();
        for item in &mut added {
            if used.contains(&item.id) {
                item.id = unique_item_id(&used, item.created_at, &item.hash);
            }
            used.insert(item.id.clone());
        }
        state_ref.items.extend(added);
        state_ref.items.sort_by_key(|item| std::cmp::Reverse(item.copied_at));
        self.enforce_limit_locked(&mut state);
        self.persist_locked(&state)?;
        drop(state);
        self.flush()?;
        self.emit_changed();
        if sync_changed {
            self.sync_changed();
        }
        Ok(ImportReport { items, snippets })
    }
}
