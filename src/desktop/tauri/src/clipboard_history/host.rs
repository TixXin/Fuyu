use fuyu_kernel::clipboard_history::history::HistoryCore;
use fuyu_kernel::clipboard_history::plugin_write::{
    decode_copy_image, entry_id_of, ClipboardCopiedImage, ClipboardFavoriteResult, ClipboardRemoved,
};
use plugin_base::{host_service, ServeError};
use serde::Serialize;
use std::sync::{
    atomic::{AtomicBool, Ordering},
    OnceLock,
};
use std::time::Duration;
use tauri::AppHandle;

use super::plugin_view::{image_of, max_bytes_of, size_of, text_items_with_rich, ClipboardImage, ClipboardText, DEFAULT_LIMIT, MAX_LIMIT};
use super::{actions, clipboard_io, history, popup, service, suspend_clipboard_capture, switched_on, ClipboardHistoryItem};

type Paste = Box<dyn Fn(&str, bool) -> Result<(), String> + Send + Sync>;

static PASTE: OnceLock<Paste> = OnceLock::new();
static WATCHING_CHANGED: AtomicBool = AtomicBool::new(false);

#[derive(Debug, Clone, PartialEq, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub(crate) struct ClipboardTexts {
    items: Vec<ClipboardText>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub(crate) struct ClipboardDone {
    ok: bool,
}

const DONE: ClipboardDone = ClipboardDone { ok: true };

#[derive(Debug, Clone, PartialEq, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub(crate) struct ClipboardWatchResult {
    watching: bool,
}

pub(super) fn is_watching_changed() -> bool {
    WATCHING_CHANGED.load(Ordering::Relaxed)
}

pub(crate) fn on_host_disconnected() {
    WATCHING_CHANGED.store(false, Ordering::SeqCst);
}

pub(super) fn init(app: &AppHandle) {
    let app = app.clone();
    let _ = PASTE.set(Box::new(move |text, enter| popup::paste_text(&app, text, enter)));
}

fn active(on: bool) -> Result<(), ServeError> {
    if on {
        Ok(())
    } else {
        Err(ServeError::new("inactive", "The clipboard plugin is switched off."))
    }
}

fn copy_text_of(on: bool, text: String) -> Result<String, ServeError> {
    active(on)?;
    if text.trim().is_empty() {
        return Err(ServeError::bad_params("clipboard.copyText", "text must be a non-empty string"));
    }
    Ok(text)
}

fn paste_text_of(on: bool, text: String) -> Result<String, ServeError> {
    active(on)?;
    if text.is_empty() {
        return Err(ServeError::bad_params("clipboard.pasteText", "text must be a non-empty string"));
    }
    Ok(text)
}

fn set_favorite_of(on: bool, id: &str) -> Result<&str, ServeError> {
    active(on)?;
    entry_id_of("clipboard.setFavorite", id)
}

fn remove_of(on: bool, id: &str) -> Result<&str, ServeError> {
    active(on)?;
    entry_id_of("clipboard.remove", id)
}

fn copy_image_active(on: bool, data: &str, mime: &str) -> Result<fuyu_kernel::clipboard_history::plugin_write::DecodedCopyImage, ServeError> {
    active(on)?;
    decode_copy_image(data, mime)
}

pub(super) fn limit_of(limit: Option<u32>) -> Result<usize, ServeError> {
    match limit.map(usize::try_from) {
        None => Ok(DEFAULT_LIMIT),
        Some(Ok(limit)) if (1..=MAX_LIMIT).contains(&limit) => Ok(limit),
        Some(_) => Err(ServeError::bad_params("clipboard.history", format!("limit must be a whole number from 1 to {MAX_LIMIT}"))),
    }
}

fn snapshot_items() -> Result<Vec<ClipboardHistoryItem>, ServeError> {
    history().and_then(HistoryCore::snapshot).map(|snapshot| snapshot.items).map_err(|error| ServeError::new("failed", error))
}

fn texts(limit: Option<u32>, images: bool, include_rich: bool) -> Result<ClipboardTexts, ServeError> {
    active(switched_on())?;
    let limit = limit_of(limit)?;
    Ok(ClipboardTexts { items: text_items_with_rich(&snapshot_items()?, limit, true, images, include_rich) })
}

