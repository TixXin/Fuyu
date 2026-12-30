use std::collections::HashSet;

use fuyu_system_data::fs::Kind;
use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::{
    host::{Facts, Host, join, slashes},
    pace::Pace,
};

const CACHE_MS: i64 = 30_000;
const REFRESH_GAP_MS: i64 = 2_000;
const MAX_SESSION_FILES: usize = 256;
const MAX_FILE_BYTES: u64 = 4 * 1024 * 1024;
const READ_CHUNK_BYTES: u64 = 256 * 1024;
const MAX_LINE_BYTES: usize = 256 * 1024;
const MAX_SNAPSHOT_BYTES: u64 = 4096;
const MAX_STALENESS_MS: i64 = 30 * 86_400_000;
const SEVEN_DAYS_MS: i64 = 7 * 86_400_000;
const DAY_MS: i64 = 86_400_000;

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct Credits {
    pub today: f64,
    pub seven_day: f64,
    pub total: f64,
    pub total_tokens: u64,
    pub sessions: usize,
}

#[derive(Debug, Clone, Default)]
pub struct Options {
    pub dir_setting: String,
    pub manual: bool,
    pub now: i64,
    pub local_now: i64,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct State {
    pub updated_ms: Option<i64>,
    pub credits: Option<Credits>,
    pub plan: Option<String>,
    pub editions: Vec<String>,
    pub no_sessions: bool,
    pace: Pace,
}

fn roots(facts: &Facts, dir_setting: &str) -> Vec<String> {
    if !dir_setting.trim().is_empty() {
        return vec![slashes(dir_setting)];
    }
    let mut dirs = Vec::new();
    if let Some(custom) = facts
        .var("WORKBUDDY_CONFIG_DIR")
        .and_then(|val| facts.expand(val))
    {
        dirs.push(custom);
    }
    for folder in [".workbuddy", ".workbuddy-ai"] {
        let candidate = join(&facts.home, folder);
        if !dirs.contains(&candidate) {
            dirs.push(candidate);
        }
    }
    dirs
}

pub fn plan_of(snapshot: &Value) -> Option<String> {
    let kind = snapshot["type"].as_str().unwrap_or_default();
    if matches!(kind, "enterprise" | "ioa") {
        return Some("enterprise".to_owned());
    }
    let edition = snapshot["editionType"]
        .as_str()
        .or_else(|| snapshot["edition_type"].as_str())
        .map(str::trim)
        .filter(|edition| !edition.is_empty())
        .map(str::to_ascii_lowercase);
    let is_pro = snapshot["isPro"].as_bool().unwrap_or(false);
    match edition.as_deref() {
        Some("free" | "experience") | None if is_pro => Some("pro".to_owned()),
        Some("experience") => Some("free".to_owned()),
        Some(edition) => Some(edition.to_owned()),
        None => None,
    }
}

async fn read_plan(host: &Host, roots: &[String], now: i64) -> Option<String> {
    let mut best: Option<(i64, Value)> = None;
    for root in roots {
        let path = join(root, "storage/skeleton/account-snapshot.json");
        let Some(text) = host.text(&path, MAX_SNAPSHOT_BYTES).await else {
            continue;
        };
        let Ok(value) = serde_json::from_str::<Value>(&text) else {
            continue;
        };
        let Some(primary) = value.get("primary") else {
            continue;
        };
        if primary["uid"].as_str().is_none_or(str::is_empty) {
            continue;
        }
        let Some(saved_at) = primary["savedAt"].as_i64() else {
            continue;
        };
        if now.saturating_sub(saved_at) <= MAX_STALENESS_MS
            && best.as_ref().is_none_or(|(prev, _)| saved_at > *prev)
        {
            best = Some((saved_at, primary.clone()));
        }
    }
    best.and_then(|(_, snapshot)| plan_of(&snapshot))
}

fn edition_of(root: &str) -> Option<&'static str> {
    match root.trim_end_matches('/').rsplit('/').next()? {
        ".workbuddy" => Some("cn"),
        ".workbuddy-ai" => Some("ai"),
        _ => None,
    }
}

pub struct Accumulator {
    day_start_ms: i64,
    week_start_ms: i64,
    seen_ids: HashSet<String>,
    sessions: HashSet<String>,
    saw_record: bool,
    today: f64,
    seven_day: f64,
    total: f64,
    total_tokens: u64,
    latest_ts: Option<i64>,
}

impl Accumulator {
    pub fn new(day_start_ms: i64, week_start_ms: i64) -> Self {
        Self {
            day_start_ms,
            week_start_ms,
            seen_ids: HashSet::new(),
            sessions: HashSet::new(),
            saw_record: false,
            today: 0.0,
            seven_day: 0.0,
            total: 0.0,
            total_tokens: 0,
            latest_ts: None,
        }
    }

