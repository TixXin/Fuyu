use serde::{Deserialize, Serialize};
use serde_json::Value;

#[allow(unused_imports)]
pub(crate) use fuyu_kernel::agent_status::quota_prefs::*;

use crate::kernel::settings::Stored;
use crate::reset_feed::ResetProvider;

pub(crate) const OFFICIAL_RESET_STORAGE_KEY: &str = "fuyu-official-reset-feed";

const VALID_INTERVALS: [u32; 4] = [5, 15, 30, 60];

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct OfficialResetProviders {
    pub(crate) codex: bool,
    pub(crate) antigravity: bool,
    pub(crate) claude: bool,
}

impl Default for OfficialResetProviders {
    fn default() -> Self {
        Self { codex: true, antigravity: true, claude: true }
    }
}

impl OfficialResetProviders {
    pub(crate) fn enabled(&self, provider: ResetProvider) -> bool {
        match provider {
            ResetProvider::Codex => self.codex,
            ResetProvider::Antigravity => self.antigravity,
            ResetProvider::Claude => self.claude,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct OfficialResetEventFlags {
    pub(crate) completed: bool,
    pub(crate) scheduled: bool,
    pub(crate) banked: bool,
}

impl Default for OfficialResetEventFlags {
    fn default() -> Self {
        Self { completed: true, scheduled: true, banked: true }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct OfficialResetSettings {
    pub(crate) enabled: bool,
    pub(crate) providers: OfficialResetProviders,
    pub(crate) events: OfficialResetEventFlags,
    pub(crate) interval_minutes: u32,
    pub(crate) push_immediately: bool,
    pub(crate) codex_official_usage: bool,
}

impl Default for OfficialResetSettings {
    fn default() -> Self {
        Self {
            enabled: false,
            providers: OfficialResetProviders::default(),
            events: OfficialResetEventFlags::default(),
            interval_minutes: 15,
            push_immediately: true,
            codex_official_usage: false,
        }
    }
}

impl Stored for OfficialResetSettings {
    const KEY: &'static str = OFFICIAL_RESET_STORAGE_KEY;
}

fn read_bool(obj: &serde_json::Map<String, Value>, key: &str, fallback: bool) -> bool {
    obj.get(key).and_then(Value::as_bool).unwrap_or(fallback)
}

impl OfficialResetSettings {
    pub(crate) fn from_raw(raw: Option<&str>) -> Self {
        let Some(text) = raw else { return Self::default() };
        let Ok(Value::Object(obj)) = serde_json::from_str::<Value>(text) else { return Self::default() };
        let fallback = Self::default();
        let providers = obj.get("providers").and_then(Value::as_object);
        let events = obj.get("events").and_then(Value::as_object);
        let interval = obj
            .get("intervalMinutes")
            .and_then(Value::as_u64)
            .and_then(|v| u32::try_from(v).ok())
            .filter(|v| VALID_INTERVALS.contains(v))
            .unwrap_or(fallback.interval_minutes);
        Self {
            enabled: read_bool(&obj, "enabled", fallback.enabled),
            providers: OfficialResetProviders {
                codex: providers.map_or(fallback.providers.codex, |m| read_bool(m, "codex", fallback.providers.codex)),
                antigravity: providers.map_or(fallback.providers.antigravity, |m| read_bool(m, "antigravity", fallback.providers.antigravity)),
                claude: providers.map_or(fallback.providers.claude, |m| read_bool(m, "claude", fallback.providers.claude)),
            },
            events: OfficialResetEventFlags {
                completed: events.map_or(fallback.events.completed, |m| read_bool(m, "completed", fallback.events.completed)),
                scheduled: events.map_or(fallback.events.scheduled, |m| read_bool(m, "scheduled", fallback.events.scheduled)),
                banked: events.map_or(fallback.events.banked, |m| read_bool(m, "banked", fallback.events.banked)),
            },
            interval_minutes: interval,
            push_immediately: read_bool(&obj, "pushImmediately", fallback.push_immediately),
            codex_official_usage: read_bool(&obj, "codexOfficialUsage", fallback.codex_official_usage),
        }
    }
}
