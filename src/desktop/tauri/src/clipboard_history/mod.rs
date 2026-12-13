pub(crate) mod actions;
mod background;
mod bitmap;
pub(crate) mod clipboard_io;
mod copy_notice;
pub(crate) mod deletion;
pub(crate) mod edit;
pub(crate) mod edit_image;
pub(crate) mod expand;
mod favorites_sync;
pub(crate) mod drag;
#[cfg_attr(target_os = "macos", path = "hotkey_macos.rs")]
mod hotkey;
pub(crate) mod host;
mod link_guard;
pub(crate) mod links;
mod links_transfer;
mod link_preview;
mod file_image;
pub(crate) mod image_protocol;
#[cfg_attr(target_os = "macos", path = "listener_macos.rs")]
mod listener;
#[cfg(windows)]
mod open_trace;
mod persist;
pub(crate) mod pins;
mod plugin_view;
#[cfg_attr(target_os = "macos", path = "popup_macos.rs")]
mod popup;
mod popup_place;
#[cfg(windows)]
mod popup_passive;
pub(crate) mod preview_window;
pub(crate) mod preview_size;
mod privacy;
mod sequence;
#[cfg(target_os = "macos")]
mod sequence_watch_macos;
mod service;
#[cfg(target_os = "macos")]
pub(crate) mod shortcut_macos;
mod snippets;
pub(crate) mod storage;
mod store;
#[cfg_attr(target_os = "macos", path = "system_macos.rs")]
mod system;
mod transfer;
mod workers;

use fuyu_kernel::clipboard_history::{capture_pause, command_text, links_order, secrets};
use serde::{Deserialize, Serialize};
use std::{
    fs,
    path::PathBuf,
    sync::{Mutex, OnceLock},
    time::{Duration, Instant},
};
use tauri::{AppHandle, Manager};

use store::{HISTORY_FILE_NAME, IMAGE_DIRECTORY_NAME};

pub(crate) use fuyu_kernel::clipboard_history::item::{ClipboardFileImage, ClipboardHistoryImage, ClipboardHistoryItem, ClipboardHistoryItemKind};
pub(crate) use fuyu_kernel::clipboard_history::note_tags::{normalized_tags, split_note_tags};
pub(crate) use fuyu_kernel::clipboard_history::settings::{
    default_shortcut_binding, ClipboardHistorySettings, ClipboardSource, OpenIn, PopupLayout, PopupPosition, SecretHandling,
};
#[cfg(test)]
pub(crate) use fuyu_kernel::clipboard_history::settings::DEFAULT_SHORTCUT;
pub(crate) use fuyu_kernel::clipboard_history::shortcut;
pub(crate) use shortcut::{parse_shortcut_binding, ShortcutBinding};
#[cfg(target_os = "macos")]
pub(crate) use shortcut_macos::{mac_label, to_hotkey};
pub(crate) use capture_pause::paused as clipboard_capture_paused;
pub(crate) use plugin_view::{local_api_change, local_api_entry_summary, local_api_history};
pub(crate) use links::{links_for_sync, replace_links_from_sync};
pub(crate) use links_order::key_between as link_key_between;
pub(crate) use snippets::{replace_snippets_from_sync, snippets_for_sync};
#[cfg(test)]
pub(crate) use favorites_sync::apply_sync_doc as sync_favorites_apply;
pub(crate) use favorites_sync::{favorites_for_sync, replace_favorites_from_sync, to_sync_doc as sync_favorites_to_doc};
pub(crate) use pins::checked_key as checked_pin_key;
pub(crate) use secrets::looks_like_secret as is_secret_clipboard_text;
pub(crate) use edit::text_hash as text_clipboard_hash;
pub(crate) use popup::WINDOW_LABEL as POPUP_WINDOW_LABEL;
pub(crate) use storage::settle_for_backup as settle_clipboard_history_for_backup;

pub(crate) const PLUGIN_ID: &str = "clipboard";

const HISTORY_CHANGED_EVENT: &str = "clipboard-history-changed";

const SHORT_DUPLICATE_WINDOW_MS: i64 = 2_000;

static CLIPBOARD_HISTORY: OnceLock<ClipboardHistoryService> = OnceLock::new();

static CAPTURE_SUSPENDED_UNTIL: Mutex<Option<Instant>> = Mutex::new(None);

pub(crate) fn suspend_clipboard_capture(duration: Duration) {
    let until = Instant::now() + duration;
    let Ok(mut slot) = CAPTURE_SUSPENDED_UNTIL.lock() else {
        return;
    };
    if slot.is_none_or(|current| current < until) {
        *slot = Some(until);
    }
}

