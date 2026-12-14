use serde::Serialize;

use super::super::{current_unix_millis, ClipboardHistoryItem, ClipboardHistoryItemKind};
use super::HistoryState;

pub const CAPTURED_HOST_EVENT: &str = "clipboard.captured";
pub const CHANGED_HOST_EVENT: &str = "clipboard.changed";

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ClipboardChanged {
    at: i64,
    #[serde(skip_serializing_if = "Option::is_none")]
    count: Option<usize>,
    #[serde(skip_serializing_if = "Option::is_none")]
    latest_id: Option<String>,
}

pub fn changed_event(state: Option<&HistoryState>) -> ClipboardChanged {
    let (count, latest_id) = match state {
        Some(state) => {
            let visible = state.items.iter().filter(|item| !item.private);
            let count = visible.clone().count();
            let latest_id = visible.max_by_key(|item| item.copied_at).map(|item| item.id.clone());
            (Some(count), latest_id)
        }
        None => (None, None),
    };
    ClipboardChanged { at: current_unix_millis(), count, latest_id }
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ClipboardCaptured {
    id: String,
    kind: ClipboardHistoryItemKind,
    copied_at: i64,
    bytes: u64,
    files: usize,
    masked: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    source: Option<String>,
}

pub fn captured_event(item: &ClipboardHistoryItem) -> Option<ClipboardCaptured> {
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

#[cfg(test)]
mod tests {
    use super::captured_event;
    use crate::clipboard_history::ClipboardHistoryItem;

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