#[host_service("clipboard.history")]
fn history_for_host(limit: Option<u32>, images: Option<bool>, include_rich: Option<bool>) -> Result<ClipboardTexts, ServeError> {
    texts(limit, images.unwrap_or(false), include_rich.unwrap_or(false))
}

#[host_service("clipboard.watch")]
fn watch_for_host(enabled: bool) -> Result<ClipboardWatchResult, ServeError> {
    WATCHING_CHANGED.store(enabled, Ordering::SeqCst);
    Ok(ClipboardWatchResult { watching: enabled })
}

fn image(id: String, size: Option<String>, max_bytes: Option<u64>) -> Result<ClipboardImage, ServeError> {
    active(switched_on())?;
    let size = size_of(size.as_deref())?;
    let max_bytes = max_bytes_of(max_bytes)?;
    image_of(&snapshot_items()?, &id, size, max_bytes)
}

#[host_service("clipboard.image")]
fn image_for_host(id: String, size: Option<String>, max_bytes: Option<u64>) -> Result<ClipboardImage, ServeError> {
    image(id, size, max_bytes)
}

#[host_service("clipboard.copyText")]
async fn copy_text_for_host(text: String) -> Result<ClipboardDone, ServeError> {
    let text = copy_text_of(switched_on(), text)?;
    crate::mail::copy_message_text(text.clone()).await.map_err(|error| ServeError::new("failed", error))?;
    let _ = actions::add_clipboard_history_text(text);
    Ok(DONE)
}

#[host_service("clipboard.pasteText")]
fn paste_text_for_host(text: String, enter: Option<bool>) -> Result<ClipboardDone, ServeError> {
    let text = paste_text_of(switched_on(), text)?;
    let paste = PASTE.get().ok_or_else(|| ServeError::new("failed", "Clipboard paste is not ready yet."))?;
    paste(&text, enter.unwrap_or(false)).map_err(|error| ServeError::new("failed", error))?;
    Ok(DONE)
}

#[host_service("clipboard.copyImage", timeout_ms = 30_000)]
async fn copy_image_for_host(
    data: String,
    mime: String,
    width: Option<u32>,
    height: Option<u32>,
) -> Result<ClipboardCopiedImage, ServeError> {
    let _ = (width, height);
    let on = switched_on();
    let decoded = tauri::async_runtime::spawn_blocking(move || copy_image_active(on, &data, &mime))
        .await
        .map_err(|error| ServeError::new("failed", format!("Failed to join clipboard image decode task: {error}")))??;
    let out_w = decoded.width;
    let out_h = decoded.height;
    let hash = decoded.hash;
    let rgba = decoded.rgba;
    let id = tauri::async_runtime::spawn_blocking(move || -> Result<Option<String>, ServeError> {
        suspend_clipboard_capture(Duration::from_millis(800));
        clipboard_io::write_clipboard_image(out_w as usize, out_h as usize, &rgba)
            .map_err(|error| ServeError::new("failed", error))?;
        let svc = service().map_err(|error| ServeError::new("failed", error))?;
        let capture = clipboard_io::ClipboardCapture::Image {
            hash: hash.clone(),
            width: out_w as usize,
            height: out_h as usize,
            rgba: rgba.into_raw(),
        };
        match svc.insert_capture_id(capture, None, false) {
            Ok(Some(id)) => Ok(Some(id)),
            Ok(None) => Ok(svc.core.find_id_by_hash(&hash)),
            Err(_) => Ok(None),
        }
    })
    .await
    .map_err(|error| ServeError::new("failed", format!("Failed to join clipboard image copy task: {error}")))??;
    Ok(ClipboardCopiedImage { ok: true, id, width: out_w, height: out_h })
}

#[host_service("clipboard.setFavorite")]
fn set_favorite_for_host(id: String, favorite: bool) -> Result<ClipboardFavoriteResult, ServeError> {
    set_favorite_of(switched_on(), &id)?;
    let core = history().map_err(|error| ServeError::new("failed", error))?;
    core.set_favorite_for_plugin(&id, favorite)?;
    Ok(ClipboardFavoriteResult { ok: true, id, favorite })
}

