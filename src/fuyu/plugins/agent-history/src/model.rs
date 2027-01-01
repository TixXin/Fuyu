use std::collections::{BTreeMap, BTreeSet};

use fuyu_contracts_agents::{Session, Status};
use fuyu_plugin::Env;
use serde::{Deserialize, Serialize};
use serde_json::Value;

pub const RETENTION_OPTIONS: [u32; 5] = [0, 3, 7, 30, 90];
pub const DEFAULT_RETENTION: u32 = 7;
pub const LOST_RETENTION: u32 = 90;
pub const MAX_RECORDS: usize = 5000;

fn is_false(value: &bool) -> bool {
    !*value
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Settings {
    pub retention_days: u32,
    pub retention_invalid: bool,
    pub excluded_providers: Vec<String>,
    pub include_remote: bool,
    pub record_title: bool,
    pub follow_hidden: bool,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            retention_days: DEFAULT_RETENTION,
            retention_invalid: false,
            excluded_providers: Vec::new(),
            include_remote: true,
            record_title: true,
            follow_hidden: true,
        }
    }
}

pub fn valid_retention(days: u32) -> bool {
    RETENTION_OPTIONS.contains(&days)
}

fn parse_retention_value(value: &Value) -> Option<u32> {
    if let Some(n) = value.as_u64() {
        return u32::try_from(n).ok().filter(|days| valid_retention(*days));
    }
    if let Some(f) = value.as_f64()
        && f >= 0.0
        && f.fract() == 0.0
        && f <= f64::from(u32::MAX)
    {
        let days = f as u32;
        return valid_retention(days).then_some(days);
    }
    if let Some(s) = value.as_str() {
        return s.parse::<u32>().ok().filter(|days| valid_retention(*days));
    }
    None
}

