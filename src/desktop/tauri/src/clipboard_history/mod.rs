pub(crate) mod actions;
mod background;
mod bitmap;
pub(crate) mod clipboard_io;
pub(crate) mod concealed;
mod copy_notice;
pub(crate) mod deletion;
pub(crate) mod edit;
pub(crate) mod edit_image;
pub(crate) mod expand;
pub(crate) mod drag;
#[cfg_attr(target_os = "macos", path = "hotkey_macos.rs")]
mod hotkey;
pub(crate) mod host;
mod link_guard;
pub(crate) mod links;
mod link_preview;
pub(crate) mod image_protocol;
#[cfg_attr(target_os = "macos", path = "listener_macos.rs")]
mod listener;
#[cfg(windows)]
mod open_trace;
pub(crate) mod pins;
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
pub(crate) mod storage;
#[cfg_attr(target_os = "macos", path = "system_macos.rs")]
mod system;
mod workers;

use fuyu_kernel::clipboard_history::{capture_pause, command_text, file_image, persist, plugin_view, secrets, store};
use fuyu_kernel::clipboard_history::{
    current_unix_millis,
    history::{HistoryCore, HistoryHost},
    transfer::ImportReport,
};
use fuyu_kernel::runtime::{KernelEnv, KernelHooks};
use serde::Deserialize;
use std::{
    fs,
    sync::{Arc, Mutex, OnceLock},
    time::{Duration, Instant},
};
use tauri::{AppHandle, Manager};

use store::{HISTORY_FILE_NAME, IMAGE_DIRECTORY_NAME};

pub(crate) use fuyu_kernel::clipboard_history::item::{ClipboardHistoryImage, ClipboardHistoryItem, ClipboardHistoryItemKind};
pub(crate) use fuyu_kernel::clipboard_history::history::{ClipboardHistorySnapshot, ClipboardRecent};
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
pub(crate) use links::links_for_sync;
pub(crate) use popup::WINDOW_LABEL as POPUP_WINDOW_LABEL;
pub(crate) use storage::settle_for_backup as settle_clipboard_history_for_backup;

pub(crate) const PLUGIN_ID: &str = "clipboard";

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

pub(crate) fn clipboard_marked_private() -> bool {
    system::is_marked_private()
}

