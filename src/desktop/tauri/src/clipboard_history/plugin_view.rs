use serde::Serialize;
use serde_json::{json, Value};

use super::{service, ClipboardHistoryItem, ClipboardHistoryItemKind};

pub(super) const DEFAULT_LIMIT: usize = 20;
pub(super) const MAX_LIMIT: usize = 50;
const MAX_TEXT_CHARS: usize = 4000;

#[derive(Debug, Clone, PartialEq, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub(crate) struct ClipboardText {
    id: String,
    text: String,
    truncated: bool,
    #[cfg_attr(test, ts(type = "number"))]
    copied_at: i64,
    favorite: bool,
    masked: bool,
}

fn readable_snapshot() -> Result<super::ClipboardHistorySnapshot, (u16, String)> {
    let snapshot = service().map_err(|error| (503, error))?.snapshot().map_err(|error| (500, error))?;
    if !snapshot.settings.local_api_read {
        return Err((403, "Reading the clipboard history is off in Fuyu settings (Clipboard, Local API).".into()));
    }
    if !snapshot.settings.enabled {
        return Err((409, "Clipboard history is switched off.".into()));
    }
    Ok(snapshot)
}

const MAX_SUMMARY_CHARS: usize = 200;

pub(crate) fn local_api_entry_summary(id: &str) -> Result<String, (u16, String)> {
    let snapshot = readable_snapshot()?;
    let item = snapshot.items.iter().find(|item| item.id == id).ok_or_else(|| (404, "That clipboard entry is gone.".to_string()))?;
    Ok(item.preview.chars().take(MAX_SUMMARY_CHARS).collect())
}

pub(crate) fn local_api_change(id: &str, action: &str) -> Result<(), (u16, String)> {
    let snapshot = readable_snapshot()?;
    let item = snapshot.items.iter().find(|item| item.id == id).ok_or_else(|| (404, "That clipboard entry is gone.".to_string()))?;
    let service = service().map_err(|error| (503, error))?;
    let done = match action {
        "copy" => service.copy_item(id),
        "pin" | "unpin" if item.favorite == (action == "pin") => return Ok(()),
        "pin" | "unpin" => service.toggle_favorite(id),
        "delete" => service.delete_items(&[id.to_string()]),
        other => return Err((400, format!("Unknown action \"{other}\". Use copy, pin, unpin or delete."))),
    };
    done.map(|_| ()).map_err(|error| (500, error))
}

pub(crate) fn local_api_history(params: &Value) -> Result<Value, (u16, String)> {
    let snapshot = readable_snapshot()?;
    let limit = params.get("limit").and_then(Value::as_u64).and_then(|limit| usize::try_from(limit).ok()).filter(|&limit| limit > 0).unwrap_or(DEFAULT_LIMIT).min(MAX_LIMIT);
    Ok(json!({ "items": text_items(&snapshot.items, limit, true) }))
}

fn format_text_item(item: &ClipboardHistoryItem, hide_masked: bool) -> ClipboardText {
    let text = if hide_masked && item.masked {
        item.preview.as_str()
    } else {
        item.text.as_deref().unwrap_or_default()
    };
    let truncated = text.chars().count() > MAX_TEXT_CHARS;
    ClipboardText {
        id: item.id.clone(),
        text: if truncated { text.chars().take(MAX_TEXT_CHARS).collect::<String>() } else { text.to_string() },
        truncated,
        copied_at: item.copied_at,
        favorite: item.favorite,
        masked: item.masked,
    }
}

pub(super) fn text_items(items: &[ClipboardHistoryItem], limit: usize, hide_masked: bool) -> Vec<ClipboardText> {
    let mut texts: Vec<&ClipboardHistoryItem> = items
        .iter()
        .filter(|item| item.kind == ClipboardHistoryItemKind::Text && item.text.is_some())
        .collect();
    texts.sort_by_key(|item| std::cmp::Reverse(item.copied_at));
    texts
        .into_iter()
        .take(limit)
        .map(|item| format_text_item(item, hide_masked))
        .collect()
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::{text_items, ClipboardHistoryItem, MAX_TEXT_CHARS};

    fn item(id: &str, kind: &str, copied_at: i64, text: Option<String>) -> ClipboardHistoryItem {
        serde_json::from_value(json!({
            "id": id, "kind": kind, "hash": id, "createdAt": 0, "copiedAt": copied_at,
            "preview": "p", "text": text, "image": null
        }))
        .expect("item")
    }

    #[test]
    fn plugins_get_newest_text_items_without_images() {
        let items = vec![
            item("old", "text", 1, Some("old".into())),
            item("img", "image", 9, None),
            item("new", "text", 5, Some("x".repeat(MAX_TEXT_CHARS + 10))),
        ];
        let seen = text_items(&items, 10, false);
        assert_eq!(seen.iter().map(|item| item.id.as_str()).collect::<Vec<_>>(), vec!["new", "old"]);
        assert!(seen[0].truncated);
        assert_eq!(seen[0].text.chars().count(), MAX_TEXT_CHARS);
        assert!(!seen[1].truncated);
        assert_eq!(text_items(&items, 1, false).len(), 1);
    }

    #[test]
    fn masked_items_keep_their_flag_and_hide_the_text() {
        let mut secret = item("pw", "text", 3, Some("hunter2".into()));
        secret.masked = true;
        let seen = text_items(&[secret, item("plain", "text", 2, Some("hi".into()))], 10, true);
        assert!(seen[0].masked);
        assert_eq!(seen[0].text, "p");
        assert!(!seen[1].masked);
    }
}
