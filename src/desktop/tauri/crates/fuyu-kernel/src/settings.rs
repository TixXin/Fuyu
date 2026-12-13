use std::{
    collections::{BTreeMap, BTreeSet},
    sync::{Arc, Mutex, OnceLock, PoisonError, RwLock},
};

use serde::{de::DeserializeOwned, Serialize};
use serde_json::{json, Map, Value};

use crate::{
    background::BackgroundSettings,
    events::{EventSink, Target},
    locale::Locale,
    outlet,
};

pub const MAX_SETTINGS_FILE_BYTES: usize = 4 * 1024 * 1024;
pub const SETTINGS_CHANGED_EVENT: &str = "settings.changed";

pub const SETTINGS_KEY: &str = "fuyu-settings";
pub const LOCALE_KEY: &str = "fuyu-locale";
pub const SIDE_DOCKS_KEY: &str = "fuyu-side-docks";
pub const DESKTOP_WIDGETS_KEY: &str = "fuyu-desktop-widgets";
pub const NOTICE_MUTES_KEY: &str = "fuyu-plugin-notice-mutes";
pub const CALENDAR_PREFS_KEY: &str = "fuyu-calendar-prefs";
pub const CALENDAR_EVE_KEY: &str = "fuyu-calendar-eve-reminded";
pub const INTEGRATION_HEALTH_DISMISSED_KEY: &str = "fuyu-integration-health-dismissed";
pub const TODO_PREFS_KEY: &str = "fuyu-todo-prefs";
pub const TODO_SAVE_DIRECTORY_KEY: &str = "fuyu-save-directory";
pub const AGENT_SOUNDS_KEY: &str = "fuyu-agent-sounds";
pub const AGENT_PUSH_KEY: &str = "fuyu-agent-push";
pub const AGENT_APPROVAL_KEY: &str = "fuyu-agent-approval";
pub const AGENT_SESSION_FILTERS_KEY: &str = "fuyu-agent-session-filters";
pub const OFFICIAL_RESET_FEED_KEY: &str = "fuyu-official-reset-feed";
pub const BREAK_REMINDERS_KEY: &str = "fuyu-break-reminders";
pub const UPDATE_PREFERENCES_KEY: &str = "fuyu-update-preferences";
pub const UPDATE_CHANNEL_KEY: &str = "fuyu-update-channel";
pub const TRANSLATION_SETTINGS_KEY: &str = "fuyu-translation-settings";
pub const SHELL_INTEGRATION_KEY: &str = "fuyu-shell-integration";
pub const MARKET_PLUGINS_KEY: &str = "fuyu-market-plugins";
pub const PLUGIN_STORAGE_KEY: &str = "fuyu-plugin-storage";
pub const ACTIONS_KEY: &str = "fuyu-actions";
pub const MAIL_SETTINGS_KEY: &str = "fuyu-qq-mail-settings";
pub const WECHAT_EXPOSE_UI_KEY: &str = "fuyu-wechat-expose-ui";
pub const WECHAT_HIDE_TASKBAR_BUTTON_KEY: &str = "fuyu-wechat-hide-taskbar-button";
pub const WECHAT_WATCH_CONTACTS_KEY: &str = "fuyu-wechat-watch-contacts";
pub const WECHAT_WATCH_ALLOW_MENTIONS_KEY: &str = "fuyu-wechat-watch-allow-mentions";
pub const SCREENSHOT_SETTINGS_KEY: &str = "fuyu-screenshot-settings";
pub const VOICE_INPUT_KEY: &str = "fuyu-voice-input";

pub const KEPT: &[&str] = &[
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
    BREAK_REMINDERS_KEY,
    UPDATE_PREFERENCES_KEY,
    UPDATE_CHANNEL_KEY,
    TRANSLATION_SETTINGS_KEY,
    SHELL_INTEGRATION_KEY,
    MARKET_PLUGINS_KEY,
    PLUGIN_STORAGE_KEY,
    ACTIONS_KEY,
    MAIL_SETTINGS_KEY,
    WECHAT_EXPOSE_UI_KEY,
    WECHAT_HIDE_TASKBAR_BUTTON_KEY,
    WECHAT_WATCH_CONTACTS_KEY,
    WECHAT_WATCH_ALLOW_MENTIONS_KEY,
    SCREENSHOT_SETTINGS_KEY,
    VOICE_INPUT_KEY,
];

pub trait Stored: Default + Serialize + DeserializeOwned {
    const KEY: &'static str;
}

