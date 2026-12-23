use std::sync::{Arc, OnceLock};

use tauri::AppHandle;

use fuyu_kernel::clipboard_history::link_store::LinkStore;
pub use fuyu_kernel::clipboard_history::links::{ClipboardLinkSettings, ClipboardLinks};
use crate::user_error::UserError;

static STORE: OnceLock<Arc<LinkStore>> = OnceLock::new();

fn store(app: &AppHandle) -> Result<&'static Arc<LinkStore>, String> {
    if let Some(store) = STORE.get() {
        return Ok(store);
    }
    let dir = crate::home_dir::fuyu_home(tauri::Manager::path(app))
        .map_err(|error| format!("Failed to resolve app data directory: {error}"))?;
    let _ = STORE.set(Arc::new(LinkStore::open(super::kernel_env(), &dir)?));
    STORE.get().ok_or_else(|| "The link bookmarks could not be loaded.".to_string())
}

pub(super) fn notice_enabled(app: &AppHandle) -> bool {
    store(app).is_ok_and(|store| store.notice_enabled())
}

pub(crate) fn links_for_sync(app: &AppHandle) -> Result<Arc<LinkStore>, String> {
    store(app).cloned()
}

#[tauri::command]
pub fn get_clipboard_links(app: AppHandle) -> Result<ClipboardLinks, UserError> {
    store(&app)?.get()
}

#[tauri::command(async)]
pub fn add_clipboard_link(app: AppHandle, url: String, title: Option<String>) -> Result<ClipboardLinks, UserError> {
    store(&app)?.add(url, title)
}

#[tauri::command(async)]
pub fn remove_clipboard_link(app: AppHandle, id: String) -> Result<ClipboardLinks, UserError> {
    store(&app)?.remove(&id)
}

#[tauri::command(async)]
pub fn move_clipboard_link(app: AppHandle, id: String, to: usize) -> Result<ClipboardLinks, UserError> {
    store(&app)?.move_to(&id, to)
}

#[tauri::command(async)]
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
