use std::collections::BTreeSet;

use serde::{Deserialize, Serialize};

pub const DAY_MS: u64 = 86_400_000;
pub const MINUTE_MS: u64 = 60_000;
pub const MAX_HISTORY: usize = 60;
pub const SCHEDULE_TIMER: &str = "scheduled-backup";
pub const RETRY_TIMER: &str = "scheduled-retry";

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum TabId {
    #[default]
    Export,
    Import,
    Snapshots,
}

impl TabId {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Export => "export",
            Self::Import => "import",
            Self::Snapshots => "snapshots",
        }
    }

    pub fn parse(text: &str) -> Self {
        match text {
            "import" => Self::Import,
            "snapshots" => Self::Snapshots,
            _ => Self::Export,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum BackupKind {
    Settings,
    Profile,
    Archive,
    Scheduled,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct BackupRecord {
    pub id: String,
    pub kind: BackupKind,
    pub name: String,
    pub path: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub zip_path: Option<String>,
    pub created_ms: u64,
    pub size: u64,
    pub items: u32,
    pub pinned: bool,
}

impl BackupRecord {
    pub fn all_paths(&self) -> Vec<String> {
        let mut out = vec![self.path.clone()];
        if let Some(zip) = &self.zip_path
            && !zip.is_empty()
            && zip != &self.path
        {
            out.push(zip.clone());
        }
        out
    }
}

impl Default for BackupRecord {
    fn default() -> Self {
        Self {
            id: String::new(),
            kind: BackupKind::Settings,
            name: String::new(),
            path: String::new(),
            zip_path: None,
            created_ms: 0,
            size: 0,
            items: 0,
            pinned: false,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Period {
    Daily,
    Every3Days,
    Weekly,
}

impl Period {
    pub fn parse(text: &str) -> Self {
        match text {
            "every3days" => Self::Every3Days,
            "weekly" => Self::Weekly,
            _ => Self::Daily,
        }
    }

    pub fn days(self) -> u64 {
        match self {
            Self::Daily => 1,
            Self::Every3Days => 3,
            Self::Weekly => 7,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct DateTimeParts {
    pub year: i32,
    pub month: u32,
    pub day: u32,
    pub hour: u32,
    pub minute: u32,
    pub second: u32,
}

pub fn civil_from_ms(ms: u64) -> DateTimeParts {
    let total_secs = ms / 1000;
    let secs_of_day = (total_secs % 86_400) as u32;
    let days = (total_secs / 86_400) as i64;
    let (year, month, day) = civil_from_days(days);
    DateTimeParts {
        year,
        month,
        day,
        hour: secs_of_day / 3600,
        minute: (secs_of_day % 3600) / 60,
        second: secs_of_day % 60,
    }
}

fn civil_from_days(z: i64) -> (i32, u32, u32) {
    let z = z + 719_468;
    let era = if z >= 0 { z } else { z - 146_096 } / 146_097;
    let doe = (z - era * 146_097) as u64;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let y = yoe as i64 + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = y + i64::from(m <= 2);
    (year as i32, m as u32, d as u32)
}

pub fn local_ms_with_offset(utc_ms: u64, now_ms: u64, boot_local_ms: u64, offset_min: Option<i32>) -> u64 {
    let offset_ms = match offset_min {
        Some(min) => i64::from(min) * MINUTE_MS as i64,
        None => (boot_local_ms as i64).saturating_sub(now_ms as i64),
    };
    (utc_ms as i64).saturating_add(offset_ms).max(0) as u64
}

pub fn iso_utc(utc_ms: u64) -> String {
    let p = civil_from_ms(utc_ms);
    format!(
        "{:04}-{:02}-{:02}T{:02}:{:02}:{:02}.{:03}Z",
        p.year,
        p.month,
        p.day,
        p.hour,
        p.minute,
        p.second,
        utc_ms % 1000
    )
}

pub fn file_stamp(local_ms: u64) -> String {
    let p = civil_from_ms(local_ms);
    format!("{:04}-{:02}-{:02}-{:02}{:02}", p.year, p.month, p.day, p.hour, p.minute)
}

pub fn display_time(local_ms: u64) -> String {
    let p = civil_from_ms(local_ms);
    format!("{:04}-{:02}-{:02} {:02}:{:02}", p.year, p.month, p.day, p.hour, p.minute)
}

pub fn settings_file_name(local_ms: u64) -> String {
    format!("fuyu-settings-{}.json", file_stamp(local_ms))
}

pub fn profile_file_name(local_ms: u64) -> String {
    format!("fuyu-profile-{}.fuyu-profile", file_stamp(local_ms))
}

pub fn scheduled_file_name(local_ms: u64) -> String {
    format!("fuyu-scheduled-{}.json", file_stamp(local_ms))
}

pub fn archive_file_name(local_ms: u64) -> String {
    format!("fuyu-backup-{}.zip", file_stamp(local_ms))
}

pub fn parse_hhmm(text: &str) -> (u32, u32) {
    let trimmed = text.trim();
    if let Some((h, m)) = trimmed.split_once(':')
        && let (Ok(hour), Ok(minute)) = (h.trim().parse::<u32>(), m.trim().parse::<u32>())
        && hour < 24
        && minute < 60
    {
        return (hour, minute);
    }
    (3, 0)
}

pub fn next_run_utc_ms(
    now_utc_ms: u64,
    utc_offset_min: i32,
    period: Period,
    hhmm: &str,
    last_run_utc_ms: Option<u64>,
) -> u64 {
    let offset_ms = i64::from(utc_offset_min) * MINUTE_MS as i64;
    let now_local = (now_utc_ms as i64).saturating_add(offset_ms).max(0) as u64;
    let (hour, minute) = parse_hhmm(hhmm);
    let target_of_day = u64::from(hour) * 3_600_000 + u64::from(minute) * MINUTE_MS;
    let today_start = (now_local / DAY_MS) * DAY_MS;
    let mut candidate_local = today_start + target_of_day;
    if candidate_local <= now_local {
        candidate_local += DAY_MS;
    }
    if let Some(last_utc) = last_run_utc_ms {
        let period_ms = period.days() * DAY_MS;
        let last_local = (last_utc as i64).saturating_add(offset_ms).max(0) as u64;
        let last_day = (last_local / DAY_MS) * DAY_MS;
        let earliest_day = last_day + period_ms;
        if candidate_local < earliest_day + target_of_day {
            candidate_local = earliest_day + target_of_day;
        }
    }
    let utc = (candidate_local as i64).saturating_sub(offset_ms);
    utc.max(now_utc_ms as i64 + 1_000) as u64
}

pub fn format_bytes(bytes: u64) -> String {
    const KB: u64 = 1024;
    const MB: u64 = 1024 * 1024;
    if bytes >= MB {
        let tenths = (bytes * 10 + MB / 2) / MB;
        format!("{}.{} MB", tenths / 10, tenths % 10)
    } else if bytes >= KB {
        let tenths = (bytes * 10 + KB / 2) / KB;
        format!("{}.{} KB", tenths / 10, tenths % 10)
    } else {
        format!("{bytes} B")
    }
}

pub fn normalize_path(path: &str) -> String {
    path.trim().trim_matches('"').replace('\\', "/").trim_end_matches('/').to_owned()
}

pub fn join_path(folder: &str, name: &str) -> String {
    let base = normalize_path(folder);
    let child = name.trim_start_matches('/');
    if base.is_empty() { child.to_owned() } else { format!("{base}/{child}") }
}

pub fn file_name_of(path: &str) -> String {
    let clean = normalize_path(path);
    clean.rsplit('/').next().unwrap_or(&clean).to_owned()
}

pub fn unique_name(desired: &str, existing: &BTreeSet<String>) -> String {
    if !existing.contains(desired) {
        return desired.to_owned();
    }
    let (stem, ext) = match desired.rsplit_once('.') {
        Some((s, e)) if !s.is_empty() => (s, format!(".{e}")),
        _ => (desired, String::new()),
    };
    for index in 2..=9999 {
        let candidate = format!("{stem} ({index}){ext}");
        if !existing.contains(&candidate) {
            return candidate;
        }
    }
    format!("{stem} (overflow){ext}")
}

pub fn prune_scheduled(records: &mut Vec<BackupRecord>, keep: usize) -> Vec<BackupRecord> {
    let mut kept_scheduled = 0usize;
    let mut removed = Vec::new();
    let mut next = Vec::with_capacity(records.len());
    for record in records.drain(..) {
        if record.kind == BackupKind::Scheduled && !record.pinned {
            if kept_scheduled < keep {
                kept_scheduled += 1;
                next.push(record);
            } else {
                removed.push(record);
            }
        } else {
            next.push(record);
        }
    }
    *records = next;
    removed
}

pub fn trim_history(records: &mut Vec<BackupRecord>) {
    if records.len() <= MAX_HISTORY {
        return;
    }
    let mut unpinned_keep = MAX_HISTORY.saturating_sub(records.iter().filter(|r| r.pinned).count());
    records.retain(|record| {
        if record.pinned {
            true
        } else if unpinned_keep > 0 {
            unpinned_keep -= 1;
            true
        } else {
            false
        }
    });
}
