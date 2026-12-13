use std::collections::BTreeMap;

use serde_json::{json, Map, Value};

const SETTINGS_KEY: &str = "fuyu-settings";
const VOICE_KEY: &str = "fuyu-voice-input";
const VOICE_PLUGIN: &str = "voice-input";
const MAIL_FIELD: &str = "mailEnabled";
const MESSAGES: &str = "messages";
const DEFAULT_OFF: &str = "screenshot";
const FIELDS: [(&str, &str); 10] = [
    ("todoEnabled", "todos"),
    ("translationEnabled", "translation"),
    ("calendarEnabled", "calendar"),
    ("shelfEnabled", "file-shelf"),
    ("screenshotEnabled", DEFAULT_OFF),
    ("musicEnabled", "music"),
    ("agentStatusEnabled", "agents"),
    ("deviceAlerts", "device-events"),
    ("levelPopup", "system-levels"),
    ("deviceUseIndicator", "device-use"),
];
const SOURCES: [(&str, &str); 2] = [("fuyu-qq-notifications-enabled", "qq"), ("fuyu-wechat-reminders-enabled", "wechat")];

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct Switches {
    pub(crate) plugins: BTreeMap<String, bool>,
    pub(crate) messages: BTreeMap<String, bool>,
}

fn object(keys: &Map<String, Value>, key: &str) -> Option<Map<String, Value>> {
    serde_json::from_str(keys.get(key)?.as_str()?).ok()
}

fn text(value: Map<String, Value>) -> Value {
    Value::String(Value::Object(value).to_string())
}

impl Switches {
    fn fields(&self) -> impl Iterator<Item = (&'static str, bool, bool)> + '_ {
        let plugins = FIELDS.iter().filter_map(|(field, id)| Some((*field, *self.plugins.get(*id)?, *id != DEFAULT_OFF)));
        plugins.chain(self.messages.get("mail").map(|on| (MAIL_FIELD, *on, true)))
    }

    pub(super) fn write_into(&self, keys: &mut Map<String, Value>) {
        let used = !keys.is_empty();
        let stored = object(keys, SETTINGS_KEY);
        if stored.is_some() || used || self.fields().any(|(_, on, default)| on != default) {
            let mut settings = stored.clone().unwrap_or_default();
            for (field, on, _) in self.fields() {
                settings.insert(field.into(), json!(on));
            }
            if !settings.is_empty() && stored.as_ref() != Some(&settings) {
                keys.insert(SETTINGS_KEY.into(), text(settings));
            }
        }
        for (key, source) in SOURCES {
            if let Some(on) = self.messages.get(source).filter(|on| used || !**on) {
                keys.insert(key.into(), json!(on.to_string()));
            }
        }
        if let Some(on) = self.plugins.get(VOICE_PLUGIN).copied() {
            let voice = object(keys, VOICE_KEY);
            if voice.is_some() || on || used {
                let mut next = voice.clone().unwrap_or_else(|| Map::from_iter([("shortcut".to_owned(), json!("Ctrl+Shift+Space"))]));
                next.insert("enabled".into(), json!(on));
                if voice.as_ref() != Some(&next) {
                    keys.insert(VOICE_KEY.into(), text(next));
                }
            }
        }
    }

    pub(super) fn read_from(keys: &Map<String, Value>) -> Self {
        let mut found = Self::default();
        let settings = object(keys, SETTINGS_KEY).unwrap_or_default();
        for (field, id) in FIELDS {
            found.plugins.extend(settings.get(field).and_then(Value::as_bool).map(|on| (id.to_owned(), on)));
        }
        let voice = object(keys, VOICE_KEY).and_then(|voice| voice.get("enabled").and_then(Value::as_bool));
        found.plugins.extend(voice.map(|on| (VOICE_PLUGIN.to_owned(), on)));
        found.messages.extend(settings.get(MAIL_FIELD).and_then(Value::as_bool).map(|on| ("mail".to_owned(), on)));
        for (key, source) in SOURCES {
            found.messages.extend(keys.get(key).and_then(Value::as_str).map(|value| (source.to_owned(), value != "false")));
        }
        found
    }

    pub(super) fn changed_since(mut self, before: &Self) -> Self {
        self.plugins.retain(|id, on| before.plugins.get(id) != Some(on));
        self.messages.retain(|source, on| before.messages.get(source) != Some(on));
        self
    }

    pub(super) fn apply(self) {
        let plugins = self.plugins.into_iter().map(|(id, on)| crate::plugin_kernel::builtins::switch(&id, on));
        let sources = self.messages.into_iter().map(|(source, on)| crate::plugin_kernel::builtins::configure(MESSAGES, &source, Some(json!(on))));
        for result in plugins.chain(sources) {
            if let Err(error) = result {
                eprintln!("could not apply a synced switch: {error:?}");
            }
        }
    }
}
