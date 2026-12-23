use serde::Serialize;

use super::{super::ClipboardHistoryItemKind, HistoryState};

pub const RECENT_LIMIT: usize = 30;
pub const RECENT_PREVIEW_CHARS: usize = 200;

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ClipboardRecentItem {
    pub id: String,
    pub kind: ClipboardHistoryItemKind,
    pub preview: String,
    pub files: usize,
    pub copied_at: i64,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ClipboardRecent {
    pub conceal: bool,
    pub items: Vec<ClipboardRecentItem>,
}

impl HistoryState {
    pub fn recent(&self) -> ClipboardRecent {
        let conceal = self.settings.hide_from_capture;
        let items = self
            .items
            .iter()
            .take(RECENT_LIMIT)
            .map(|item| {
                let source = if item.preview.is_empty() { item.text.as_deref().unwrap_or_default() } else { &item.preview };
                ClipboardRecentItem {
                    id: item.id.clone(),
                    kind: item.kind.clone(),
                    preview: if conceal { String::new() } else { source.chars().take(RECENT_PREVIEW_CHARS).collect() },
                    files: item.files.as_ref().map_or(0, Vec::len),
                    copied_at: item.copied_at,
                }
            })
            .collect();
        ClipboardRecent { conceal, items }
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::{HistoryState, RECENT_LIMIT, RECENT_PREVIEW_CHARS};
    use crate::clipboard_history::ClipboardHistoryItem;

    fn item(index: usize, preview: &str, text: &str) -> ClipboardHistoryItem {
        serde_json::from_value(json!({
            "id": format!("item-{index}"),
            "kind": "text",
            "hash": format!("hash-{index}"),
            "createdAt": index,
            "copiedAt": index,
            "preview": preview,
            "text": text,
            "image": null,
        }))
        .expect("item")
    }

    #[test]
    fn only_the_first_items_leave_and_without_their_full_text() {
        let long = "长".repeat(RECENT_PREVIEW_CHARS + 50);
        let mut items: Vec<_> = (0..RECENT_LIMIT + 5).map(|index| item(index, &long, &long)).collect();
        items[1] = item(1, "", "only the text is there");
        let state = HistoryState { items, ..HistoryState::default() };

        let recent = state.recent();

        assert_eq!(recent.items.len(), RECENT_LIMIT);
        assert_eq!(recent.items[0].preview.chars().count(), RECENT_PREVIEW_CHARS);
        assert_eq!(recent.items[1].preview, "only the text is there");
        assert!(!recent.conceal);
    }

    #[test]
    fn hiding_from_screen_sharing_sends_no_content() {
        let mut state = HistoryState { items: vec![item(0, "a private line", "a private line")], ..HistoryState::default() };
        state.settings.hide_from_capture = true;

        let recent = state.recent();

        assert!(recent.conceal);
        assert_eq!(recent.items[0].id, "item-0");
        let sent = serde_json::to_string(&recent).expect("json");
        assert!(!sent.contains("private"), "{sent}");
    }
}
