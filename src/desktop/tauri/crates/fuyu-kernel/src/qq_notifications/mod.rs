use fuyu_base::user_error::UserError;
use serde::Serialize;

pub mod history;

#[cfg(test)]
mod tests;

use crate::toast_notifications::ToastItem;
use history::NotificationBuffer;

#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct QQNotification {
    pub id: String,
    pub title: String,
    pub body: String,
    pub created_at: i64,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub unread: Option<u32>,
}

#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum NotificationStatus {
    Disabled,
    Waiting,
    Listening,
    PermissionDenied,
    PermissionRequired,
    Error,
}

#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct NotificationSnapshot {
    pub revision: u64,
    pub enabled: bool,
    pub status: NotificationStatus,
    pub items: Vec<QQNotification>,
    pub error: Option<UserError>,
}

impl Default for NotificationSnapshot {
    fn default() -> Self {
        Self {
            revision: 0,
            enabled: false,
            status: NotificationStatus::Disabled,
            items: Vec::new(),
            error: None,
        }
    }
}

#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct NotificationEvent {
    pub snapshot: NotificationSnapshot,
    pub newest_id: Option<String>,
    pub window_visible: bool,
}

#[derive(Default)]
pub struct MonitorState {
    pub snapshot: NotificationSnapshot,
    pub generation: u64,
    pub buffer: NotificationBuffer,
    pub auto_clear: bool,
}

impl MonitorState {
    pub fn forget_seen(&mut self, at: i64) -> bool {
        if !self.snapshot.enabled || !self.auto_clear {
            return false;
        }
        let before = self.buffer.items.len();
        self.buffer.items.retain(|item| item.created_at > at);
        if self.buffer.items.len() == before {
            return false;
        }
        self.snapshot.items = self.buffer.items.clone();
        self.snapshot.revision += 1;
        true
    }
}

pub fn notification_diagnostics(snapshot: &NotificationSnapshot) -> serde_json::Value {
    serde_json::json!({
        "enabled": snapshot.enabled,
        "status": snapshot.status,
        "error": snapshot.error,
        "itemCount": snapshot.items.len(),
    })
}

const DIAGNOSTICS: [(&str, &str); 3] = [
    (
        "Fuyu QQ notification diagnostic",
        "Local channel test; this is not a chat message.",
    ),
    (
        "FocuSD QQ notification diagnostic",
        "Local channel test; this is not a chat message.",
    ),
    ("FocuSD QQ 通知诊断", "这是本机通道测试，不是聊天消息。"),
];

pub fn is_diagnostic(parts: &[String]) -> bool {
    parts.first().is_some_and(|title| {
        DIAGNOSTICS
            .iter()
            .any(|(known, body)| title == known && parts.iter().any(|part| part == body))
    })
}

pub fn from_toast_item(item: ToastItem) -> Option<QQNotification> {
    if is_diagnostic(&item.texts) {
        return None;
    }
    let title = item
        .texts
        .first()
        .filter(|text| !text.trim().is_empty())
        .cloned()
        .unwrap_or_else(|| "QQ".into());
    let body = item
        .texts
        .iter()
        .skip(1)
        .cloned()
        .collect::<Vec<_>>()
        .join("\n");
    Some(QQNotification {
        id: format!("QQ:{}:{}", item.id, item.ticks),
        title: title.chars().take(120).collect(),
        body: body.chars().take(4000).collect(),
        created_at: item.created_at,
        unread: None,
    })
}
