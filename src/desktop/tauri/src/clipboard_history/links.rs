use std::{
    path::PathBuf,
    sync::{Mutex, OnceLock},
};

use tauri::{AppHandle, Emitter};

pub use fuyu_kernel::clipboard_history::links::{ClipboardLink, ClipboardLinkSettings, ClipboardLinks};
use fuyu_kernel::clipboard_history::links::{
    add_links, all_stamps, fill_missing, link_values, load, move_link, normalized, normalized_settings, normalized_url, restamp, save,
    CHANGED_EVENT, FILE_NAME, VERSION,
};
use crate::sync::{clock, Tombstone};
use crate::user_error::UserError;

struct Store {
    path: PathBuf,
    state: Mutex<ClipboardLinks>,
}

static STORE: OnceLock<Store> = OnceLock::new();

fn store(app: &AppHandle) -> Result<&'static Store, String> {
    if let Some(store) = STORE.get() {
        return Ok(store);
    }
    let dir = crate::home_dir::fuyu_home(tauri::Manager::path(app))
        .map_err(|error| format!("Failed to resolve app data directory: {error}"))?;
    let path = dir.join(FILE_NAME);
    let mut links = load(&path);
    clock::with(|clock, _| fill_missing(&mut links, clock.device()));
    clock::observe(all_stamps(&links));
    let state = Mutex::new(links);
    let _ = STORE.set(Store { path, state });
    STORE.get().ok_or_else(|| "The link bookmarks could not be loaded.".to_string())
}

pub(super) fn notice_enabled(app: &AppHandle) -> bool {
    store(app).ok().and_then(|store| store.state.lock().ok().map(|state| state.settings.notice)).unwrap_or(false)
}

fn update<F>(app: &AppHandle, change: F) -> Result<ClipboardLinks, UserError>
where
    F: FnOnce(&mut ClipboardLinks) -> Result<(), UserError>,
{
    let store = store(app)?;
    let mut state = store.state.lock().map_err(|error| error.to_string())?;
    let mut next = state.clone();
    change(&mut next)?;
    if next == *state {
        return Ok(next);
    }
    let next = clock::with(|clock, wall| restamp(&state, next, clock, wall));
    save(&store.path, &next)?;
    *state = next.clone();
    drop(state);
    let _ = app.emit(CHANGED_EVENT, &next);
    crate::sync::notify_local_change();
    Ok(next)
}

pub(crate) fn links_for_sync(app: &AppHandle) -> Result<crate::sync::SyncRecords, String> {
    let store = store(app)?;
    let state = store.state.lock().map_err(|error| error.to_string())?;
    Ok((link_values(&state.links)?, state.tombstones.clone()))
}

pub(crate) fn replace_links_from_sync(
    app: &AppHandle,
    expected: (&[serde_json::Value], &[Tombstone]),
    links: Vec<serde_json::Value>,
    tombstones: Vec<Tombstone>,
) -> Result<(), String> {
    let store = store(app)?;
    let mut links: Vec<ClipboardLink> = links.into_iter().filter_map(|link| serde_json::from_value(link).ok()).collect();
    links.sort_by(|left, right| (&left.sort_key, &left.id).cmp(&(&right.sort_key, &right.id)));
    let mut state = store.state.lock().map_err(|error| error.to_string())?;
    if link_values(&state.links)? != expected.0 || state.tombstones != expected.1 {
        return Err("The bookmarks changed while syncing; trying again later.".into());
    }
    let next = normalized(ClipboardLinks { version: VERSION, settings: state.settings.clone(), links, tombstones });
    if next == *state {
        return Ok(());
    }
    clock::observe(all_stamps(&next));
    save(&store.path, &next)?;
    *state = next.clone();
    drop(state);
    let _ = app.emit(CHANGED_EVENT, &next);
    Ok(())
}

#[tauri::command]
pub fn get_clipboard_links(app: AppHandle) -> Result<ClipboardLinks, UserError> {
    let store = store(&app)?;
    let state = store.state.lock().map_err(|error| error.to_string())?;
    Ok(state.clone())
}

#[tauri::command]
pub fn add_clipboard_link(app: AppHandle, url: String, title: Option<String>) -> Result<ClipboardLinks, UserError> {
    if normalized_url(&url).is_none() {
        return Err(UserError::new("clipboard.notLink", "This is not a web address."));
    }
    update(&app, |links| {
        add_links(links, [(url, title.unwrap_or_default())]);
        Ok(())
    })
}

#[tauri::command]
pub fn remove_clipboard_link(app: AppHandle, id: String) -> Result<ClipboardLinks, UserError> {
    update(&app, |links| {
        links.links.retain(|link| link.id != id);
        Ok(())
    })
}

#[tauri::command]
pub fn move_clipboard_link(app: AppHandle, id: String, to: usize) -> Result<ClipboardLinks, UserError> {
    update(&app, |links| move_link(links, &id, to))
}

#[tauri::command]
pub fn set_clipboard_link_settings(app: AppHandle, settings: ClipboardLinkSettings) -> Result<ClipboardLinks, UserError> {
    update(&app, |links| {
        links.settings = normalized_settings(settings);
        Ok(())
    })
}

#[tauri::command]
pub async fn export_clipboard_links(app: AppHandle) -> Result<String, UserError> {
    let links = get_clipboard_links(app)?;
    super::links_transfer::export(&links, crate::system::downloads_dir())
}

#[tauri::command]
pub async fn import_clipboard_links(app: AppHandle, content: String) -> Result<usize, UserError> {
    let entries = super::links_transfer::parse(&content);
    if entries.is_empty() {
        return Err(UserError::new("clipboard.noLinks", "No web addresses were found in this file."));
    }
    let mut added = 0;
    update(&app, |links| {
        added = add_links(links, entries);
        Ok(())
    })?;
    Ok(added)
}
