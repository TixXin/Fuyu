use super::{ClipboardHistoryItem, ClipboardHistoryItemKind, ClipboardSource};
#[cfg(test)]
use super::settings::PrivacySettings;

pub const FORGET_WINDOW_MS: i64 = 2 * 60 * 1000;
const MINUTE_MS: i64 = 60 * 1000;
pub const OTHER_DEVICE_PATH: &str = "fuyu:other-device";

pub const LAN_DEVICE_PATH: &str = "fuyu:lan-device";

pub fn lan_device_source(name: &str) -> ClipboardSource {
    ClipboardSource {
        path: LAN_DEVICE_PATH.to_string(),
        name: name.to_string(),
    }
}

pub fn other_device_source() -> ClipboardSource {
    ClipboardSource {
        path: OTHER_DEVICE_PATH.to_string(),
        name: "Other device".to_string(),
    }
}

pub fn should_forget(item: &ClipboardHistoryItem, last_capture_hash: Option<&str>, now: i64) -> bool {
    let age = now.saturating_sub(item.created_at);
    !item.favorite
        && last_capture_hash == Some(item.hash.as_str())
        && (0..=FORGET_WINDOW_MS).contains(&age)
}

pub fn secret_expired(item: &ClipboardHistoryItem, expiry_minutes: u32, now: i64) -> bool {
    expiry_minutes > 0
        && (item.private || (item.masked && !matches!(item.kind, ClipboardHistoryItemKind::Image | ClipboardHistoryItemKind::Files)))
        && !item.favorite
        && now.saturating_sub(item.copied_at) >= i64::from(expiry_minutes) * MINUTE_MS
}

pub fn retention_cutoff(retention_days: u32, now: i64) -> Option<i64> {
    (retention_days > 0).then(|| now.saturating_sub(i64::from(retention_days) * 24 * 60 * MINUTE_MS))
}

pub fn past_retention(item: &ClipboardHistoryItem, cutoff: Option<i64>) -> bool {
    cutoff.is_some_and(|cutoff| !item.favorite && item.copied_at < cutoff)
}

pub fn cap_text(mut text: String, html: Option<String>, limit: usize) -> (String, Option<String>, bool) {
    if limit == 0 {
        return (text, html, false);
    }
    let html = html.filter(|html| html.len() <= limit);
    if text.len() <= limit {
        return (text, html, false);
    }
    let mut end = limit;
    while end > 0 && !text.is_char_boundary(end) {
        end -= 1;
    }
    text.truncate(end);
    (text, None, true)
}

#[cfg(test)]
#[path = "privacy_tests.rs"]
mod tests;