pub(crate) fn clipboard_capture_suspended() -> bool {
    CAPTURE_SUSPENDED_UNTIL
        .lock()
        .ok()
        .and_then(|slot| *slot)
        .is_some_and(|until| Instant::now() < until)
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

struct ClipboardHistoryService {
    app: AppHandle,
    core: Arc<HistoryCore>,
}

struct ShellHooks;

impl KernelHooks for ShellHooks {
    fn notify_sync_change(&self) {
        crate::sync::notify_local_change();
    }
}

struct ShellHost;

impl HistoryHost for ShellHost {
    fn watching_changes(&self) -> bool {
        host::is_watching_changed()
    }
}

fn kernel_env() -> KernelEnv {
    crate::todos::shell_env(Arc::new(ShellHooks))
}

#[tauri::command]
pub fn get_clipboard_history() -> Result<ClipboardHistorySnapshot, String> {
    history()?.snapshot()
}

#[tauri::command]
pub fn get_clipboard_recent() -> Result<ClipboardRecent, String> {
    history()?.recent()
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
    history()?.save_snippet(id.as_deref(), &title, &text)
}

#[tauri::command]
pub fn delete_clipboard_snippet(id: String) -> Result<ClipboardHistorySnapshot, String> {
    history()?.delete_snippet(&id)
}

#[tauri::command]
pub async fn paste_clipboard_snippet(app: AppHandle, id: String) -> Result<(), String> {
    workers::run_blocking(move || {
        let text = history()?.snippet_text(&id, clipboard_io::read_clipboard_text)?;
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
    tauri::async_runtime::spawn_blocking(|| history()?.export(crate::system::downloads_dir()))
        .await
        .map_err(|error| crate::user_error::UserError::new("internal", "Something went wrong inside the island.").detail(error))?
}

#[tauri::command]
pub async fn import_clipboard_history(content: String) -> Result<ImportReport, crate::user_error::UserError> {
    tauri::async_runtime::spawn_blocking(move || history()?.import(&content))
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
    let mut settings = service.core.snapshot()?.settings;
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
    history().and_then(HistoryCore::snapshot).map(|snapshot| snapshot.settings.popup_pinned).unwrap_or(false)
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
    history()?.toggle_favorite(&id)
}

#[tauri::command]
pub fn set_clipboard_history_item_note(
    id: String,
    note: String,
) -> Result<ClipboardHistorySnapshot, String> {
    history()?.set_note(&id, &note)
}

#[tauri::command]
pub fn delete_clipboard_history_item(id: String) -> Result<ClipboardHistorySnapshot, String> {
    history()?.delete_items(&[id])
}

#[tauri::command]
pub fn restore_clipboard_history_item(id: String) -> Result<ClipboardHistorySnapshot, String> {
    history()?.restore_items(&[id])
}

#[tauri::command]
pub async fn clear_clipboard_history() -> Result<ClipboardHistorySnapshot, String> {
    workers::run_blocking(|| history()?.clear()).await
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

    let service = ClipboardHistoryService {
        app: app.clone(),
        core: HistoryCore::new(kernel_env(), Arc::new(ShellHost), history_path, image_dir, persist::PERSIST_DEBOUNCE),
    };

    let _ = CLIPBOARD_HISTORY.set(service);
    background::register(app);
    host::init(app);
    if let Some(svc) = CLIPBOARD_HISTORY.get() {
        let _ = std::thread::Builder::new().name("clipboard-history-load".into()).spawn(move || {
            let stored_enabled = svc.core.ensure_loaded();
            svc.core.fill_file_images(None);
            background::migrate_switch(stored_enabled);
            background::mirror(switched_on());
            svc.core.emit_changed();
        });
    }
    Ok(())
}

pub(super) fn flush() {
    if let Some(svc) = CLIPBOARD_HISTORY.get() {
        if let Err(error) = svc.core.flush() {
            eprintln!("failed to flush clipboard history: {error}");
        }
    }
}

pub(crate) fn shutdown() {
    if let Some(svc) = CLIPBOARD_HISTORY.get() {
        svc.core.shutdown();
    }
}

pub(crate) fn switched_on() -> bool {
    crate::plugin_kernel::builtins::is_enabled(PLUGIN_ID)
}

pub(super) fn is_loaded() -> bool {
    CLIPBOARD_HISTORY.get().is_some_and(|svc| svc.core.is_loaded())
}

fn service() -> Result<&'static ClipboardHistoryService, String> {
    let svc = CLIPBOARD_HISTORY
        .get()
        .ok_or_else(|| "Clipboard history service is not initialized.".to_string())?;
    let _ = svc.core.ensure_loaded();
    Ok(svc)
}

fn history() -> Result<&'static HistoryCore, String> {
    Ok(&service()?.core)
}

pub(crate) fn history_for_sync() -> Result<Arc<HistoryCore>, String> {
    service().map(|service| Arc::clone(&service.core))
}

pub(crate) fn history_for_local_api() -> Result<&'static HistoryCore, String> {
    history()
}

pub(crate) fn copy_for_local_api(id: &str) -> Result<(), String> {
    service()?.copy_item(id).map(|_| ())
}

#[cfg(windows)]
pub(crate) fn coexist_refresh() {
    hotkey::request_hotkey_refresh();
}

macro_rules! tauri_commands {
    ($next:ident [$($done:tt)*] $($rest:tt)*) => {
        $next!([$($done)*
            crate::clipboard_history::get_clipboard_history,
            crate::clipboard_history::get_clipboard_recent,
            crate::clipboard_history::concealed::copy_concealed_text,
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