pub fn keys_of_settings_file(text: &str) -> Option<Map<String, Value>> {
    match serde_json::from_str::<Value>(text).ok()? {
        Value::Object(mut file) => match file.remove("keys")? {
            Value::Object(keys) => Some(keys),
            _ => None,
        },
        _ => None,
    }
}

pub fn over_defaults<T: Default + Serialize + DeserializeOwned>(raw: &str) -> T {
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

fn parse_string_list(raw: Option<&str>) -> Vec<String> {
    let items = raw.and_then(|raw| serde_json::from_str::<Vec<Value>>(raw).ok()).unwrap_or_default();
    items
        .iter()
        .filter_map(Value::as_str)
        .map(|item| item.trim().to_owned())
        .filter(|item| !item.is_empty())
        .collect()
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Settings {
    values: BTreeMap<&'static str, String>,
}

impl Settings {
    pub fn parse(text: &str) -> Self {
        if text.len() > MAX_SETTINGS_FILE_BYTES {
            return Self::default();
        }
        let Some(mut keys) = keys_of_settings_file(text) else {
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

    pub fn text(&self, key: &str) -> Option<&str> {
        self.values.get(key).map(String::as_str)
    }

    pub fn read<T: Stored>(&self) -> T {
        self.text(T::KEY).map(over_defaults).unwrap_or_default()
    }

    pub fn list(&self, key: &str) -> Vec<String> {
        parse_string_list(self.text(key))
    }

    pub fn changed_from(&self, before: &Self) -> BTreeSet<&'static str> {
        KEPT.iter().copied().filter(|key| self.text(key) != before.text(key)).collect()
    }
}

pub trait SettingsReader: Send + Sync {
    fn text(&self, key: &str) -> Option<String>;

    fn locale(&self) -> Locale {
        self.text(LOCALE_KEY)
            .as_deref()
            .map(Locale::parse)
            .unwrap_or_default()
    }

    fn carry_over_incomplete_todos(&self) -> bool {
        self.text(SETTINGS_KEY)
            .as_deref()
            .map(over_defaults::<BackgroundSettings>)
            .unwrap_or_default()
            .carry_over_incomplete_todos
    }
}

impl dyn SettingsReader + '_ {
    pub fn read<T: Stored>(&self) -> T {
        self.text(T::KEY).as_deref().map(over_defaults).unwrap_or_default()
    }

    pub fn list(&self, key: &str) -> Vec<String> {
        parse_string_list(self.text(key).as_deref())
    }

    pub fn plugin_notices_muted(&self, plugin_id: &str) -> bool {
        self.list(NOTICE_MUTES_KEY).iter().any(|muted| muted == plugin_id)
    }

    pub fn taskbar_lyrics_on(&self) -> bool {
        self.read::<BackgroundSettings>().wants_taskbar_lyrics()
    }
}

#[derive(Default)]
pub struct MemorySettings {
    values: RwLock<BTreeMap<String, String>>,
    locale_override: RwLock<Option<Locale>>,
}

impl MemorySettings {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn set(&self, key: impl Into<String>, value: impl Into<String>) {
        self.values
            .write()
            .unwrap_or_else(PoisonError::into_inner)
            .insert(key.into(), value.into());
    }

    pub fn remove(&self, key: &str) {
        self.values
            .write()
            .unwrap_or_else(PoisonError::into_inner)
            .remove(key);
    }

    pub fn set_locale(&self, locale: Locale) {
        *self.locale_override.write().unwrap_or_else(PoisonError::into_inner) = Some(locale);
    }
}

impl SettingsReader for MemorySettings {
    fn text(&self, key: &str) -> Option<String> {
        self.values
            .read()
            .unwrap_or_else(PoisonError::into_inner)
            .get(key)
            .cloned()
    }

    fn locale(&self) -> Locale {
        if let Some(locale) = *self.locale_override.read().unwrap_or_else(PoisonError::into_inner) {
            return locale;
        }
        self.text(LOCALE_KEY)
            .as_deref()
            .map(Locale::parse)
            .unwrap_or_default()
    }
}

type SettingsWatcher = Arc<dyn Fn(&SettingsHub, &Change) + Send + Sync>;
type LocaleWatcher = Arc<dyn Fn(Locale) + Send + Sync>;

pub struct Change {
    pub settings: Arc<Settings>,
    pub keys: BTreeSet<&'static str>,
}

pub struct SettingsHub {
    sink: Arc<dyn EventSink>,
    settings: RwLock<Arc<Settings>>,
    locale: Mutex<Locale>,
    settings_watchers: RwLock<Vec<SettingsWatcher>>,
    locale_watchers: RwLock<Vec<LocaleWatcher>>,
}

impl SettingsHub {
    pub fn new(sink: Arc<dyn EventSink>, settings: Settings) -> Self {
        let locale = settings.text(LOCALE_KEY).map(Locale::parse).unwrap_or_default();
        let hub = Self {
            sink,
            settings: RwLock::new(Arc::new(settings)),
            locale: Mutex::new(locale),
            settings_watchers: RwLock::default(),
            locale_watchers: RwLock::default(),
        };
        hub.on_settings(|hub, change| {
            if let Some(locale) = change.settings.text(LOCALE_KEY).filter(|_| change.keys.contains(LOCALE_KEY)) {
                hub.set_locale(Locale::parse(locale));
            }
        });
        hub.on_settings(|_, _| outlet::refresh());
        hub
    }

    pub fn settings(&self) -> Arc<Settings> {
        self.settings.read().unwrap_or_else(PoisonError::into_inner).clone()
    }

    pub fn locale(&self) -> Locale {
        *self.locale.lock().unwrap_or_else(PoisonError::into_inner)
    }

    pub fn on_settings(&self, watcher: impl Fn(&SettingsHub, &Change) + Send + Sync + 'static) {
        self.settings_watchers.write().unwrap_or_else(PoisonError::into_inner).push(Arc::new(watcher));
    }

    pub fn on_locale(&self, watcher: impl Fn(Locale) + Send + Sync + 'static) {
        self.locale_watchers.write().unwrap_or_else(PoisonError::into_inner).push(Arc::new(watcher));
    }

    pub fn replace_settings(&self, next: Settings) -> Option<Change> {
        let mut current = self.settings.write().unwrap_or_else(PoisonError::into_inner);
        let keys = next.changed_from(&current);
        if keys.is_empty() {
            return None;
        }
        *current = Arc::new(next);
        Some(Change { settings: current.clone(), keys })
    }

    pub fn announce(&self, change: &Change) {
        let watchers = self.settings_watchers.read().unwrap_or_else(PoisonError::into_inner).clone();
        for watcher in watchers {
            watcher(self, change);
        }
        self.sink.send(Target::PluginHost, SETTINGS_CHANGED_EVENT, json!({ "keys": change.keys }));
    }

    pub fn set_locale(&self, next: Locale) {
        {
            let mut current = self.locale.lock().unwrap_or_else(PoisonError::into_inner);
            if *current == next {
                return;
            }
            *current = next;
        }
        let watchers = self.locale_watchers.read().unwrap_or_else(PoisonError::into_inner).clone();
        for watcher in watchers {
            watcher(next);
        }
    }

    pub fn send(&self, target: Target, name: &str, payload: Value) {
        self.sink.send(target, name, payload);
    }
}

impl SettingsReader for SettingsHub {
    fn text(&self, key: &str) -> Option<String> {
        self.settings().text(key).map(str::to_owned)
    }

    fn locale(&self) -> Locale {
        SettingsHub::locale(self)
    }

    fn carry_over_incomplete_todos(&self) -> bool {
        self.settings().read::<BackgroundSettings>().carry_over_incomplete_todos
    }
}

static GLOBAL_HUB: OnceLock<Arc<SettingsHub>> = OnceLock::new();

pub fn init_global(hub: Arc<SettingsHub>) {
    let _ = GLOBAL_HUB.set(hub);
}

pub fn try_global() -> Option<&'static Arc<SettingsHub>> {
    GLOBAL_HUB.get()
}

pub fn send_everywhere<T: Serialize>(name: &str, payload: &T) {
    if let (Some(hub), Ok(payload)) = (try_global(), serde_json::to_value(payload)) {
        hub.send(Target::Everywhere, name, payload);
    }
}

#[derive(Debug, Default)]
pub struct GlobalSettingsReader;

impl SettingsReader for GlobalSettingsReader {
    fn text(&self, key: &str) -> Option<String> {
        try_global().and_then(|hub| hub.settings().text(key).map(str::to_owned))
    }

    fn locale(&self) -> Locale {
        try_global().map(|hub| hub.locale()).unwrap_or_default()
    }

    fn carry_over_incomplete_todos(&self) -> bool {
        try_global()
            .map(|hub| hub.settings().read::<BackgroundSettings>().carry_over_incomplete_todos)
            .unwrap_or_else(|| BackgroundSettings::default().carry_over_incomplete_todos)
    }
}

pub fn global_reader() -> Arc<dyn SettingsReader> {
    match try_global() {
        Some(hub) => Arc::clone(hub) as Arc<dyn SettingsReader>,
        None => Arc::new(GlobalSettingsReader),
    }
}

#[cfg(test)]
#[path = "settings_tests.rs"]
mod tests;
