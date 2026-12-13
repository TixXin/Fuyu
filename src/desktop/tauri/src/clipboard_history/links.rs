use std::sync::OnceLock;

use tauri::AppHandle;

use fuyu_kernel::clipboard_history::link_store::LinkStore;
pub use fuyu_kernel::clipboard_history::links::{ClipboardLinkSettings, ClipboardLinks};
use crate::sync::Tombstone;
use crate::user_error::UserError;

static STORE: OnceLock<LinkStore> = OnceLock::new();

fn store(app: &AppHandle) -> Result<&'static LinkStore, String> {
    if let Some(store) = STORE.get() {
        return Ok(store);
    }
    let dir = crate::home_dir::fuyu_home(tauri::Manager::path(app))
        .map_err(|error| format!("Failed to resolve app data directory: {error}"))?;
    let _ = STORE.set(LinkStore::open(super::kernel_env(), &dir));
    STORE.get().ok_or_else(|| "The link bookmarks could not be loaded.".to_string())
}

pub(super) fn notice_enabled(app: &AppHandle) -> bool {
    store(app).is_ok_and(LinkStore::notice_enabled)
}

pub(crate) fn links_for_sync(app: &AppHandle) -> Result<crate::sync::SyncRecords, String> {
    store(app)?.for_sync()
}

pub(crate) fn replace_links_from_sync(
    app: &AppHandle,
    expected: (&[serde_json::Value], &[Tombstone]),
    links: Vec<serde_json::Value>,
    tombstones: Vec<Tombstone>,
) -> Result<(), String> {
    store(app)?.replace_from_sync(expected, links, tombstones)
}

#[tauri::command]
pub fn get_clipboard_links(app: AppHandle) -> Result<ClipboardLinks, UserError> {
    store(&app)?.get()
}

#[tauri::command]
pub fn add_clipboard_link(app: AppHandle, url: String, title: Option<String>) -> Result<ClipboardLinks, UserError> {
    store(&app)?.add(url, title)
}

#[tauri::command]
pub fn remove_clipboard_link(app: AppHandle, id: String) -> Result<ClipboardLinks, UserError> {
    store(&app)?.remove(&id)
}

#[tauri::command]
pub fn move_clipboard_link(app: AppHandle, id: String, to: usize) -> Result<ClipboardLinks, UserError> {
    store(&app)?.move_to(&id, to)
}

#[tauri::command]
pub fn set_clipboard_link_settings(app: AppHandle, settings: ClipboardLinkSettings) -> Result<ClipboardLinks, UserError> {
    store(&app)?.set_settings(settings)
}

#[tauri::command]
pub async fn export_clipboard_links(app: AppHandle) -> Result<String, UserError> {
    store(&app)?.export(crate::system::downloads_dir())
}

#[tauri::command]
pub async fn import_clipboard_links(app: AppHandle, content: String) -> Result<usize, UserError> {
    store(&app)?.import(&content)
}
