use chrono::Local;

pub(crate) use fuyu_kernel::clipboard_history::snippets::*;
use super::{current_unix_millis, store::create_item_id, ClipboardHistoryService, ClipboardHistorySnapshot};
use crate::sync::{clock, record, Tombstone};

impl ClipboardHistoryService {
    pub(super) fn save_snippet(&self, id: Option<&str>, title: &str, text: &str) -> Result<ClipboardHistorySnapshot, String> {
        let text: String = text.chars().take(MAX_TEXT_CHARACTERS).collect();
        if text.trim().is_empty() {
            return Err("A snippet needs some text.".to_string());
        }
        let title = match title.trim() {
            "" => text.lines().find(|line| !line.trim().is_empty()).unwrap_or_default().trim(),
            title => title,
        };
        let title: String = title.chars().take(MAX_TITLE_CHARACTERS).collect();
        let mut state = self.state.lock().map_err(|error| error.to_string())?;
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
        let snapshot = Self::snapshot_locked(&state);
        drop(state);
        self.emit_changed();
        crate::sync::notify_local_change();
        Ok(snapshot)
    }

    pub(super) fn delete_snippet(&self, id: &str) -> Result<ClipboardHistorySnapshot, String> {
        let mut state = self.state.lock().map_err(|error| error.to_string())?;
        let state_ref = &mut *state;
        if clock::with(|clock, wall| remove(&mut state_ref.snippets, &mut state_ref.snippet_tombstones, id, clock, wall)) {
            self.persist_locked(&state)?;
            crate::sync::notify_local_change();
        }
        let snapshot = Self::snapshot_locked(&state);
        drop(state);
        self.emit_changed();
        Ok(snapshot)
    }

    pub(super) fn snippet_text(&self, id: &str) -> Result<String, String> {
        let text = {
            let state = self.state.lock().map_err(|error| error.to_string())?;
            state
                .snippets
                .iter()
                .find(|snippet| snippet.id == id)
                .map(|snippet| snippet.text.clone())
                .ok_or_else(|| "The snippet was not found.".to_string())?
        };
        let clipboard = if text.contains("{clipboard}") { arboard::Clipboard::new().ok().and_then(|mut board| board.get_text().ok()) } else { None };
        Ok(expand_snippet(&text, Local::now(), clipboard.as_deref()))
    }
}

pub(crate) fn snippets_for_sync() -> Result<Option<crate::sync::SyncRecords>, String> {
    let Ok(service) = super::service() else { return Ok(None) };
    let state = service.state.lock().map_err(|error| error.to_string())?;
    let snippets = state.snippets.iter().map(serde_json::to_value).collect::<Result<Vec<_>, _>>().map_err(|error| error.to_string())?;
    Ok(Some((snippets, state.snippet_tombstones.clone())))
}

pub(crate) fn replace_snippets_from_sync(
    expected: (&[serde_json::Value], &[Tombstone]),
    snippets: Vec<serde_json::Value>,
    tombstones: Vec<Tombstone>,
) -> Result<(), String> {
    let service = super::service()?;
    let snippets: Vec<ClipboardSnippet> = snippets.into_iter().filter_map(|snippet| serde_json::from_value(snippet).ok()).collect();
    let mut state = service.state.lock().map_err(|error| error.to_string())?;
    let current = state.snippets.iter().map(serde_json::to_value).collect::<Result<Vec<_>, _>>().map_err(|error| error.to_string())?;
    if current != expected.0 || state.snippet_tombstones != expected.1 {
        return Err("The snippets changed while syncing; trying again later.".into());
    }
    if state.snippets == snippets && state.snippet_tombstones == tombstones {
        return Ok(());
    }
    clock::observe(all_stamps(&snippets, &tombstones));
    state.snippets = snippets;
    state.snippet_tombstones = tombstones;
    service.persist_locked(&state)?;
    drop(state);
    service.emit_changed();
    Ok(())
}

