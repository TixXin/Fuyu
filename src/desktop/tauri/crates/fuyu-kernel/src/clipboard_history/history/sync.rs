use chrono::Local;

use super::super::{
    current_unix_millis,
    favorites_sync::{self, apply_sync_doc},
    snippets::{self, expand_snippet, ClipboardSnippet, MAX_SNIPPETS, MAX_TEXT_CHARACTERS, MAX_TITLE_CHARACTERS},
    store::create_item_id,
    ClipboardHistoryItem,
};
use super::{ClipboardHistorySnapshot, HistoryCore};
use crate::sync::{clock, layout::Doc, record, Hlc, SyncRecords, Tombstone};

pub type SyncFavorites = (Vec<ClipboardHistoryItem>, Vec<Tombstone>);

impl HistoryCore {
    pub fn save_snippet(&self, id: Option<&str>, title: &str, text: &str) -> Result<ClipboardHistorySnapshot, String> {
        let text: String = text.chars().take(MAX_TEXT_CHARACTERS).collect();
        if text.trim().is_empty() {
            return Err("A snippet needs some text.".to_string());
        }
        let title = match title.trim() {
            "" => text.lines().find(|line| !line.trim().is_empty()).unwrap_or_default().trim(),
            title => title,
        };
        let title: String = title.chars().take(MAX_TITLE_CHARACTERS).collect();
        let mut state = self.lock()?;
        match id.and_then(|id| state.snippets.iter_mut().find(|snippet| snippet.id == id)) {
            Some(snippet) => snippet.edit(title, text, || clock::with(|clock, wall| clock.tick(wall))),
            None => {
                if state.snippets.len() >= MAX_SNIPPETS {
                    return Err(format!("At most {MAX_SNIPPETS} snippets."));
                }
                let now = current_unix_millis();
                let id = create_item_id(now, &format!("snippet{}", state.snippets.len()));
                let mut snippet = ClipboardSnippet { id, title, text, updated_at: None, device_id: None };
                snippet.stamp(clock::with(|clock, wall| clock.tick(wall)));
                record::unbury(&mut state.snippet_tombstones, &snippet.id);
                state.snippets.push(snippet);
            }
        }
        self.persist_locked(&state)?;
        let snapshot = state.snapshot();
        drop(state);
        self.emit_changed();
        self.sync_changed();
        Ok(snapshot)
    }

    pub fn delete_snippet(&self, id: &str) -> Result<ClipboardHistorySnapshot, String> {
        let mut state = self.lock()?;
        let state_ref = &mut *state;
        let removed = clock::with(|clock, wall| snippets::remove(&mut state_ref.snippets, &mut state_ref.snippet_tombstones, id, clock, wall));
        if removed {
            self.persist_locked(&state)?;
        }
        let snapshot = state.snapshot();
        drop(state);
        self.emit_changed();
        if removed {
            self.sync_changed();
        }
        Ok(snapshot)
    }

    pub fn snippet_text(&self, id: &str, clipboard: impl FnOnce() -> Option<String>) -> Result<String, String> {
        let text = {
            let state = self.lock()?;
            state
                .snippets
                .iter()
                .find(|snippet| snippet.id == id)
                .map(|snippet| snippet.text.clone())
                .ok_or_else(|| "The snippet was not found.".to_string())?
        };
        let clipboard = if text.contains("{clipboard}") { clipboard() } else { None };
        Ok(expand_snippet(&text, Local::now(), clipboard.as_deref()))
    }

    pub fn snippets_for_sync(&self) -> Result<SyncRecords, String> {
        let state = self.lock()?;
        let snippets = state.snippets.iter().map(serde_json::to_value).collect::<Result<Vec<_>, _>>().map_err(|error| error.to_string())?;
        Ok((snippets, state.snippet_tombstones.clone()))
    }

    pub fn replace_snippets_from_sync(&self, expected: (&[serde_json::Value], &[Tombstone]), snippets: Vec<serde_json::Value>, tombstones: Vec<Tombstone>) -> Result<(), String> {
        let snippets: Vec<ClipboardSnippet> = snippets.into_iter().filter_map(|snippet| serde_json::from_value(snippet).ok()).collect();
        let mut state = self.lock()?;
        let current = state.snippets.iter().map(serde_json::to_value).collect::<Result<Vec<_>, _>>().map_err(|error| error.to_string())?;
        if current != expected.0 || state.snippet_tombstones != expected.1 {
            return Err("The snippets changed while syncing; trying again later.".into());
        }
        if state.snippets == snippets && state.snippet_tombstones == tombstones {
            return Ok(());
        }
        clock::observe(snippets::all_stamps(&snippets, &tombstones));
        state.snippets = snippets;
        state.snippet_tombstones = tombstones;
        self.persist_locked(&state)?;
        drop(state);
        self.emit_changed();
        Ok(())
    }

    pub fn favorites_for_sync(&self) -> Result<SyncFavorites, String> {
        let state = self.lock()?;
        Ok((state.items.clone(), state.favorite_tombstones.clone()))
    }

    pub fn replace_favorites_from_sync(&self, expected_hashes: &[(String, bool, Option<Hlc>)], expected_tombstones: &[Tombstone], merged: &Doc) -> Result<(), String> {
        let mut state = self.lock()?;
        let current_hashes: Vec<(String, bool, Option<Hlc>)> = state.items.iter().map(|item| (item.id.clone(), item.favorite, item.updated_at.clone())).collect();
        if current_hashes != expected_hashes || state.favorite_tombstones != expected_tombstones {
            return Err("The clipboard favorites changed while syncing; trying again later.".into());
        }
        let limit = state.settings.privacy.max_text_bytes();
        let (next_items, next_tombstones) = apply_sync_doc(&state.items, merged, limit);
        clock::observe(favorites_sync::all_stamps(&next_items, &next_tombstones));
        state.items = next_items;
        state.favorite_tombstones = next_tombstones;
        self.enforce_limit_locked(&mut state);
        self.persist_locked(&state)?;
        drop(state);
        self.emit_changed();
        Ok(())
    }
}
