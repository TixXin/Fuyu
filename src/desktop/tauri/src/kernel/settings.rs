use std::collections::{BTreeMap, BTreeSet};

use serde::{de::DeserializeOwned, Serialize};
use serde_json::{Map, Value};

use super::background::BackgroundSettings;

pub(crate) const LOCALE_KEY: &str = "fuyu-locale";
pub(crate) const SIDE_DOCKS_KEY: &str = "fuyu-side-docks";
pub(crate) const DESKTOP_WIDGETS_KEY: &str = "fuyu-desktop-widgets";
pub(crate) const NOTICE_MUTES_KEY: &str = "fuyu-plugin-notice-mutes";
pub(crate) const CALENDAR_PREFS_KEY: &str = "fuyu-calendar-prefs";
pub(crate) const CALENDAR_EVE_KEY: &str = "fuyu-calendar-eve-reminded";
pub(crate) const INTEGRATION_HEALTH_DISMISSED_KEY: &str = "fuyu-integration-health-dismissed";
pub(crate) const TODO_PREFS_KEY: &str = "fuyu-todo-prefs";
pub(crate) const TODO_SAVE_DIRECTORY_KEY: &str = "fuyu-save-directory";
pub(crate) const AGENT_SOUNDS_KEY: &str = "fuyu-agent-sounds";
pub(crate) const AGENT_PUSH_KEY: &str = "fuyu-agent-push";
pub(crate) const AGENT_APPROVAL_KEY: &str = "fuyu-agent-approval";
pub(crate) const AGENT_SESSION_FILTERS_KEY: &str = "fuyu-agent-session-filters";
pub(crate) const OFFICIAL_RESET_FEED_KEY: &str = "fuyu-official-reset-feed";
pub(crate) const MAIL_SETTINGS_KEY: &str = "fuyu-qq-mail-settings";
pub(crate) const WECHAT_EXPOSE_UI_KEY: &str = "fuyu-wechat-expose-ui";
pub(crate) const WECHAT_HIDE_TASKBAR_BUTTON_KEY: &str = "fuyu-wechat-hide-taskbar-button";
pub(crate) const WECHAT_WATCH_CONTACTS_KEY: &str = "fuyu-wechat-watch-contacts";
pub(crate) const WECHAT_WATCH_ALLOW_MENTIONS_KEY: &str = "fuyu-wechat-watch-allow-mentions";
pub(crate) const SCREENSHOT_SETTINGS_KEY: &str = "fuyu-screenshot-settings";
pub(crate) const VOICE_INPUT_KEY: &str = "fuyu-voice-input";
const KEPT: &[&str] = &[
    LOCALE_KEY,
    BackgroundSettings::KEY,
    NOTICE_MUTES_KEY,
    CALENDAR_PREFS_KEY,
    CALENDAR_EVE_KEY,
    INTEGRATION_HEALTH_DISMISSED_KEY,
    TODO_PREFS_KEY,
    TODO_SAVE_DIRECTORY_KEY,
    AGENT_SOUNDS_KEY,
    AGENT_PUSH_KEY,
    AGENT_APPROVAL_KEY,
    AGENT_SESSION_FILTERS_KEY,
    OFFICIAL_RESET_FEED_KEY,
    SIDE_DOCKS_KEY,
    DESKTOP_WIDGETS_KEY,
    crate::timer::BREAK_REMINDERS_KEY,
    crate::system::update_background::UPDATE_PREFERENCES_KEY,
    crate::system::update_background::UPDATE_CHANNEL_KEY,
    crate::translation::TRANSLATION_SETTINGS_KEY,
    crate::shell_integration::SHELL_INTEGRATION_KEY,
    "fuyu-market-plugins",
    "fuyu-plugin-storage",
    "fuyu-actions",
    MAIL_SETTINGS_KEY,
    WECHAT_EXPOSE_UI_KEY,
    WECHAT_HIDE_TASKBAR_BUTTON_KEY,
    WECHAT_WATCH_CONTACTS_KEY,
    WECHAT_WATCH_ALLOW_MENTIONS_KEY,
    SCREENSHOT_SETTINGS_KEY,
    VOICE_INPUT_KEY,
];

pub(crate) trait Stored: Default + Serialize + DeserializeOwned {
    const KEY: &'static str;
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct Settings {
    values: BTreeMap<&'static str, String>,
}

impl Settings {
    pub(crate) fn parse(text: &str) -> Self {
        if text.len() > crate::settings_file::MAX_BYTES {
            return Self::default();
        }
        let Some(mut keys) = crate::settings_file::keys_of(text) else {
            return Self::default();
        };
        let values = KEPT
            .iter()
            .filter_map(|key| match keys.remove(*key) {
                Some(Value::String(value)) => Some((*key, value)),
                _ => None,
            })
            .collect();
        Self { values }
    }

    pub(crate) fn text(&self, key: &str) -> Option<&str> {
        self.values.get(key).map(String::as_str)
    }

    pub(crate) fn read<T: Stored>(&self) -> T {
        self.text(T::KEY).map(over_defaults).unwrap_or_default()
    }

    pub(crate) fn list(&self, key: &str) -> Vec<String> {
        let items = self.text(key).and_then(|raw| serde_json::from_str::<Vec<Value>>(raw).ok()).unwrap_or_default();
        items.iter().filter_map(Value::as_str).map(|item| item.trim().to_owned()).filter(|item| !item.is_empty()).collect()
    }

    pub(super) fn changed_from(&self, before: &Self) -> BTreeSet<&'static str> {
        KEPT.iter().copied().filter(|key| self.text(key) != before.text(key)).collect()
    }
}

fn over_defaults<T: Default + Serialize + DeserializeOwned>(raw: &str) -> T {
    let (Ok(stored), Ok(Value::Object(mut merged))) = (serde_json::from_str::<Map<String, Value>>(raw), serde_json::to_value(T::default())) else {
        return T::default();
    };
    for (field, value) in stored {
        let Some(slot) = merged.get_mut(&field) else { continue };
        let default = std::mem::replace(slot, value);
        if serde_json::from_value::<T>(Value::Object(merged.clone())).is_err() {
            merged.insert(field, default);
        }
    }
    serde_json::from_value(Value::Object(merged)).unwrap_or_default()
}