pub fn normalize_settings(raw: &Value, base: &Settings) -> Settings {
    let Some(map) = raw.as_object() else {
        return base.clone();
    };
    let retention_days = map
        .get("retentionDays")
        .and_then(parse_retention_value)
        .unwrap_or(base.retention_days);
    let excluded_providers = map
        .get("excludedProviders")
        .and_then(Value::as_array)
        .map(|items| {
            let mut seen = BTreeSet::new();
            items
                .iter()
                .filter_map(Value::as_str)
                .filter(|item| seen.insert((*item).to_owned()))
                .map(str::to_owned)
                .collect()
        })
        .unwrap_or_else(|| base.excluded_providers.clone());
    let include_remote = map
        .get("includeRemote")
        .and_then(Value::as_bool)
        .unwrap_or(base.include_remote);
    let record_title = map
        .get("recordTitle")
        .and_then(Value::as_bool)
        .unwrap_or(base.record_title);
    let follow_hidden = map
        .get("followHidden")
        .and_then(Value::as_bool)
        .unwrap_or(base.follow_hidden);
    Settings {
        retention_days,
        retention_invalid: false,
        excluded_providers,
        include_remote,
        record_title,
        follow_hidden,
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RetentionCheck {
    Missing,
    Valid(u32),
    Invalid,
}

pub fn strict_retention(raw: &Value) -> RetentionCheck {
    let Some(map) = raw.as_object() else {
        return RetentionCheck::Invalid;
    };
    match map.get("retentionDays") {
        None | Some(Value::Null) => RetentionCheck::Missing,
        Some(value) => match parse_retention_value(value) {
            Some(days) => RetentionCheck::Valid(days),
            None => RetentionCheck::Invalid,
        },
    }
}

impl Settings {
    pub fn read(env: &Env) -> Self {
        let retention_raw: Value = env.setting("retentionDays");
        let (retention_days, retention_invalid) = match &retention_raw {
            Value::Null => (DEFAULT_RETENTION, false),
            other => match parse_retention_value(other) {
                Some(days) => (days, false),
                None => (LOST_RETENTION, true),
            },
        };
        let excluded_raw: Vec<String> = env.setting("excludedProviders");
        let mut seen = BTreeSet::new();
        let excluded_providers = excluded_raw
            .into_iter()
            .filter(|item| seen.insert(item.clone()))
            .collect();
        let bool_or_true = |key: &str| match env.setting::<Value>(key) {
            Value::Bool(value) => value,
            _ => true,
        };
        Self {
            retention_days,
            retention_invalid,
            excluded_providers,
            include_remote: bool_or_true("includeRemote"),
            record_title: bool_or_true("recordTitle"),
            follow_hidden: bool_or_true("followHidden"),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Record {
    #[serde(skip)]
    pub day: String,
    pub key: String,
    pub provider: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub provider_name: String,
    pub session_id: String,
    pub title: Option<String>,
    pub cwd: Option<String>,
    pub phase: String,
    pub model: Option<String>,
    pub remote_host: Option<String>,
    #[serde(default, skip_serializing_if = "is_false")]
    pub remote: bool,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub link: String,
    pub first_seen: u64,
    pub updated_at: u64,
}

impl Record {
    pub fn is_remote(&self) -> bool {
        self.remote || self.remote_host.as_deref().is_some_and(|host| !host.is_empty())
    }
}

pub fn phase_of(session: &Session) -> &'static str {
    if session.ended {
        return "ended";
    }
    match session.status {
        Status::Idle => "idle",
        Status::Working => "working",
        Status::Waiting => "waiting",
        Status::Done => "done",
        Status::Failed => "failed",
        _ => "unknown",
    }
}

fn non_empty(text: &str) -> Option<String> {
    let trimmed = text.trim();
    (!trimmed.is_empty()).then(|| text.to_owned())
}

pub fn record_from_session(session: &Session, now_ms: u64, day: String, record_title: bool) -> Record {
    Record {
        day,
        key: format!("{}:{}", session.agent, session.id),
        provider: session.agent.clone(),
        provider_name: session.agent_name.clone(),
        session_id: session.id.clone(),
        title: if record_title { non_empty(&session.title) } else { None },
        cwd: non_empty(&session.folder),
        phase: phase_of(session).to_owned(),
        model: None,
        remote_host: None,
        remote: session.remote,
        link: session.link.clone(),
        first_seen: now_ms,
        updated_at: session.updated_ms,
    }
}

fn as_u64(value: Option<&Value>) -> u64 {
    match value {
        Some(Value::Number(number)) => number
            .as_u64()
            .or_else(|| number.as_f64().filter(|f| *f >= 0.0).map(|f| f as u64))
            .unwrap_or(0),
        _ => 0,
    }
}

fn opt_string(value: Option<&Value>, drop_empty: bool) -> Option<String> {
    let text = value.and_then(Value::as_str)?;
    if drop_empty && text.is_empty() {
        None
    } else {
        Some(text.to_owned())
    }
}

pub fn parse_line(line: &str, day: &str) -> Option<Record> {
    let trimmed = line.trim();
    if trimmed.is_empty() {
        return None;
    }
    let value: Value = serde_json::from_str(trimmed).ok()?;
    let map = value.as_object()?;
    let key = map.get("key")?.as_str()?.to_owned();
    let provider = map.get("provider")?.as_str()?.to_owned();
    let session_id = map.get("sessionId")?.as_str()?.to_owned();
    let remote_host = opt_string(map.get("remoteHost"), true);
    let remote = map.get("remote").and_then(Value::as_bool).unwrap_or(false) || remote_host.is_some();
    Some(Record {
        day: day.to_owned(),
        key,
        provider,
        provider_name: opt_string(map.get("providerName"), false).unwrap_or_default(),
        session_id,
        title: opt_string(map.get("title"), false),
        cwd: opt_string(map.get("cwd"), false),
        phase: opt_string(map.get("phase"), false).unwrap_or_default(),
        model: opt_string(map.get("model"), true),
        remote_host,
        remote,
        link: opt_string(map.get("link"), false).unwrap_or_default(),
        first_seen: as_u64(map.get("firstSeen")),
        updated_at: as_u64(map.get("updatedAt")),
    })
}

pub fn merge_record(old: Option<&Record>, record: Record) -> Record {
    let Some(old) = old else {
        return record;
    };
    Record {
        day: record.day,
        key: record.key,
        provider: record.provider,
        provider_name: if record.provider_name.is_empty() { old.provider_name.clone() } else { record.provider_name },
        session_id: record.session_id,
        title: record.title.filter(|t| !t.is_empty()).or_else(|| old.title.clone()),
        cwd: record.cwd.filter(|c| !c.is_empty()).or_else(|| old.cwd.clone()),
        phase: record.phase,
        model: record.model.filter(|m| !m.is_empty()).or_else(|| old.model.clone()),
        remote_host: record.remote_host.filter(|h| !h.is_empty()).or_else(|| old.remote_host.clone()),
        remote: record.remote || old.remote,
        link: if record.link.is_empty() { old.link.clone() } else { record.link },
        first_seen: if old.first_seen > 0 { old.first_seen } else { record.first_seen },
        updated_at: record.updated_at,
    }
}

pub fn record_changed(old: Option<&Record>, next: &Record) -> bool {
    match old {
        None => true,
        Some(old) => {
            old.updated_at != next.updated_at
                || old.phase != next.phase
                || old.title != next.title
                || old.cwd != next.cwd
                || old.model != next.model
                || old.remote_host != next.remote_host
                || old.remote != next.remote
                || old.link != next.link
        }
    }
}

pub fn folder_name(cwd: &str) -> &str {
    cwd.rsplit(['/', '\\'])
        .find(|part| !part.is_empty())
        .unwrap_or(cwd)
}

pub fn matches_query(record: &Record, keyword_lower: &str) -> bool {
    if keyword_lower.is_empty() {
        return true;
    }
    let fields = [
        record.title.as_deref().unwrap_or(""),
        record.cwd.as_deref().unwrap_or(""),
        record.model.as_deref().unwrap_or(""),
        record.remote_host.as_deref().unwrap_or(""),
        record.session_id.as_str(),
    ];
    fields.into_iter().any(|field| field.to_lowercase().contains(keyword_lower))
}

pub struct DayGroup<'a> {
    pub day: String,
    pub records: Vec<&'a Record>,
}

pub fn group_by_day<'a>(records: impl IntoIterator<Item = &'a Record>) -> Vec<DayGroup<'a>> {
    let mut map: BTreeMap<String, Vec<&'a Record>> = BTreeMap::new();
    for record in records {
        map.entry(record.day.clone()).or_default().push(record);
    }
    let mut groups: Vec<DayGroup<'a>> = map
        .into_iter()
        .rev()
        .map(|(day, mut list)| {
            list.sort_by(|left, right| {
                right
                    .updated_at
                    .cmp(&left.updated_at)
                    .then_with(|| left.key.cmp(&right.key))
            });
            DayGroup { day, records: list }
        })
        .collect();
    groups.retain(|group| !group.records.is_empty());
    groups
}
