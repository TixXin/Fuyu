use std::{fs, path::Path};

use chrono::{Datelike, Local, TimeZone, Timelike};
use serde::{Deserialize, Serialize};
use serde_json::Value;

pub(crate) const TIDE_FILE_NAME: &str = "agent-tide.json";
pub(crate) const TIDE_SLOTS: usize = 96;
pub(crate) const TIDE_SLOT_MINUTES: usize = 15;
const MAX_SESSIONS: usize = 400;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum TideGroup {
    Claude,
    Codex,
    Other,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TideSlots {
    pub claude: Vec<u32>,
    pub codex: Vec<u32>,
    pub other: Vec<u32>,
}

impl TideSlots {
    fn empty() -> Self {
        Self {
            claude: vec![0; TIDE_SLOTS],
            codex: vec![0; TIDE_SLOTS],
            other: vec![0; TIDE_SLOTS],
        }
    }

    fn group(&self, group: TideGroup) -> &[u32] {
        match group {
            TideGroup::Claude => &self.claude,
            TideGroup::Codex => &self.codex,
            TideGroup::Other => &self.other,
        }
    }

    fn group_mut(&mut self, group: TideGroup) -> &mut Vec<u32> {
        match group {
            TideGroup::Claude => &mut self.claude,
            TideGroup::Codex => &mut self.codex,
            TideGroup::Other => &mut self.other,
        }
    }
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TideSessions {
    pub claude: Vec<String>,
    pub codex: Vec<String>,
    pub other: Vec<String>,
}

impl TideSessions {
    fn group(&self, group: TideGroup) -> &[String] {
        match group {
            TideGroup::Claude => &self.claude,
            TideGroup::Codex => &self.codex,
            TideGroup::Other => &self.other,
        }
    }

    fn group_mut(&mut self, group: TideGroup) -> &mut Vec<String> {
        match group {
            TideGroup::Claude => &mut self.claude,
            TideGroup::Codex => &mut self.codex,
            TideGroup::Other => &mut self.other,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TideDay {
    pub day: String,
    pub slots: TideSlots,
    pub sessions: TideSessions,
    pub last_active_at: Option<i64>,
}

#[derive(Debug, Clone, Copy)]
pub(crate) struct TideSessionInput<'a> {
    pub(crate) provider: &'a str,
    pub(crate) session_id: &'a str,
    pub(crate) phase: &'a str,
}

pub(crate) fn tide_group(provider: &str) -> TideGroup {
    match provider {
        "claudeCode" => TideGroup::Claude,
        "codex" => TideGroup::Codex,
        _ => TideGroup::Other,
    }
}

pub(crate) fn empty_tide(day: &str) -> TideDay {
    TideDay {
        day: day.to_owned(),
        slots: TideSlots::empty(),
        sessions: TideSessions::default(),
        last_active_at: None,
    }
}

pub(crate) fn local_day_and_slot(now_ms: i64) -> (String, usize) {
    let dt = Local
        .timestamp_millis_opt(now_ms)
        .single()
        .unwrap_or_else(Local::now);
    let day = format!("{:04}-{:02}-{:02}", dt.year(), dt.month(), dt.day());
    let slot = ((dt.hour() as usize * 60 + dt.minute() as usize) / TIDE_SLOT_MINUTES).min(TIDE_SLOTS - 1);
    (day, slot)
}

fn normalize_counts(value: Option<&Value>) -> Vec<u32> {
    let list = value.and_then(Value::as_array);
    (0..TIDE_SLOTS)
        .map(|index| {
            list.and_then(|items| items.get(index))
                .and_then(Value::as_f64)
                .filter(|count| count.is_finite() && *count > 0.0)
                .map_or(0, |count| (count.round() as u32).min(99))
        })
        .collect()
}

fn normalize_ids(value: Option<&Value>) -> Vec<String> {
    let Some(items) = value.and_then(Value::as_array) else { return Vec::new() };
    let mut out: Vec<String> = Vec::new();
    for item in items {
        let Some(id) = item.as_str().filter(|id| !id.is_empty()) else { continue };
        if !out.iter().any(|existing| existing == id) {
            out.push(id.to_owned());
        }
    }
    if out.len() > MAX_SESSIONS {
        let excess = out.len() - MAX_SESSIONS;
        out.drain(..excess);
    }
    out
}

pub(crate) fn normalize_tide_value(value: Option<&Value>, today: &str) -> TideDay {
    let Some(saved) = value.and_then(Value::as_object) else { return empty_tide(today) };
    if saved.get("day").and_then(Value::as_str) != Some(today) {
        return empty_tide(today);
    }
    let slots = saved.get("slots").and_then(Value::as_object);
    let sessions = saved.get("sessions").and_then(Value::as_object);
    let last_active_at = saved
        .get("lastActiveAt")
        .and_then(Value::as_f64)
        .filter(|value| value.is_finite())
        .map(|value| value as i64);
    TideDay {
        day: today.to_owned(),
        slots: TideSlots {
            claude: normalize_counts(slots.and_then(|s| s.get("claude"))),
            codex: normalize_counts(slots.and_then(|s| s.get("codex"))),
            other: normalize_counts(slots.and_then(|s| s.get("other"))),
        },
        sessions: TideSessions {
            claude: normalize_ids(sessions.and_then(|s| s.get("claude"))),
            codex: normalize_ids(sessions.and_then(|s| s.get("codex"))),
            other: normalize_ids(sessions.and_then(|s| s.get("other"))),
        },
        last_active_at,
    }
}

pub(crate) fn record_tide_at(
    tide: &TideDay,
    sessions: &[TideSessionInput<'_>],
    today: &str,
    slot: usize,
    now_ms: i64,
) -> (TideDay, bool) {
    let slot = slot.min(TIDE_SLOTS - 1);
    let same_day = tide.day == today;
    let base = if same_day { tide.clone() } else { empty_tide(today) };
    let running: Vec<&TideSessionInput<'_>> = sessions.iter().filter(|session| session.phase == "running").collect();
    if running.is_empty() {
        return (base, !same_day);
    }
    let mut next = base.clone();
    next.last_active_at = Some(now_ms);
    let mut changed = !same_day;
    for group in [TideGroup::Claude, TideGroup::Codex, TideGroup::Other] {
        let members: Vec<&TideSessionInput<'_>> = running
            .iter()
            .copied()
            .filter(|session| tide_group(session.provider) == group)
            .collect();
        if members.is_empty() {
            continue;
        }
        let count = (members.len() as u32).min(99);
        if count > base.slots.group(group)[slot] {
            next.slots.group_mut(group)[slot] = count;
            changed = true;
        }
        let existing = base.sessions.group(group);
        let mut fresh: Vec<String> = Vec::new();
        for member in members {
            if !member.session_id.is_empty()
                && !existing.iter().any(|id| id == member.session_id)
                && !fresh.iter().any(|id| id == member.session_id)
            {
                fresh.push(member.session_id.to_owned());
            }
        }
        if !fresh.is_empty() {
            let list = next.sessions.group_mut(group);
            list.extend(fresh);
            if list.len() > MAX_SESSIONS {
                let excess = list.len() - MAX_SESSIONS;
                list.drain(..excess);
            }
            changed = true;
        }
    }
    let minute = |time: Option<i64>| time.map(|ms| ms.div_euclid(60_000));
    if changed || minute(base.last_active_at) != minute(Some(now_ms)) {
        (next, true)
    } else {
        (base, false)
    }
}

pub(crate) fn record_tide(tide: &TideDay, sessions: &[TideSessionInput<'_>], now_ms: i64) -> (TideDay, bool) {
    let (today, slot) = local_day_and_slot(now_ms);
    record_tide_at(tide, sessions, &today, slot, now_ms)
}

pub(crate) fn load_tide(home: &Path, today: &str) -> TideDay {
    let Ok(text) = fs::read_to_string(home.join(TIDE_FILE_NAME)) else {
        return empty_tide(today);
    };
    let parsed = serde_json::from_str::<Value>(text.trim_start_matches('\u{feff}')).ok();
    normalize_tide_value(parsed.as_ref(), today)
}

pub(crate) fn save_tide(home: &Path, tide: &TideDay) -> Result<(), String> {
    fs::create_dir_all(home).map_err(|error| error.to_string())?;
    let bytes = serde_json::to_vec(tide).map_err(|error| error.to_string())?;
    crate::fs_write::replace_file(&home.join(TIDE_FILE_NAME), &bytes).map_err(|error| error.to_string())
}

#[cfg(test)]
#[path = "tide_tests.rs"]
mod tests;