#[host_service("clipboard.remove")]
fn remove_for_host(id: String) -> Result<ClipboardRemoved, ServeError> {
    remove_of(switched_on(), &id)?;
    let core = history().map_err(|error| ServeError::new("failed", error))?;
    core.remove_for_plugin(&id)?;
    Ok(ClipboardRemoved { ok: true, id })
}

#[tauri::command]
pub fn get_clipboard_texts(limit: Option<u32>, images: Option<bool>, include_rich: Option<bool>) -> Result<ClipboardTexts, String> {
    texts(limit, images.unwrap_or(false), include_rich.unwrap_or(false)).map_err(|error| error.to_string())
}

#[tauri::command]
pub async fn get_clipboard_image(id: String, size: Option<String>, max_bytes: Option<u64>) -> Result<ClipboardImage, String> {
    image(id, size, max_bytes).map_err(|error| error.to_string())
}

#[cfg(test)]
mod tests {
    use super::{copy_image_active, copy_text_of, limit_of, paste_text_of, remove_of, set_favorite_of, DEFAULT_LIMIT, MAX_LIMIT};
    use plugin_base::ServeError;

    fn code<T>(result: Result<T, ServeError>) -> Option<String> {
        result.err().map(|error| error.code)
    }

    #[test]
    fn the_history_limit_defaults_and_stays_in_range() {
        assert_eq!(limit_of(None).ok(), Some(DEFAULT_LIMIT));
        assert_eq!(limit_of(Some(1)).ok(), Some(1));
        assert_eq!(limit_of(Some(50)).ok(), Some(MAX_LIMIT));
        assert_eq!(limit_of(Some(0)).err().map(|error| error.code).as_deref(), Some("bad-params"));
        assert!(limit_of(Some(51)).is_err());
    }

    #[test]
    fn copy_and_paste_answer_inactive_while_the_clipboard_plugin_is_off() {
        assert_eq!(code(copy_text_of(false, "hello".into())).as_deref(), Some("inactive"));
        assert_eq!(code(paste_text_of(false, "hello".into())).as_deref(), Some("inactive"));
        assert_eq!(code(copy_text_of(false, String::new())).as_deref(), Some("inactive"));
        assert_eq!(code(copy_image_active(false, "AA==", "image/png")).as_deref(), Some("inactive"));
        assert_eq!(code(set_favorite_of(false, "c-1")).as_deref(), Some("inactive"));
        assert_eq!(code(remove_of(false, "c-1")).as_deref(), Some("inactive"));
    }

    #[test]
    fn copy_text_needs_text_that_is_not_blank() {
        assert_eq!(copy_text_of(true, " hi ".into()).ok().as_deref(), Some(" hi "));
        assert_eq!(code(copy_text_of(true, String::new())).as_deref(), Some("bad-params"));
        assert_eq!(code(copy_text_of(true, " \n\t".into())).as_deref(), Some("bad-params"));
        let message = copy_text_of(true, String::new()).err().map(|error| error.message).unwrap_or_default();
        assert!(message.starts_with("clipboard.copyText"));
    }

    #[test]
    fn paste_text_keeps_whitespace_but_refuses_empty_text() {
        assert_eq!(paste_text_of(true, " ".into()).ok().as_deref(), Some(" "));
        assert_eq!(paste_text_of(true, "line\n".into()).ok().as_deref(), Some("line\n"));
        assert_eq!(code(paste_text_of(true, String::new())).as_deref(), Some("bad-params"));
    }

    #[test]
    fn write_ids_are_checked_before_touching_history() {
        assert_eq!(set_favorite_of(true, "c-1").ok(), Some("c-1"));
        assert_eq!(remove_of(true, "c-1").ok(), Some("c-1"));
        assert_eq!(code(set_favorite_of(true, " ")).as_deref(), Some("bad-params"));
        assert_eq!(code(remove_of(true, "")).as_deref(), Some("bad-params"));
    }

    #[test]
    fn the_host_methods_are_registered_with_the_plugin_host() {
        let serve = plugin_base::Serve::registered().unwrap_or_default();
        let names = serve.names();
        for method in [
            "clipboard.history",
            "clipboard.image",
            "clipboard.copyText",
            "clipboard.pasteText",
            "clipboard.copyImage",
            "clipboard.setFavorite",
            "clipboard.remove",
            "clipboard.watch",
        ] {
            assert!(names.contains(&method), "{method} is not registered");
        }
    }
}
