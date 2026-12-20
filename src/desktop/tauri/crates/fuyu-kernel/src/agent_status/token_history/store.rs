use std::{
    collections::{BTreeMap, HashSet},
    fs,
    path::Path,
};

use chrono::{Datelike, Duration as Days, Local, NaiveDate, TimeZone};
use serde::{Deserialize, Serialize};

pub const HISTORY_FILE_NAME: &str = "agent-token-history.json";
pub const HISTORY_VERSION: u32 = 1;
pub const KEEP_DAYS: i64 = 400;
pub const MAX_FILE_ENTRIES: usize = 2000;
pub const MAX_HISTORY_BYTES: usize = 2 * 1024 * 1024;
const MAX_READ_BYTES: u64 = 8 * 1024 * 1024;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TokenCounts {
    #[serde(default)]
    pub input: u64,
    #[serde(default)]
    pub output: u64,
    #[serde(default)]
    pub cache_write: u64,
    #[serde(default)]
    pub cache_read: u64,
}

impl TokenCounts {
    pub fn is_empty(&self) -> bool {
        self.input == 0 && self.output == 0 && self.cache_write == 0 && self.cache_read == 0
    }

    pub fn add_assign(&mut self, other: Self) {
        self.input = self.input.saturating_add(other.input);
        self.output = self.output.saturating_add(other.output);
        self.cache_write = self.cache_write.saturating_add(other.cache_write);
        self.cache_read = self.cache_read.saturating_add(other.cache_read);
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DayTokens {
    #[serde(default)]
    pub claude: TokenCounts,
    #[serde(default)]
    pub codex: TokenCounts,
}

impl DayTokens {
    pub fn is_empty(&self) -> bool {
        self.claude.is_empty() && self.codex.is_empty()
    }

    pub fn add_source(&mut self, source: TokenSource, counts: TokenCounts) {
        match source {
            TokenSource::Claude => self.claude.add_assign(counts),
            TokenSource::Codex => self.codex.add_assign(counts),
        }
    }

    pub fn add_assign(&mut self, other: &Self) {
        self.claude.add_assign(other.claude);
        self.codex.add_assign(other.codex);
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum TokenSource {
    #[default]
    Claude,
    Codex,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct FileRecord {
    pub source: TokenSource,
    pub len: u64,
    pub mtime_ms: i64,
    #[serde(default)]
    pub days: BTreeMap<String, TokenCounts>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct HistoryStore {
    pub version: u32,
    #[serde(default)]
    pub updated_at: i64,
    #[serde(default)]
    pub days: BTreeMap<String, DayTokens>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub frozen: BTreeMap<String, DayTokens>,
    #[serde(default)]
    pub files: BTreeMap<String, FileRecord>,
}

impl Default for HistoryStore {
    fn default() -> Self {
        Self::new()
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TokenHistoryDay {
    pub date: String,
    pub claude: TokenCounts,
    pub codex: TokenCounts,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TokenHistoryResponse {
    pub days: Vec<TokenHistoryDay>,
    pub updated_at: i64,
    pub scanning: bool,
}

pub fn format_date(date: NaiveDate) -> String {
    format!("{:04}-{:02}-{:02}", date.year(), date.month(), date.day())
}

pub fn local_date(at_ms: i64) -> Option<NaiveDate> {
    Local.timestamp_millis_opt(at_ms).single().map(|dt| dt.date_naive())
}

pub fn local_date_key(at_ms: i64) -> Option<String> {
    local_date(at_ms).map(format_date)
}

pub fn cutoff_date(today: NaiveDate) -> NaiveDate {
    today - Days::days(KEEP_DAYS - 1)
}

pub fn cutoff_date_key(today: NaiveDate) -> String {
    format_date(cutoff_date(today))
}

pub fn cutoff_millis(today: NaiveDate) -> i64 {
    let date = cutoff_date(today);
    date.and_hms_opt(0, 0, 0)
        .and_then(|dt| Local.from_local_datetime(&dt).earliest())
        .map_or_else(
            || {
                let fallback = today - Days::days(KEEP_DAYS);
                fallback.and_hms_opt(0, 0, 0).map_or(0, |dt| dt.and_utc().timestamp_millis())
            },
            |dt| dt.timestamp_millis(),
        )
}

pub fn is_valid_date_key(text: &str) -> bool {
    NaiveDate::parse_from_str(text, "%Y-%m-%d").is_ok()
}

impl HistoryStore {
    pub fn new() -> Self {
        Self {
            version: HISTORY_VERSION,
            updated_at: 0,
            days: BTreeMap::new(),
            frozen: BTreeMap::new(),
            files: BTreeMap::new(),
        }
    }

    pub fn load(fuyu_home: &Path) -> Self {
        let path = fuyu_home.join(HISTORY_FILE_NAME);
        let Ok(metadata) = fs::metadata(&path) else {
            return Self::new();
        };
        if metadata.len() > MAX_READ_BYTES {
            return Self::new();
        }
        let Ok(text) = fs::read_to_string(&path) else {
            return Self::new();
        };
        let Ok(mut parsed) = serde_json::from_str::<Self>(text.trim_start_matches('\u{feff}')) else {
            return Self::new();
        };
        if parsed.version != HISTORY_VERSION {
            return Self::new();
        }
        parsed.sanitize();
        parsed
    }

    fn sanitize(&mut self) {
        self.frozen.retain(|date, counts| is_valid_date_key(date) && !counts.is_empty());
        for record in self.files.values_mut() {
            record.days.retain(|date, counts| is_valid_date_key(date) && !counts.is_empty());
        }
        self.rebuild_days();
    }

    pub fn rebuild_days(&mut self) {
        let mut totals: BTreeMap<String, DayTokens> = BTreeMap::new();
        for (date, frozen) in &self.frozen {
            if !frozen.is_empty() {
                totals.entry(date.clone()).or_default().add_assign(frozen);
            }
        }
        for record in self.files.values() {
            for (date, counts) in &record.days {
                if !counts.is_empty() {
                    totals.entry(date.clone()).or_default().add_source(record.source, *counts);
                }
            }
        }
        totals.retain(|_, day| !day.is_empty());
        self.days = totals;
    }

    pub fn upsert_file(&mut self, path_key: String, mut record: FileRecord) {
        record.days.retain(|date, counts| is_valid_date_key(date) && !counts.is_empty());
        self.files.insert(path_key, record);
    }

    pub fn remove_missing_files(&mut self, active: &HashSet<String>, today: &str) -> bool {
        let removed_keys: Vec<String> = self
            .files
            .keys()
            .filter(|key| !active.contains(*key))
            .cloned()
            .collect();
        if removed_keys.is_empty() {
            return false;
        }
        for key in removed_keys {
            if let Some(record) = self.files.remove(&key) {
                for (date, counts) in record.days {
                    if date.as_str() < today && !counts.is_empty() {
                        self.frozen.entry(date).or_default().add_source(record.source, counts);
                    }
                }
            }
        }
        true
    }

    fn evict_oldest_files(&mut self, count: usize, cutoff: Option<&str>) {
        if count == 0 || self.files.is_empty() {
            return;
        }
        let mut order: Vec<(i64, String)> = self
            .files
            .iter()
            .map(|(key, record)| (record.mtime_ms, key.clone()))
            .collect();
        order.sort();
        for (_, key) in order.into_iter().take(count) {
            if let Some(record) = self.files.remove(&key) {
                for (date, counts) in record.days {
                    if !counts.is_empty() && cutoff.is_none_or(|min| date.as_str() >= min) {
                        self.frozen.entry(date).or_default().add_source(record.source, counts);
                    }
                }
            }
        }
    }

    pub fn prune(&mut self, today: NaiveDate, max_files: usize) {
        let cutoff = cutoff_date_key(today);
        self.frozen.retain(|date, counts| date.as_str() >= cutoff.as_str() && !counts.is_empty());
        for record in self.files.values_mut() {
            record.days.retain(|date, counts| date.as_str() >= cutoff.as_str() && !counts.is_empty());
        }
        if self.files.len() > max_files {
            let excess = self.files.len() - max_files;
            self.evict_oldest_files(excess, Some(&cutoff));
        }
        self.rebuild_days();
    }

    pub fn serialize_capped(&mut self, max_bytes: usize) -> Result<Vec<u8>, String> {
        self.version = HISTORY_VERSION;
        self.rebuild_days();
        let mut bytes = serde_json::to_vec(self).map_err(|error| error.to_string())?;
        while bytes.len() > max_bytes && !self.files.is_empty() {
            let drop_count = (self.files.len() / 4).max(1);
            self.evict_oldest_files(drop_count, None);
            self.rebuild_days();
            bytes = serde_json::to_vec(self).map_err(|error| error.to_string())?;
        }
        while bytes.len() > max_bytes && !self.frozen.is_empty() {
            if let Some(oldest) = self.frozen.keys().next().cloned() {
                self.frozen.remove(&oldest);
            }
            self.rebuild_days();
            bytes = serde_json::to_vec(self).map_err(|error| error.to_string())?;
        }
        Ok(bytes)
    }

    pub fn save(&mut self, fuyu_home: &Path, max_bytes: usize) -> Result<(), String> {
        fs::create_dir_all(fuyu_home).map_err(|error| error.to_string())?;
        let bytes = self.serialize_capped(max_bytes)?;
        fuyu_base::fs_write::replace_file(&fuyu_home.join(HISTORY_FILE_NAME), &bytes)
            .map_err(|error| error.to_string())
    }

    pub fn to_response(&self, scanning: bool) -> TokenHistoryResponse {
        let days = self
            .days
            .iter()
            .filter(|(_, day)| !day.is_empty())
            .map(|(date, day)| TokenHistoryDay {
                date: date.clone(),
                claude: day.claude,
                codex: day.codex,
            })
            .collect();
        TokenHistoryResponse {
            days,
            updated_at: self.updated_at,
            scanning,
        }
    }
}