pub(crate) fn clipboard_capture_suspended() -> bool {
    CAPTURE_SUSPENDED_UNTIL
        .lock()
        .ok()
        .and_then(|slot| *slot)
        .is_some_and(|until| Instant::now() < until)
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ClipboardHistorySnapshot {
    settings: ClipboardHistorySettings,
    items: Vec<ClipboardHistoryItem>,
    snippets: Vec<snippets::ClipboardSnippet>,
    #[serde(default)]
    capture: capture_pause::CaptureStatus,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    storage_notice: Option<store::StorageNotice>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) enum CopyAs {
    #[default]
    Original,
    File,
    Path,
    Plain,
    Text,
    TextFile,
    Typed,
}

#[derive(Default)]
struct ClipboardHistoryState {
    settings: ClipboardHistorySettings,
    items: Vec<ClipboardHistoryItem>,
    snippets: Vec<snippets::ClipboardSnippet>,
    snippet_tombstones: Vec<crate::sync::Tombstone>,
    favorite_tombstones: Vec<crate::sync::Tombstone>,
    last_capture_hash: Option<String>,
    recently_deleted: deletion::Removed,
    storage_notice: Option<store::StorageNotice>,
}

struct ClipboardHistoryService {
    app: AppHandle,
    history_path: PathBuf,
    image_dir: PathBuf,
    loaded: OnceLock<bool>,
    writer: persist::HistoryWriter,
    state: Mutex<ClipboardHistoryState>,
}

#[tauri::command]
pub fn get_clipboard_history() -> Result<ClipboardHistorySnapshot, String> {
    service()?.snapshot()
}

#[tauri::command]
pub fn get_clipboard_shortcut_error() -> Option<String> {
    hotkey::hotkey_error()
}

#[tauri::command]
pub fn set_clipboard_history_settings(
    settings: ClipboardHistorySettings,
) -> Result<ClipboardHistorySnapshot, String> {
    let enabled = settings.enabled;
    let svc = service()?;
    let snapshot = svc.set_settings(settings)?;
    restore_capture_protection(&svc.app);
    background::follow_setting(enabled);
    Ok(snapshot)
}

#[tauri::command]
pub async fn copy_clipboard_history_item(id: String) -> Result<ClipboardHistorySnapshot, String> {
    workers::run_blocking(move || {
        let snapshot = service()?.copy_item(&id)?;
        copy_notice::notify_copied(&id);
        Ok(snapshot)
    })
    .await
}

#[tauri::command]
pub async fn copy_clipboard_history_item_as(id: String, copy_as: CopyAs) -> Result<ClipboardHistorySnapshot, String> {
    workers::run_blocking(move || {
        let snapshot = service()?.copy_item_as(&id, copy_as)?;
        copy_notice::notify_copied(&id);
        Ok(snapshot)
    })
    .await
}

#[tauri::command]
pub async fn paste_clipboard_history_item(
    app: AppHandle,
    id: String,
    plain: Option<bool>,
    enter: Option<bool>,
    copy_as: Option<CopyAs>,
) -> Result<(), String> {
    let options = popup::PasteOptions { plain: plain.unwrap_or(false), enter: enter.unwrap_or(false), copy_as };
    workers::run_blocking(move || {
        popup::paste(&app, &id, options)?;
        Ok(())
    })
    .await
}

#[tauri::command]
pub fn save_clipboard_snippet(id: Option<String>, title: String, text: String) -> Result<ClipboardHistorySnapshot, String> {
    service()?.save_snippet(id.as_deref(), &title, &text)
}

#[tauri::command]
pub fn delete_clipboard_snippet(id: String) -> Result<ClipboardHistorySnapshot, String> {
    service()?.delete_snippet(&id)
}

#[tauri::command]
pub async fn paste_clipboard_snippet(app: AppHandle, id: String) -> Result<(), String> {
    workers::run_blocking(move || {
        let text = service()?.snippet_text(&id)?;
        popup::paste_text(&app, &text, false)
    })
    .await
}

#[tauri::command]
pub async fn paste_clipboard_sequence(app: AppHandle, ids: Vec<String>, steps: Option<Vec<sequence::SequenceStep>>) -> Result<(), String> {
    workers::run_blocking(move || sequence::start(&app, sequence::steps_of(ids, steps)?)).await
}

#[tauri::command]
pub async fn export_clipboard_history() -> Result<String, crate::user_error::UserError> {
    tauri::async_runtime::spawn_blocking(|| service()?.export())
        .await
        .map_err(|error| crate::user_error::UserError::new("internal", "Something went wrong inside the island.").detail(error))?
}

#[tauri::command]
pub async fn import_clipboard_history(content: String) -> Result<transfer::ImportReport, crate::user_error::UserError> {
    tauri::async_runtime::spawn_blocking(move || service()?.import(&content))
        .await
        .map_err(|error| crate::user_error::UserError::new("internal", "Something went wrong inside the island.").detail(error))?
}

#[tauri::command]
pub async fn hide_clipboard_popup(app: AppHandle, blurred: Option<bool>) -> Result<(), String> {
    if blurred != Some(true) {
        return popup::hide(&app);
    }
    if preview_window::editing() || preview_window::handle_popup_blur(&app) {
        return Ok(());
    }
    hide_on_blur(&app)
}

pub(crate) fn hide_on_blur(app: &AppHandle) -> Result<(), String> {
    if crate::screenshot::is_capturing() {
        return Ok(());
    }
    if popup_pinned() {
        popup::note_target(app);
        return Ok(());
    }
    popup::hide_on_blur(app)
}

#[tauri::command]
pub async fn set_clipboard_popup_pin(app: AppHandle, pinned: Option<bool>) -> Result<ClipboardHistorySnapshot, String> {
    let service = service()?;
    let mut settings = service.snapshot()?.settings;
    if let Some(pinned) = pinned {
        settings.popup_pinned = pinned;
    }
    let position = if settings.popup_pinned { popup::outer_position(&app) } else { None };
    settings.popup_pin_x = position.map(|(x, _)| x).or(settings.popup_pin_x.filter(|_| settings.popup_pinned));
    settings.popup_pin_y = position.map(|(_, y)| y).or(settings.popup_pin_y.filter(|_| settings.popup_pinned));
    let snapshot = service.set_settings(settings)?;
    popup::sync_taskbar(&app, snapshot.settings.popup_pinned);
    Ok(snapshot)
}

pub(crate) fn popup_pinned() -> bool {
    service().and_then(|service| service.snapshot()).map(|snapshot| snapshot.settings.popup_pinned).unwrap_or(false)
}

pub(crate) fn open_from_tray() {
    if !switched_on() {
        return;
    }
    if let Ok(service) = service() {
        service.emit_shortcut();
    }
}

#[cfg(windows)]
pub(crate) use privacy::{is_clipboard_window, unprotect_for_recording};
pub(crate) use privacy::{refocus_popup, restore_capture_protection, show_popup_in_screenshot, wanted_capture_protection};

#[tauri::command]
pub fn toggle_clipboard_history_favorite(id: String) -> Result<ClipboardHistorySnapshot, String> {
    service()?.toggle_favorite(&id)
}

#[tauri::command]
pub fn set_clipboard_history_item_note(
    id: String,
    note: String,
) -> Result<ClipboardHistorySnapshot, String> {
    service()?.set_note(&id, &note)
}

#[tauri::command]
pub fn delete_clipboard_history_item(id: String) -> Result<ClipboardHistorySnapshot, String> {
    service()?.delete_items(&[id])
}

#[tauri::command]
pub fn restore_clipboard_history_item(id: String) -> Result<ClipboardHistorySnapshot, String> {
    service()?.restore_items(&[id])
}

#[tauri::command]
pub async fn clear_clipboard_history() -> Result<ClipboardHistorySnapshot, String> {
    workers::run_blocking(|| service()?.clear()).await
}

pub fn init(app: &AppHandle) -> Result<(), String> {
    if CLIPBOARD_HISTORY.get().is_some() {
        return Ok(());
    }

    let app_dir = crate::home_dir::fuyu_home(app.path())
        .map_err(|error| format!("Failed to resolve app data directory: {error}"))?;
    let history_path = app_dir.join(HISTORY_FILE_NAME);
    let image_dir = app_dir.join(IMAGE_DIRECTORY_NAME);

    fs::create_dir_all(&image_dir)
        .map_err(|error| format!("Failed to create clipboard history directory: {error}"))?;

    let writer = persist::HistoryWriter::new(history_path.clone(), persist::PERSIST_DEBOUNCE);
    let service = ClipboardHistoryService {
        app: app.clone(),
        history_path,
        image_dir,
        loaded: OnceLock::new(),
        writer,
        state: Mutex::new(ClipboardHistoryState::default()),
    };

    let _ = CLIPBOARD_HISTORY.set(service);
    background::register(app);
    host::init(app);
    if let Some(svc) = CLIPBOARD_HISTORY.get() {
        let _ = std::thread::Builder::new().name("clipboard-history-load".into()).spawn(move || {
            let stored_enabled = svc.ensure_loaded();
            service::fill_file_images(None);
            background::migrate_switch(stored_enabled);
            background::mirror(switched_on());
            svc.emit_changed();
        });
    }
    Ok(())
}

pub(super) fn flush() {
    if let Some(svc) = CLIPBOARD_HISTORY.get() {
        if let Err(error) = svc.writer.flush() {
            eprintln!("failed to flush clipboard history: {error}");
        }
    }
}

pub(crate) fn shutdown() {
    if let Some(svc) = CLIPBOARD_HISTORY.get() {
        svc.writer.shutdown();
    }
}

pub(crate) fn switched_on() -> bool {
    crate::plugin_kernel::builtins::is_enabled(PLUGIN_ID)
}

pub(super) fn is_loaded() -> bool {
    CLIPBOARD_HISTORY.get().is_some_and(|svc| svc.loaded.get().is_some())
}

fn service() -> Result<&'static ClipboardHistoryService, String> {
    let svc = CLIPBOARD_HISTORY
        .get()
        .ok_or_else(|| "Clipboard history service is not initialized.".to_string())?;
    let _ = svc.ensure_loaded();
    Ok(svc)
}

