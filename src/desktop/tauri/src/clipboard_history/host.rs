use plugin_base::{host_service, ServeError};
use serde::Serialize;
use std::sync::{
    atomic::{AtomicBool, Ordering},
    Mutex, OnceLock,
};
use std::time::{SystemTime, UNIX_EPOCH};
use tauri::AppHandle;

use super::plugin_view::{image_of, max_bytes_of, size_of, text_items_with_rich, ClipboardImage, ClipboardText, DEFAULT_LIMIT, MAX_LIMIT};
use super::{actions, popup, service, switched_on, ClipboardHistoryItem, ClipboardHistoryItemKind, ClipboardHistoryState};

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

const CAPTURED_HOST_EVENT: &str = "clipboard.captured";
const CHANGED_HOST_EVENT: &str = "clipboard.changed";

#[derive(Debug, Clone, PartialEq, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub(crate) struct ClipboardWatchResult {
    watching: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub(super) struct ClipboardChanged {
    at: i64,
    #[serde(skip_serializing_if = "Option::is_none")]
    count: Option<usize>,
    #[serde(skip_serializing_if = "Option::is_none")]
    latest_id: Option<String>,
}

fn unix_millis() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|duration| duration.as_millis() as i64)
        .unwrap_or_default()
}

pub(super) fn is_watching_changed() -> bool {
    WATCHING_CHANGED.load(Ordering::Relaxed)
}

pub(crate) fn on_host_disconnected() {
    WATCHING_CHANGED.store(false, Ordering::SeqCst);
}

pub(super) fn announce_changed_from_state(state: &Mutex<ClipboardHistoryState>) {
    if !is_watching_changed() {
        return;
    }
    let (count, latest_id) = match state.try_lock() {
        Ok(guard) => {
            let visible = guard.items.iter().filter(|item| !item.private);
            let count = visible.clone().count();
            let latest_id = visible.max_by_key(|item| item.copied_at).map(|item| item.id.clone());
            (Some(count), latest_id)
        }
        Err(_) => (None, None),
    };
    let event = ClipboardChanged { at: unix_millis(), count, latest_id };
    if let Ok(data) = serde_json::to_value(event) {
        crate::plugin_kernel::emit_to_host(CHANGED_HOST_EVENT, data);
    }
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub(super) struct ClipboardCaptured {
    id: String,
    kind: ClipboardHistoryItemKind,
    copied_at: i64,
    bytes: u64,
    files: usize,
    masked: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    source: Option<String>,
}

pub(super) fn captured_event(item: &ClipboardHistoryItem) -> Option<ClipboardCaptured> {
    if item.private || item.from_sync {
        return None;
    }
    let bytes = match item.kind {
        ClipboardHistoryItemKind::Text => item.text.as_ref().map_or(0, |text| text.len() as u64),
        ClipboardHistoryItemKind::Image => item.image.as_ref().map_or(0, |image| image.byte_size),
        ClipboardHistoryItemKind::Files => 0,
    };
    Some(ClipboardCaptured {
        id: item.id.clone(),
        kind: item.kind.clone(),
        copied_at: item.copied_at,
        bytes,
        files: item.files.as_ref().map_or(0, Vec::len),
        masked: item.masked,
        source: item.source.as_ref().map(|source| source.name.clone()),
    })
}

pub(super) fn announce_captured(event: Option<ClipboardCaptured>) {
    if let Some(data) = event.and_then(|event| serde_json::to_value(event).ok()) {
        crate::plugin_kernel::emit_to_host(CAPTURED_HOST_EVENT, data);
    }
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

pub(super) fn limit_of(limit: Option<u32>) -> Result<usize, ServeError> {
    match limit.map(usize::try_from) {
        None => Ok(DEFAULT_LIMIT),
        Some(Ok(limit)) if (1..=MAX_LIMIT).contains(&limit) => Ok(limit),
        Some(_) => Err(ServeError::bad_params("clipboard.history", format!("limit must be a whole number from 1 to {MAX_LIMIT}"))),
    }
}

fn snapshot_items() -> Result<Vec<ClipboardHistoryItem>, ServeError> {
    service().and_then(|service| service.snapshot()).map(|snapshot| snapshot.items).map_err(|error| ServeError::new("failed", error))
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
    use super::{captured_event, copy_text_of, limit_of, paste_text_of, DEFAULT_LIMIT, MAX_LIMIT};
    use crate::clipboard_history::ClipboardHistoryItem;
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
    fn the_host_methods_are_registered_with_the_plugin_host() {
        let serve = plugin_base::Serve::registered().unwrap_or_default();
        let names = serve.names();
        for method in ["clipboard.history", "clipboard.image", "clipboard.copyText", "clipboard.pasteText", "clipboard.watch"] {
            assert!(names.contains(&method), "{method} is not registered");
        }
    }

    #[test]
    fn the_captured_event_says_what_was_copied_but_never_the_content() {
        let entry = |extra: serde_json::Value| -> ClipboardHistoryItem {
            let mut value = serde_json::json!({ "id": "a", "kind": "text", "hash": "h", "createdAt": 1, "copiedAt": 7, "preview": "p", "text": "secret-ish", "image": null, "source": { "path": "/a/Notes.app", "name": "Notes" } });
            if let (Some(target), Some(more)) = (value.as_object_mut(), extra.as_object()) {
                target.extend(more.clone());
            }
            serde_json::from_value(value).expect("item")
        };
        let event = serde_json::to_value(captured_event(&entry(serde_json::json!({})))).expect("json");
        assert_eq!(event, serde_json::json!({ "id": "a", "kind": "text", "copiedAt": 7, "bytes": 10, "files": 0, "masked": false, "source": "Notes" }));
        assert!(!event.to_string().contains("secret"));
        assert!(captured_event(&entry(serde_json::json!({ "private": true }))).is_none());
        assert!(captured_event(&entry(serde_json::json!({ "fromSync": true }))).is_none());
    }
}
