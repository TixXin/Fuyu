use std::collections::{BTreeMap, BTreeSet};

use fuyu_plugin::Env;
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};

pub const LOCAL_HOST: &str = "";
pub const MAX_CHATS: usize = 20;
pub const MAX_HOSTS: usize = 20;
pub const MAX_SERVER_CHARS: usize = 200;
pub const MAX_HOST_LEN: usize = 128;
pub const MAX_PROJECT_CHARS: usize = 200;
pub const MAX_CHAT_KEY_LEN: usize = 256;
pub const MAX_AGENT_CHARS: usize = 64;
pub const MAX_LEGACY_BYTES: usize = 512 * 1024;
const VALID_AWAY_MINUTES: [u32; 4] = [0, 2, 5, 10];

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Channel {
    #[default]
    Bark,
    CcConnect,
}

impl Channel {
    pub fn parse(raw: &str) -> Self {
        match raw {
            "ccConnect" => Self::CcConnect,
            _ => Self::Bark,
        }
    }

    pub fn as_str(self) -> &'static str {
        match self {
            Self::Bark => "bark",
            Self::CcConnect => "ccConnect",
        }
    }
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct ChatTarget {
    pub project: String,
    pub key: String,
    pub agent: Option<String>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct HostChats {
    pub chats: Vec<ChatTarget>,
    pub via_local: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PushRoute {
    pub via: String,
    pub chats: Vec<ChatTarget>,
    pub takeover: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct Events {
    pub waiting: bool,
    pub completed: bool,
    pub failed: bool,
    pub quota_low: bool,
    pub quota_reset: bool,
    pub official_reset: bool,
}

impl Default for Events {
    fn default() -> Self {
        Self {
            waiting: true,
            completed: true,
            failed: true,
            quota_low: false,
            quota_reset: true,
            official_reset: true,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct PushConfig {
    pub enabled: bool,
    pub channel: Channel,
    pub server: String,
    pub away_minutes: u32,
    pub events: Events,
    pub title_only: bool,
    pub muted_hosts: Vec<String>,
    pub cc_connect: BTreeMap<String, HostChats>,
}

impl Default for PushConfig {
    fn default() -> Self {
        Self {
            enabled: false,
            channel: Channel::Bark,
            server: String::new(),
            away_minutes: 5,
            events: Events::default(),
            title_only: false,
            muted_hosts: Vec::new(),
            cc_connect: BTreeMap::new(),
        }
    }
}

impl PushConfig {
    pub fn from_env(env: &Env, cc_connect: &BTreeMap<String, HostChats>) -> Self {
        let raw_away: u32 = env.setting("awayMinutes");
        let away_minutes = if VALID_AWAY_MINUTES.contains(&raw_away) { raw_away } else { 5 };
        let server_raw: String = env.setting("server");
        let muted_raw: Vec<String> = env.setting("mutedHosts");
        let mut seen = BTreeSet::new();
        let muted_hosts = muted_raw
            .into_iter()
            .filter(|h| h.len() <= MAX_HOST_LEN && seen.insert(h.clone()))
            .take(MAX_HOSTS)
            .collect();
        Self {
            enabled: env.setting("enabled"),
            channel: Channel::parse(&env.setting::<String>("channel")),
            server: trim_chars(&server_raw, MAX_SERVER_CHARS),
            away_minutes,
            events: Events {
                waiting: env.setting("eventWaiting"),
                completed: env.setting("eventCompleted"),
                failed: env.setting("eventFailed"),
                quota_low: env.setting("eventQuotaLow"),
                quota_reset: env.setting("eventQuotaReset"),
                official_reset: env.setting("eventOfficialReset"),
            },
            title_only: env.setting("titleOnly"),
            muted_hosts,
            cc_connect: cc_connect.clone(),
        }
    }

    pub fn from_legacy_raw(raw: Option<&str>) -> Self {
        let Some(text) = raw.filter(|s| s.len() <= MAX_LEGACY_BYTES) else {
            return Self::default();
        };
        let Ok(Value::Object(obj)) = serde_json::from_str::<Value>(text) else {
            return Self::default();
        };
        Self::from_legacy_object(&obj)
    }

    pub fn from_legacy_object(obj: &Map<String, Value>) -> Self {
        let fallback = Self::default();
        let events = obj.get("events").and_then(Value::as_object);
        let away_minutes = obj
            .get("awayMinutes")
            .and_then(Value::as_u64)
            .and_then(|v| u32::try_from(v).ok())
            .filter(|v| VALID_AWAY_MINUTES.contains(v))
            .unwrap_or(fallback.away_minutes);
        let channel = obj
            .get("channel")
            .and_then(Value::as_str)
            .map(Channel::parse)
            .unwrap_or(fallback.channel);
        let mut seen = BTreeSet::new();
        let muted_hosts = obj
            .get("mutedHosts")
            .and_then(Value::as_array)
            .map(|list| {
                list.iter()
                    .filter_map(Value::as_str)
                    .filter(|h| h.len() <= MAX_HOST_LEN && seen.insert((*h).to_owned()))
                    .take(MAX_HOSTS)
                    .map(str::to_owned)
                    .collect()
            })
            .unwrap_or_default();
        Self {
            enabled: read_bool(obj, "enabled", fallback.enabled),
            channel,
            server: obj
                .get("server")
                .and_then(Value::as_str)
                .map(|s| trim_chars(s, MAX_SERVER_CHARS))
                .unwrap_or_default(),
            away_minutes,
            events: Events {
                waiting: events.is_none_or(|m| read_bool(m, "waiting", true)),
                completed: events.is_none_or(|m| read_bool(m, "completed", true)),
                failed: events.is_none_or(|m| read_bool(m, "failed", true)),
                quota_low: events.map_or(fallback.events.quota_low, |m| read_bool(m, "quotaLow", fallback.events.quota_low)),
                quota_reset: events.map_or(fallback.events.quota_reset, |m| read_bool(m, "quotaReset", fallback.events.quota_reset)),
                official_reset: events.map_or(fallback.events.official_reset, |m| read_bool(m, "officialReset", fallback.events.official_reset)),
            },
            title_only: read_bool(obj, "titleOnly", fallback.title_only),
            muted_hosts,
            cc_connect: normalize_hosts(obj.get("ccConnect")),
        }
    }

    pub fn to_manifest_values(&self) -> BTreeMap<String, Value> {
        BTreeMap::from([
            ("enabled".to_owned(), Value::Bool(self.enabled)),
            ("channel".to_owned(), Value::String(self.channel.as_str().to_owned())),
            ("server".to_owned(), Value::String(self.server.clone())),
            ("awayMinutes".to_owned(), Value::from(self.away_minutes)),
            ("eventWaiting".to_owned(), Value::Bool(self.events.waiting)),
            ("eventCompleted".to_owned(), Value::Bool(self.events.completed)),
            ("eventFailed".to_owned(), Value::Bool(self.events.failed)),
            ("eventQuotaLow".to_owned(), Value::Bool(self.events.quota_low)),
            ("eventQuotaReset".to_owned(), Value::Bool(self.events.quota_reset)),
            ("eventOfficialReset".to_owned(), Value::Bool(self.events.official_reset)),
            ("titleOnly".to_owned(), Value::Bool(self.title_only)),
            (
                "mutedHosts".to_owned(),
                Value::Array(self.muted_hosts.iter().cloned().map(Value::String).collect()),
            ),
        ])
    }

    pub fn is_host_muted(&self, host: &str) -> bool {
        self.muted_hosts.iter().any(|muted| muted == host)
    }

    pub fn route(&self, host: &str) -> PushRoute {
        let own = self.cc_connect.get(host);
        let via_local = !host.is_empty() && own.is_none_or(|entry| entry.via_local);
        let via = if via_local { LOCAL_HOST } else { host };
        let chats = self.cc_connect.get(via).map(|entry| entry.chats.clone()).unwrap_or_default();
        PushRoute { via: via.to_owned(), chats, takeover: !via_local }
    }

    pub fn notice_cc_targets(&self) -> Vec<(String, ChatTarget)> {
        self.cc_connect
            .iter()
            .filter(|(host, entry)| !self.is_host_muted(host) && !entry.via_local)
            .flat_map(|(host, entry)| entry.chats.iter().cloned().map(|chat| (host.clone(), chat)))
            .collect()
    }
}

pub fn is_away(away_minutes: u32, locked: bool, idle_seconds: Option<u32>) -> bool {
    if away_minutes == 0 {
        return true;
    }
    locked || idle_seconds.is_none_or(|seconds| seconds >= away_minutes.saturating_mul(60))
}

pub fn is_away_lock_only(away_minutes: u32, locked: bool) -> bool {
    away_minutes == 0 || locked
}

fn read_bool(obj: &Map<String, Value>, key: &str, fallback: bool) -> bool {
    obj.get(key).and_then(Value::as_bool).unwrap_or(fallback)
}

fn trim_chars(value: &str, max: usize) -> String {
    value.trim().chars().take(max).collect()
}

fn normalize_chats(value: Option<&Value>) -> Vec<ChatTarget> {
    let Some(items) = value.and_then(Value::as_array) else {
        return Vec::new();
    };
    let mut seen = BTreeSet::new();
    let mut chats = Vec::new();
    for entry in items {
        let Some(raw) = entry.as_object() else { continue };
        let project = raw
            .get("project")
            .and_then(Value::as_str)
            .map(|s| trim_chars(s, MAX_PROJECT_CHARS))
            .unwrap_or_default();
        let key = raw
            .get("key")
            .and_then(Value::as_str)
            .filter(|s| s.contains(':') && s.len() <= MAX_CHAT_KEY_LEN)
            .unwrap_or_default()
            .to_owned();
        if project.is_empty() || key.is_empty() || !seen.insert(format!("{project}\n{key}")) {
            continue;
        }
        let agent = raw
            .get("agent")
            .and_then(Value::as_str)
            .map(|s| trim_chars(s, MAX_AGENT_CHARS))
            .filter(|s| !s.is_empty());
        chats.push(ChatTarget { project, key, agent });
        if chats.len() >= MAX_CHATS {
            break;
        }
    }
    chats
}

fn normalize_hosts(value: Option<&Value>) -> BTreeMap<String, HostChats> {
    let Some(raw) = value.and_then(Value::as_object) else {
        return BTreeMap::new();
    };
    if let (Some(project), Some(chats)) = (
        raw.get("project").and_then(Value::as_str),
        raw.get("chats").and_then(Value::as_array),
    ) {
        let project = trim_chars(project, MAX_PROJECT_CHARS);
        let mapped: Vec<Value> = chats
            .iter()
            .filter_map(Value::as_str)
            .map(|key| serde_json::json!({ "project": project, "key": key, "agent": "claudecode" }))
            .collect();
        let mut out = BTreeMap::new();
        out.insert(
            LOCAL_HOST.to_owned(),
            HostChats { chats: normalize_chats(Some(&Value::Array(mapped))), via_local: false },
        );
        return out;
    }
    let mut out = BTreeMap::new();
    for (host, entry) in raw {
        if host.len() > MAX_HOST_LEN {
            continue;
        }
        let obj = entry.as_object();
        out.insert(
            host.clone(),
            HostChats {
                chats: normalize_chats(obj.and_then(|m| m.get("chats"))),
                via_local: obj.and_then(|m| m.get("viaLocal")).and_then(Value::as_bool).unwrap_or(false),
            },
        );
        if out.len() >= MAX_HOSTS {
            break;
        }
    }
    out
}
