use std::{
    collections::{BTreeMap, HashSet},
    fs,
    path::Path,
};

use chrono::{Datelike, FixedOffset, Local, NaiveDate, NaiveTime, Offset, TimeZone, Timelike, Utc};
use serde::{Deserialize, Serialize};

use super::{
    model::is_date,
    rollover::{add_days, parse_ymd},
};

pub const SEEN_FILE_NAME: &str = "todo-reminder-seen.json";
const MAX_KEYS_PER_DAY: usize = 200;

pub trait LocalClock {
    fn logical_date(&self, now_ms: i64, day_start_hour: u8) -> String;
    fn local_time_ms(&self, date: &str, hours: u8, minutes: u8) -> Option<i64>;
    fn next_day_boundary_ms(&self, now_ms: i64, day_start_hour: u8) -> i64;
}

pub struct SystemLocalClock;

fn local_ms_for_naive(date: NaiveDate, hours: u8, minutes: u8) -> Option<i64> {
    let time = NaiveTime::from_hms_opt(u32::from(hours), u32::from(minutes), 0)?;
    let naive = date.and_time(time);
    let resolved = Local
        .from_local_datetime(&naive)
        .earliest()
        .or_else(|| Local.from_local_datetime(&naive).latest())?;
    Some(resolved.timestamp_millis())
}

fn format_naive_date(date: NaiveDate) -> String {
    format!("{:04}-{:02}-{:02}", date.year(), date.month(), date.day())
}

impl LocalClock for SystemLocalClock {
    fn logical_date(&self, now_ms: i64, day_start_hour: u8) -> String {
        let boundary = day_start_hour.min(23);
        let dt = Utc
            .timestamp_millis_opt(now_ms)
            .single()
            .map(|utc| utc.with_timezone(&Local))
            .unwrap_or_else(Local::now);
        let mut date = dt.date_naive();
        if boundary > 0 && dt.hour() < u32::from(boundary) {
            date = date.pred_opt().unwrap_or(date);
        }
        format_naive_date(date)
    }

    fn local_time_ms(&self, date: &str, hours: u8, minutes: u8) -> Option<i64> {
        let (year, month, day) = parse_ymd(date)?;
        let naive = NaiveDate::from_ymd_opt(year, month, day)?;
        local_ms_for_naive(naive, hours, minutes)
    }

    fn next_day_boundary_ms(&self, now_ms: i64, day_start_hour: u8) -> i64 {
        let boundary = day_start_hour.min(23);
        let dt = Utc
            .timestamp_millis_opt(now_ms)
            .single()
            .map(|utc| utc.with_timezone(&Local))
            .unwrap_or_else(Local::now);
        let today = dt.date_naive();
        if let Some(today_ms) = local_ms_for_naive(today, boundary, 0) {
            if today_ms > now_ms {
                return today_ms;
            }
        }
        let tomorrow = today.succ_opt().unwrap_or(today);
        local_ms_for_naive(tomorrow, boundary, 0)
            .unwrap_or(now_ms + 60_000)
            .max(now_ms + 1_000)
    }
}

pub struct FixedOffsetClock(pub i32);

impl FixedOffsetClock {
    fn offset(&self) -> FixedOffset {
        FixedOffset::east_opt(self.0).unwrap_or_else(|| Utc.fix())
    }
}

impl LocalClock for FixedOffsetClock {
    fn logical_date(&self, now_ms: i64, day_start_hour: u8) -> String {
        let boundary = day_start_hour.min(23);
        let offset = self.offset();
        let dt = Utc
            .timestamp_millis_opt(now_ms)
            .single()
            .map(|utc| utc.with_timezone(&offset))
            .unwrap_or_else(|| Utc::now().with_timezone(&offset));
        let mut date = dt.date_naive();
        if boundary > 0 && dt.hour() < u32::from(boundary) {
            date = date.pred_opt().unwrap_or(date);
        }
        format_naive_date(date)
    }

    fn local_time_ms(&self, date: &str, hours: u8, minutes: u8) -> Option<i64> {
        let (year, month, day) = parse_ymd(date)?;
        let naive = NaiveDate::from_ymd_opt(year, month, day)?.and_hms_opt(u32::from(hours), u32::from(minutes), 0)?;
        let offset = FixedOffset::east_opt(self.0)?;
        Some(offset.from_local_datetime(&naive).single()?.timestamp_millis())
    }