fn current_unix_millis() -> i64 {
    use std::time::{SystemTime, UNIX_EPOCH};

    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|duration| duration.as_millis() as i64)
        .unwrap_or_default()
}

#[cfg(windows)]
pub(crate) fn coexist_refresh() {
    hotkey::request_hotkey_refresh();
}

macro_rules! tauri_commands {
    ($next:ident [$($done:tt)*] $($rest:tt)*) => {
        $next!([$($done)*
            crate::clipboard_history::get_clipboard_history,
            crate::clipboard_history::host::get_clipboard_texts,
            crate::clipboard_history::host::get_clipboard_image,
            crate::clipboard_history::set_clipboard_history_settings,
            crate::clipboard_history::get_clipboard_shortcut_error,
            crate::clipboard_history::copy_clipboard_history_item,
            crate::clipboard_history::copy_clipboard_history_item_as,
            crate::clipboard_history::paste_clipboard_history_item,
            crate::clipboard_history::hide_clipboard_popup,
            crate::clipboard_history::set_clipboard_popup_pin,
            crate::clipboard_history::drag::start_clipboard_drag,
            crate::clipboard_history::paste_clipboard_sequence,
            crate::clipboard_history::export_clipboard_history,
            crate::clipboard_history::import_clipboard_history,
            crate::clipboard_history::save_clipboard_snippet,
            crate::clipboard_history::delete_clipboard_snippet,
            crate::clipboard_history::paste_clipboard_snippet,
            crate::clipboard_history::toggle_clipboard_history_favorite,
            crate::clipboard_history::set_clipboard_history_item_note,
            crate::clipboard_history::delete_clipboard_history_item,
            crate::clipboard_history::restore_clipboard_history_item,
            crate::clipboard_history::deletion::delete_clipboard_history_items,
            crate::clipboard_history::deletion::restore_clipboard_history_items,
            crate::clipboard_history::edit::edit_clipboard_history_text,
            crate::clipboard_history::edit::undo_clipboard_history_edit,
            crate::clipboard_history::edit_image::save_clipboard_history_image,
            crate::clipboard_history::edit_image::read_clipboard_history_image,
            crate::clipboard_history::pins::set_clipboard_pin_key,
            crate::clipboard_history::pins::set_clipboard_pin_order,
            crate::clipboard_history::expand::set_clipboard_popup_expanded,
            crate::clipboard_history::clear_clipboard_history,
            crate::clipboard_history::storage::dismiss_clipboard_storage_notice,
            crate::clipboard_history::preview_window::show_clipboard_preview,
            crate::clipboard_history::preview_window::hide_clipboard_preview,
            crate::clipboard_history::preview_window::set_clipboard_preview_size,
            crate::clipboard_history::preview_window::resize_clipboard_preview,
            crate::clipboard_history::preview_window::clipboard_preview_has_pointer,
            crate::clipboard_history::preview_window::set_clipboard_preview_editing,
            crate::clipboard_history::actions::paste_clipboard_text,
            crate::clipboard_history::actions::add_clipboard_history_text,
            crate::clipboard_history::actions::pause_clipboard_capture,
            crate::clipboard_history::actions::resume_clipboard_capture,
            crate::clipboard_history::actions::ignore_next_clipboard_copy,
            crate::clipboard_history::actions::convert_chinese_text,
            crate::clipboard_history::actions::read_clipboard_image_qr,
            crate::clipboard_history::actions::read_clipboard_image_ocr,
            crate::clipboard_history::actions::read_clipboard_image_words,
            crate::clipboard_history::actions::get_clipboard_link_preview,
            crate::clipboard_history::links::get_clipboard_links,
            crate::clipboard_history::links::add_clipboard_link,
            crate::clipboard_history::links::remove_clipboard_link,
            crate::clipboard_history::links::move_clipboard_link,
            crate::clipboard_history::links::set_clipboard_link_settings,
            crate::clipboard_history::links::export_clipboard_links,
            crate::clipboard_history::links::import_clipboard_links,
        ] $($rest)*)
    };
}
pub(crate) use tauri_commands;
