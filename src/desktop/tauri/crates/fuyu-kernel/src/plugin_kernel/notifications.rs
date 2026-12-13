use std::collections::{BTreeMap, VecDeque};

use plugin_base::ServeError;
use serde::{Deserialize, Serialize};

use super::system_control_grants::valid_plugin_id;

pub const ACTION_EVENT: &str = "notifications.action";
pub const MUTES_FILE_NAME: &str = "notification-plugin-mutes.json";
pub const MUTES_CHANGED_EVENT: &str = "notification-plugin-mutes-changed";
pub const TAG_PREFIX: &str = "fuyu-plugin-";
pub const GROUP: &str = "plugins";
pub const MAX_ACTIONS: usize = 3;
pub const REMINDERS_OWNER: &str = "@reminders";
const MAX_ID: usize = 64;
pub const MAX_TITLE: usize = 200;
pub const MAX_BODY: usize = 1000;
const MAX_ACTION_TITLE: usize = 40;
const KEPT_TAGS: usize = 256;
pub const RATE_LIMIT_MAX: usize = 20;
const RATE_LIMIT_WINDOW_MS: i64 = 60_000;

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[cfg_attr(feature = "ts-rs", derive(ts_rs::TS))]
pub struct NotificationButton {
    pub id: String,
    pub title: String,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[cfg_attr(feature = "ts-rs", derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub struct HostNotificationPermissions {
    pub granted: bool,
    pub os_ready: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[cfg_attr(feature = "ts-rs", derive(ts_rs::TS))]
pub struct HostNotificationShown {
    pub id: String,
    pub shown: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[cfg_attr(feature = "ts-rs", derive(ts_rs::TS))]
pub struct HostNotificationClosed {
    pub closed: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Toast {
    pub tag: String,
    pub title: String,
    pub body: String,
    pub actions: Vec<NotificationButton>,
    pub silent: bool,
}

pub fn tag_of(plugin_id: &str, id: &str) -> String {
    let mut hash: u64 = 0xcbf2_9ce4_8422_2325;
    for byte in plugin_id.bytes().chain([0]).chain(id.bytes()) {
        hash ^= u64::from(byte);
        hash = hash.wrapping_mul(0x0100_0000_01b3);
    }
    format!("{TAG_PREFIX}{hash:016x}")
}

pub fn valid_id(id: &str) -> bool {
    let mut chars = id.chars();
    id.len() <= MAX_ID
        && chars.next().is_some_and(|first| first.is_ascii_alphanumeric())
        && chars.all(|ch| ch.is_ascii_alphanumeric() || matches!(ch, '.' | '_' | ':' | '-'))
}

pub fn check_toast(id: &str, title: &str, body: &str, actions: &[NotificationButton]) -> Result<(), &'static str> {
    if !valid_id(id) {
        return Err("The notification id must be 1-64 letters, digits, '.', '_', ':' or '-'.");
    }
    if title.trim().is_empty() || title.chars().count() > MAX_TITLE {
        return Err("The notification title must be 1-200 characters.");
    }
    if body.chars().count() > MAX_BODY {
        return Err("The notification body is longer than 1000 characters.");
    }
    if actions.len() > MAX_ACTIONS {
        return Err("A notification takes at most 3 actions.");
    }
    for (index, action) in actions.iter().enumerate() {
        if !valid_id(&action.id) || actions[..index].iter().any(|other| other.id == action.id) {
            return Err("Each action needs its own id of 1-64 letters, digits, '.', '_', ':' or '-'.");
        }
        if action.title.trim().is_empty() || action.title.chars().count() > MAX_ACTION_TITLE {
            return Err("Each action title must be 1-40 characters.");
        }
    }
    Ok(())
}

fn escape_xml(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    for ch in input.chars() {
        match ch {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&apos;"),
            other => out.push(other),
        }
    }
    out
}

pub fn toast_xml(toast: &Toast) -> String {
    let body = if toast.body.is_empty() { String::new() } else { format!("<text>{}</text>", escape_xml(&toast.body)) };
    let actions = if toast.actions.is_empty() {
        String::new()
    } else {
        let buttons: String = toast
            .actions
            .iter()
            .map(|action| {
                format!(
                    "<action content=\"{}\" arguments=\"action:{}\" activationType=\"foreground\"/>",
                    escape_xml(&action.title),
                    escape_xml(&action.id)
                )
            })
            .collect();
        format!("<actions>{buttons}</actions>")
    };
    let audio = if toast.silent { "<audio silent=\"true\"/>" } else { "" };
    format!(
        "<toast><visual><binding template=\"ToastGeneric\"><text>{}</text>{body}</binding></visual>{actions}{audio}</toast>",
        escape_xml(&toast.title)
    )
}

pub fn action_of_arguments(arguments: &str) -> Option<String> {
    arguments.strip_prefix("action:").filter(|id| valid_id(id)).map(str::to_owned)
}

#[derive(Debug, Default)]
pub struct ShownTags {
    tags: VecDeque<(String, String, String)>,
}

impl ShownTags {
    pub const fn new() -> Self {
        Self { tags: VecDeque::new() }
    }

    pub fn remember(&mut self, tag: &str, plugin_id: &str, id: &str) {
        self.forget(tag);
        if self.tags.len() >= KEPT_TAGS {
            self.tags.pop_front();
        }
        self.tags.push_back((tag.to_owned(), plugin_id.to_owned(), id.to_owned()));
    }

    pub fn lookup(&self, tag: &str) -> Option<(String, String)> {
        self.tags.iter().find(|(kept, _, _)| kept == tag).map(|(_, plugin, id)| (plugin.clone(), id.clone()))
    }

    pub fn forget(&mut self, tag: &str) {
        self.tags.retain(|(kept, _, _)| kept != tag);
    }
}

#[derive(Debug, Default)]
pub struct ShowRates {
    calls: BTreeMap<String, VecDeque<i64>>,
}

impl ShowRates {
    pub const fn new() -> Self {
        Self { calls: BTreeMap::new() }
    }

    pub fn allow(&mut self, plugin_id: &str, now_ms: i64) -> bool {
        let cutoff = now_ms.saturating_sub(RATE_LIMIT_WINDOW_MS);
        let window = self.calls.entry(plugin_id.to_owned()).or_default();
        while window.front().is_some_and(|at| *at < cutoff) {
            window.pop_front();
        }
        if window.len() >= RATE_LIMIT_MAX {
            return false;
        }
        window.push_back(now_ms);
        true
    }
}

pub fn require_plugin_id(plugin_id: &str) -> Result<&str, ServeError> {
    let trimmed = plugin_id.trim();
    if valid_plugin_id(trimmed) {
        Ok(trimmed)
    } else {
        Err(ServeError::new("forbidden", "A valid plugin id is required."))
    }
}

pub fn authorize_window(label: &str) -> Result<(), String> {
    if label == "settings" || label == "main" {
        Ok(())
    } else {
        Err("This window is not allowed to manage plugin notifications.".to_owned())
    }
}

#[cfg(test)]
#[path = "notifications_tests.rs"]
mod tests;