    pub fn feed_line(&mut self, line: &str, fallback_ts: Option<i64>) {
        if !line.contains("sessionId") && !line.contains("providerData") {
            return;
        }
        let Ok(record) = serde_json::from_str::<Value>(line) else {
            return;
        };
        if let Some(session_id) = record["sessionId"].as_str().filter(|id| !id.is_empty()) {
            self.saw_record = true;
            self.sessions.insert(session_id.to_owned());
        }
        let ts = record["timestamp"].as_i64().or(fallback_ts);
        if let Some(at) = ts {
            self.latest_ts = Some(self.latest_ts.map_or(at, |prev| prev.max(at)));
        }
        let raw_usage = &record["providerData"]["rawUsage"];
        if !raw_usage.is_object() {
            return;
        }
        self.saw_record = true;
        if let Some(id) = record["id"].as_str().filter(|id| !id.is_empty())
            && !self.seen_ids.insert(id.to_owned())
        {
            return;
        }
        let credit = raw_usage["credit"]
            .as_f64()
            .or_else(|| raw_usage["credit"].as_str()?.trim().parse::<f64>().ok())
            .filter(|v| v.is_finite() && *v >= 0.0)
            .unwrap_or(0.0);
        let rec_tokens = raw_usage["total_tokens"].as_u64().unwrap_or(0);
        self.total += credit;
        self.total_tokens = self.total_tokens.saturating_add(rec_tokens);
        if let Some(at) = ts {
            if at >= self.week_start_ms {
                self.seven_day += credit;
            }
            if at >= self.day_start_ms {
                self.today += credit;
            }
        }
    }

    pub fn finish(self, now: i64) -> Option<(Credits, i64)> {
        if !self.saw_record {
            return None;
        }
        let round2 = |v: f64| (v * 100.0).round() / 100.0;
        Some((
            Credits {
                today: round2(self.today),
                seven_day: round2(self.seven_day),
                total: round2(self.total),
                total_tokens: self.total_tokens,
                sessions: self.sessions.len().max(1),
            },
            self.latest_ts.unwrap_or(now),
        ))
    }
}

pub async fn read(host: Host, facts: Facts, options: Options, mut state: State) -> State {
    let gap = if options.manual {
        REFRESH_GAP_MS
    } else {
        CACHE_MS
    };
    if state.pace.tried_ms > 0 && options.now - state.pace.tried_ms < gap {
        return state;
    }
    let dirs = roots(&facts, &options.dir_setting);
    let mut files: Vec<(i64, String, u64, Option<&'static str>)> = Vec::new();
    for root in &dirs {
        let edition = edition_of(root);
        let projects = join(root, "projects");
        for project in host.list(&projects).await {
            if project.kind != Kind::Dir {
                continue;
            }
            let folder = join(&projects, &project.name);
            for entry in host.list(&folder).await {
                if entry.kind == Kind::File && entry.name.ends_with(".jsonl") {
                    files.push((
                        entry.modified_ms.unwrap_or(0),
                        join(&folder, &entry.name),
                        entry.size,
                        edition,
                    ));
                }
            }
        }
    }
    fuyu_plugin::sort_few(&mut files, |a, b| b.0.cmp(&a.0).then_with(|| b.1.cmp(&a.1)));
    files.truncate(MAX_SESSION_FILES);
    state.plan = read_plan(&host, &dirs, options.now).await;
    if files.is_empty() {
        state.credits = None;
        state.updated_ms = None;
        state.editions.clear();
        state.no_sessions = true;
        state.pace.worked(options.now, CACHE_MS);
        return state;
    }
    let mut editions = Vec::new();
    for (_, _, _, edition) in &files {
        if let Some(edition) = edition
            && !editions.iter().any(|known| known == edition)
        {
            editions.push((*edition).to_owned());
        }
    }
    let day_start = options.now - options.local_now.rem_euclid(DAY_MS);
    let mut accum = Accumulator::new(day_start, options.now.saturating_sub(SEVEN_DAYS_MS));
    for (modified, path, size, _) in &files {
        let fallback_ts = (*modified > 0).then_some(*modified);
        let mut offset = 0u64;
        let mut carry = Vec::new();
        while offset < MAX_FILE_BYTES {
            let ask = READ_CHUNK_BYTES.min(MAX_FILE_BYTES - offset);
            let piece = if *size > READ_CHUNK_BYTES {
                host.fetch(path, offset, Some(ask)).await
            } else {
                host.bytes(path, offset, Some(ask)).await
            };
            let Some(bytes) = piece else {
                break;
            };
            if bytes.is_empty() {
                break;
            }
            let short = (bytes.len() as u64) < ask;
            offset += bytes.len() as u64;
            let mut slice = bytes.as_slice();
            while let Some(pos) = slice.iter().position(|&b| b == b'\n') {
                if carry.is_empty() {
                    if pos <= MAX_LINE_BYTES {
                        accum.feed_line(&String::from_utf8_lossy(&slice[..pos]), fallback_ts);
                    }
                } else {
                    if carry.len() + pos <= MAX_LINE_BYTES {
                        carry.extend_from_slice(&slice[..pos]);
                        accum.feed_line(&String::from_utf8_lossy(&carry), fallback_ts);
                    }
                    carry.clear();
                }
                slice = &slice[pos + 1..];
            }
            if !slice.is_empty() && carry.len() + slice.len() <= MAX_LINE_BYTES {
                carry.extend_from_slice(slice);
            } else if !slice.is_empty() {
                carry.clear();
            }
            if short {
                break;
            }
        }
        if !carry.is_empty() && carry.len() <= MAX_LINE_BYTES {
            accum.feed_line(&String::from_utf8_lossy(&carry), fallback_ts);
        }
    }
    match accum.finish(options.now) {
        Some((credits, latest)) => {
            state.credits = Some(credits);
            state.updated_ms = Some(latest);
            state.editions = editions;
            state.no_sessions = false;
        }
        None => {
            state.credits = None;
            state.updated_ms = None;
            state.editions = editions;
            state.no_sessions = false;
        }
    }
    state.pace.worked(options.now, CACHE_MS);
    state
}