    fn next_day_boundary_ms(&self, now_ms: i64, day_start_hour: u8) -> i64 {
        let boundary = day_start_hour.min(23);
        let offset = self.offset();
        let dt = Utc
            .timestamp_millis_opt(now_ms)
            .single()
            .map(|utc| utc.with_timezone(&offset))
            .unwrap_or_else(|| Utc::now().with_timezone(&offset));
        let today = dt.date_naive();
        let today_str = format_naive_date(today);
        if let Some(today_ms) = self.local_time_ms(&today_str, boundary, 0) {
            if today_ms > now_ms {
                return today_ms;
            }
        }
        let tomorrow = format_naive_date(today.succ_opt().unwrap_or(today));
        self.local_time_ms(&tomorrow, boundary, 0)
            .unwrap_or(now_ms + 60_000)
            .max(now_ms + 1_000)
    }
}

pub fn logical_todo_time_ms(
    clock: &impl LocalClock,
    date: &str,
    hours: u8,
    minutes: u8,
    day_start_hour: u8,
) -> Option<i64> {
    if !is_date(date) {
        return None;
    }
    let boundary = day_start_hour.min(23);
    if boundary > 0 && hours < boundary {
        let next = add_days(date, 1)?;
        clock.local_time_ms(&next, hours, minutes)
    } else {
        clock.local_time_ms(date, hours, minutes)
    }
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
struct PersistedSeenRing {
    version: u32,
    days: BTreeMap<String, Vec<String>>,
}

#[derive(Debug, Clone, Default)]
pub struct ReminderSeenStore {
    days: BTreeMap<String, Vec<String>>,
    dirty: bool,
}

impl ReminderSeenStore {
    pub fn load(path: &Path) -> Self {
        let Ok(text) = fs::read_to_string(path) else {
            return Self::default();
        };
        Self::parse(&text)
    }

    pub fn parse(text: &str) -> Self {
        let Ok(ring) = serde_json::from_str::<PersistedSeenRing>(text) else {
            return Self::default();
        };
        if ring.version != 1 {
            return Self::default();
        }
        let mut days = BTreeMap::new();
        for (date, list) in ring.days {
            if !is_date(&date) {
                continue;
            }
            let mut seen = HashSet::new();
            let mut kept = Vec::new();
            for item in list {
                if !item.trim().is_empty() && seen.insert(item.clone()) {
                    kept.push(item);
                    if kept.len() >= MAX_KEYS_PER_DAY {
                        break;
                    }
                }
            }
            if !kept.is_empty() {
                days.insert(date, kept);
            }
        }
        Self { days, dirty: false }
    }

    pub fn save_if_dirty(&mut self, path: &Path) -> Result<(), String> {
        if !self.dirty {
            return Ok(());
        }
        let ring = PersistedSeenRing {
            version: 1,
            days: self.days.clone(),
        };
        let bytes = serde_json::to_vec(&ring).map_err(|error| error.to_string())?;
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent).map_err(|error| error.to_string())?;
        }
        fuyu_base::fs_write::replace_file(path, &bytes).map_err(|error| error.to_string())?;
        self.dirty = false;
        Ok(())
    }

    pub fn prune(&mut self, logical_date: &str) -> bool {
        let (Some(oldest), Some(newest)) = (add_days(logical_date, -1), add_days(logical_date, 1)) else {
            return false;
        };
        let before = self.days.len();
        self.days
            .retain(|date, _| date.as_str() >= oldest.as_str() && date.as_str() <= newest.as_str());
        let changed = self.days.len() != before;
        if changed {
            self.dirty = true;
        }
        changed
    }

    pub fn has(&self, date: &str, key: &str) -> bool {
        self.days.get(date).is_some_and(|list| list.iter().any(|item| item == key))
    }

    pub fn add(&mut self, date: &str, key: &str) -> bool {
        if !is_date(date) || key.is_empty() {
            return false;
        }
        let bucket = self.days.entry(date.to_string()).or_default();
        if bucket.iter().any(|item| item == key) {
            return false;
        }
        bucket.push(key.to_string());
        if bucket.len() > MAX_KEYS_PER_DAY {
            let drain = bucket.len() - MAX_KEYS_PER_DAY;
            bucket.drain(..drain);
        }
        self.dirty = true;
        true
    }
}
