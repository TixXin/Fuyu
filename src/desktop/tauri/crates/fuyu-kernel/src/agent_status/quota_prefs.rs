use std::collections::{BTreeMap, HashSet};

use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::settings::Stored;

pub const AGENT_SOUNDS_STORAGE_KEY: &str = "fuyu-agent-sounds";
pub const AGENT_PUSH_STORAGE_KEY: &str = "fuyu-agent-push";

const MAX_CHATS: usize = 20;
const MAX_HOSTS: usize = 20;
const VALID_AWAY_MINUTES: [u32; 4] = [0, 2, 5, 10];

fn read_bool(obj: &serde_json::Map<String, Value>, key: &str, fallback: bool) -> bool {
    obj.get(key).and_then(Value::as_bool).unwrap_or(fallback)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum QuotaSoundEvent {
    QuotaLow,
    QuotaReset,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct QuietHours {
    pub enabled: bool,
    pub start: String,
    pub end: String,
}

impl Default for QuietHours {
    fn default() -> Self {
        Self { enabled: false, start: "22:00".to_owned(), end: "08:00".to_owned() }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AgentSoundEvents {
    pub start: bool,
    pub complete: bool,
    pub error: bool,
    pub approval: bool,
    pub question: bool,
    pub ack: bool,
    pub compact: bool,
    pub idle: bool,
    pub quota_low: bool,
    pub quota_reset: bool,
}

impl Default for AgentSoundEvents {
    fn default() -> Self {
        Self {
            start: true,
            complete: true,
            error: true,
            approval: true,
            question: true,
            ack: true,
            compact: true,
            idle: true,
            quota_low: true,
            quota_reset: true,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AgentSoundSettings {
    pub enabled: bool,
    pub volume: u32,
    pub pack: String,
    pub events: AgentSoundEvents,
    pub quiet_when_in_front: bool,
    pub quiet_hours: QuietHours,
}

impl Default for AgentSoundSettings {
    fn default() -> Self {
        Self {
            enabled: true,
            volume: 70,
            pack: "builtin".to_owned(),
            events: AgentSoundEvents::default(),
            quiet_when_in_front: false,
            quiet_hours: QuietHours::default(),
        }
    }
}

impl Stored for AgentSoundSettings {
    const KEY: &'static str = AGENT_SOUNDS_STORAGE_KEY;
}

pub fn parse_clock(value: &str) -> Option<u32> {
    let trimmed = value.trim();
    let (h, m) = trimmed.split_once(':')?;
    if !(1..=2).contains(&h.len()) || m.len() != 2 || !h.bytes().all(|b| b.is_ascii_digit()) || !m.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    let hours = h.parse::<u32>().ok()?;
    let minutes = m.parse::<u32>().ok()?;
    (hours < 24 && minutes < 60).then_some(hours * 60 + minutes)
}

pub fn is_quiet_time_minutes(minute_of_day: u32, start: &str, end: &str) -> bool {
    let (Some(from), Some(to)) = (parse_clock(start), parse_clock(end)) else { return false };
    if from == to {
        return false;
    }
    if from < to {
        minute_of_day >= from && minute_of_day < to
    } else {
        minute_of_day >= from || minute_of_day < to
    }
}

fn valid_pack_id(id: &str) -> bool {
    if let Some(rest) = id.strip_prefix("plugin:") {
        (3..=64).contains(&rest.len()) && rest.bytes().all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'.' || b == b'-')
    } else {
        (1..=64).contains(&id.len()) && id.bytes().all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-')
    }
}

impl AgentSoundSettings {
    pub fn from_raw(raw: Option<&str>) -> Self {
        let Some(text) = raw else { return Self::default() };
        let Ok(Value::Object(obj)) = serde_json::from_str::<Value>(text) else { return Self::default() };
        let fallback = Self::default();
        let events = obj.get("events").and_then(Value::as_object);
        let quiet = obj.get("quietHours").and_then(Value::as_object);
        let volume = obj
            .get("volume")
            .and_then(Value::as_f64)
            .filter(|v| v.is_finite())
            .map_or(fallback.volume, |v| v.round().clamp(0.0, 100.0) as u32);
        let pack = obj
            .get("pack")
            .and_then(Value::as_str)
            .filter(|id| valid_pack_id(id))
            .map_or_else(|| fallback.pack.clone(), str::to_owned);
        let event = |key: &str, unsaved: bool| events.map_or(unsaved, |m| read_bool(m, key, unsaved));
        let clock = |m: &serde_json::Map<String, Value>, key: &str, default: &str| {
            m.get(key)
                .and_then(Value::as_str)
                .filter(|s| parse_clock(s).is_some())
                .map_or_else(|| default.to_owned(), str::to_owned)
        };
        Self {
            enabled: read_bool(&obj, "enabled", fallback.enabled),
            volume,
            pack,
            events: AgentSoundEvents {
                start: event("start", false),
                complete: event("complete", true),
                error: event("error", true),
                approval: event("approval", true),
                question: event("question", true),
                ack: event("ack", false),
                compact: event("compact", true),
                idle: event("idle", false),
                quota_low: event("quotaLow", true),
                quota_reset: event("quotaReset", true),
            },
            quiet_when_in_front: read_bool(&obj, "quietWhenInFront", true),
            quiet_hours: QuietHours {
                enabled: quiet.map_or(fallback.quiet_hours.enabled, |m| read_bool(m, "enabled", fallback.quiet_hours.enabled)),
                start: quiet.map_or_else(|| fallback.quiet_hours.start.clone(), |m| clock(m, "start", &fallback.quiet_hours.start)),
                end: quiet.map_or_else(|| fallback.quiet_hours.end.clone(), |m| clock(m, "end", &fallback.quiet_hours.end)),
            },
        }
    }

    pub fn wants(&self, event: &str) -> bool {
        match event {
            "start" => self.events.start,
            "complete" => self.events.complete,
            "error" => self.events.error,
            "approval" => self.events.approval,
            "question" => self.events.question,
            "ack" => self.events.ack,
            "compact" => self.events.compact,
            "idle" => self.events.idle,
            "quotaLow" => self.events.quota_low,
            "quotaReset" => self.events.quota_reset,
            _ => false,
        }
    }

    pub fn audible(&self, event: &str, minute_of_day: u32) -> bool {
        self.enabled
            && self.volume > 0
            && self.wants(event)
            && !(self.quiet_hours.enabled && is_quiet_time_minutes(minute_of_day, &self.quiet_hours.start, &self.quiet_hours.end))
    }

    pub fn allows(&self, event: QuotaSoundEvent, minute_of_day: u32) -> bool {
        self.audible(
            match event {
                QuotaSoundEvent::QuotaLow => "quotaLow",
                QuotaSoundEvent::QuotaReset => "quotaReset",
            },
            minute_of_day,
        )
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum AgentPushChannel {
    Bark,
    CcConnect,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CcConnectPushChat {
    pub project: String,
    pub key: String,
    pub agent: Option<String>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CcConnectPushHost {
    pub chats: Vec<CcConnectPushChat>,
    pub via_local: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PushRoute {
    pub via: String,
    pub chats: Vec<CcConnectPushChat>,
    pub takeover: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AgentPushEvents {
    pub waiting: bool,
    pub completed: bool,
    pub failed: bool,
    pub quota_low: bool,
    pub quota_reset: bool,
    pub official_reset: bool,
}

impl Default for AgentPushEvents {
    fn default() -> Self {
        Self { waiting: true, completed: true, failed: true, quota_low: false, quota_reset: true, official_reset: true }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AgentPushSettings {
    pub enabled: bool,
    pub server: String,
    pub events: AgentPushEvents,
    pub away_minutes: u32,
    pub channel: AgentPushChannel,
    pub muted_hosts: Vec<String>,
    pub cc_connect: BTreeMap<String, CcConnectPushHost>,
    pub title_only: bool,
}

impl Default for AgentPushSettings {
    fn default() -> Self {
        Self {
            enabled: false,
            server: String::new(),
            events: AgentPushEvents::default(),
            away_minutes: 5,
            channel: AgentPushChannel::Bark,
            muted_hosts: Vec::new(),
            cc_connect: BTreeMap::new(),
            title_only: false,
        }
    }
}

impl Stored for AgentPushSettings {
    const KEY: &'static str = AGENT_PUSH_STORAGE_KEY;
}

fn trim_chars(value: &str, max: usize) -> String {
    value.trim().chars().take(max).collect()
}

fn normalize_chats(value: Option<&Value>) -> Vec<CcConnectPushChat> {
    let Some(items) = value.and_then(Value::as_array) else { return Vec::new() };
    let mut seen = HashSet::new();
    let mut chats = Vec::new();
    for entry in items {
        let Some(raw) = entry.as_object() else { continue };
        let project = raw.get("project").and_then(Value::as_str).map(|s| trim_chars(s, 200)).unwrap_or_default();
        let key = raw
            .get("key")
            .and_then(Value::as_str)
            .filter(|s| s.contains(':') && s.len() <= 256)
            .unwrap_or_default()
            .to_owned();
        if project.is_empty() || key.is_empty() || !seen.insert(format!("{project}\n{key}")) {
            continue;
        }
        let agent = raw
            .get("agent")
            .and_then(Value::as_str)
            .map(|s| trim_chars(s, 64))
            .filter(|s| !s.is_empty());
        chats.push(CcConnectPushChat { project, key, agent });
        if chats.len() >= MAX_CHATS {
            break;
        }
    }
    chats
}

fn normalize_hosts(value: Option<&Value>) -> BTreeMap<String, CcConnectPushHost> {
    let Some(raw) = value.and_then(Value::as_object) else { return BTreeMap::new() };
    if let (Some(project), Some(chats)) = (raw.get("project").and_then(Value::as_str), raw.get("chats").and_then(Value::as_array)) {
        let project = trim_chars(project, 200);
        let mapped: Vec<Value> = chats
            .iter()
            .filter_map(Value::as_str)
            .map(|key| serde_json::json!({ "project": project, "key": key, "agent": "claudecode" }))
            .collect();
        let mut out = BTreeMap::new();
        out.insert(String::new(), CcConnectPushHost { chats: normalize_chats(Some(&Value::Array(mapped))), via_local: false });
        return out;
    }
    let mut out = BTreeMap::new();
    for (host, entry) in raw {
        if host.len() > 128 {
            continue;
        }
        let host_obj = entry.as_object();
        out.insert(
            host.clone(),
            CcConnectPushHost {
                chats: normalize_chats(host_obj.and_then(|m| m.get("chats"))),
                via_local: host_obj.and_then(|m| m.get("viaLocal")).and_then(Value::as_bool).unwrap_or(false),
            },
        );
        if out.len() >= MAX_HOSTS {
            break;
        }
    }
    out
}

impl AgentPushSettings {
    pub fn from_raw(raw: Option<&str>) -> Self {
        let Some(text) = raw else { return Self::default() };
        let Ok(Value::Object(obj)) = serde_json::from_str::<Value>(text) else { return Self::default() };
        let fallback = Self::default();
        let events = obj.get("events").and_then(Value::as_object);
        let away_minutes = obj
            .get("awayMinutes")
            .and_then(Value::as_u64)
            .and_then(|v| u32::try_from(v).ok())
            .filter(|v| VALID_AWAY_MINUTES.contains(v))
            .unwrap_or(fallback.away_minutes);
        let channel = match obj.get("channel").and_then(Value::as_str) {
            Some("ccConnect") => AgentPushChannel::CcConnect,
            Some("bark") => AgentPushChannel::Bark,
            _ => fallback.channel,
        };
        let mut seen_hosts = HashSet::new();
        let muted_hosts = obj
            .get("mutedHosts")
            .and_then(Value::as_array)
            .map(|list| {
                list.iter()
                    .filter_map(Value::as_str)
                    .filter(|host| host.len() <= 128 && seen_hosts.insert((*host).to_owned()))
                    .take(MAX_HOSTS)
                    .map(str::to_owned)
                    .collect()
            })
            .unwrap_or_default();
        Self {
            enabled: read_bool(&obj, "enabled", fallback.enabled),
            server: obj.get("server").and_then(Value::as_str).map(|s| trim_chars(s, 200)).unwrap_or_default(),
            events: AgentPushEvents {
                waiting: events.is_none_or(|m| read_bool(m, "waiting", true)),
                completed: events.is_none_or(|m| read_bool(m, "completed", true)),
                failed: events.is_none_or(|m| read_bool(m, "failed", true)),
                quota_low: events.map_or(fallback.events.quota_low, |m| read_bool(m, "quotaLow", fallback.events.quota_low)),
                quota_reset: events.map_or(fallback.events.quota_reset, |m| read_bool(m, "quotaReset", fallback.events.quota_reset)),
                official_reset: events.map_or(fallback.events.official_reset, |m| read_bool(m, "officialReset", fallback.events.official_reset)),
            },
            away_minutes,
            channel,
            muted_hosts,
            cc_connect: normalize_hosts(obj.get("ccConnect")),
            title_only: read_bool(&obj, "titleOnly", fallback.title_only),
        }
    }

    pub fn route(&self, host: &str) -> PushRoute {
        let own = self.cc_connect.get(host);
        let via_local = !host.is_empty() && own.is_none_or(|entry| entry.via_local);
        let via = if via_local { "" } else { host };
        let chats = self.cc_connect.get(via).map(|entry| entry.chats.clone()).unwrap_or_default();
        PushRoute { via: via.to_owned(), chats, takeover: !via_local }
    }

    pub fn notice_cc_targets(&self) -> Vec<(String, CcConnectPushChat)> {
        self.cc_connect
            .iter()
            .filter(|(host, entry)| !self.muted_hosts.iter().any(|muted| muted == *host) && !entry.via_local)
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

pub fn cc_connect_notice_text(title: &str, body: &str, platform: &str) -> String {
    let max = if platform == "discord" { 3500 } else { 600 };
    let mut text: String = if body.chars().count() > max {
        format!("{}…", body.chars().take(max).collect::<String>())
    } else {
        body.to_owned()
    };
    if text.matches("```").count() % 2 == 1 {
        text.push_str("\n```");
    }
    let trimmed = text.trim();
    if trimmed.is_empty() {
        format!("🔔 {title}")
    } else {
        format!("🔔 {title}\n{trimmed}")
    }
}
