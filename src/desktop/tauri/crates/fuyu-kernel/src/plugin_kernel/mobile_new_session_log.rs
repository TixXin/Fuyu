use std::{
    collections::{BTreeMap, VecDeque},
    fs,
    path::{Path, PathBuf},
};

use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

use crate::locale::Locale;

use super::display_path_for_phone;

pub const LOG_FILE_NAME: &str = "mobile-new-sessions.json";
pub const MAX_LOG_ENTRIES: usize = 200;
pub const MAX_REJECTED_LOG_ENTRIES: usize = 100;
pub const MAX_IDEMPOTENCY_ENTRIES: usize = 512;
pub const MIN_INTERVAL_MS: i64 = 30_000;
pub const TEN_MINUTES_MS: i64 = 10 * 60 * 1000;
pub const PER_TEN_MINUTES: usize = 3;
pub const ONE_DAY_MS: i64 = 24 * 60 * 60 * 1000;
pub const PER_DAY: usize = 20;
pub const MAX_RUNNING: usize = 2;
pub const IDEMPOTENCY_WINDOW_MS: i64 = 24 * 60 * 60 * 1000;
pub const BUSY_RETRY_AFTER_MS: i64 = 10_000;
pub const DENIED_WINDOW_MS: i64 = 60_000;
pub const MAX_DENIED_PER_MINUTE: usize = 10;
pub const DENIED_LOG_COOLDOWN_MS: i64 = 60_000;
pub const MAX_PHONE_SESSIONS: usize = 1024;

const LOG_VERSION_V1: u32 = 1;
const LOG_VERSION_V2: u32 = 2;
const MAX_NAME_CHARS: usize = 64;
const MAX_REMINDER_NAME_CHARS: usize = 24;
const MAX_REMINDER_DIR_CHARS: usize = 32;

#[derive(Debug, Clone, PartialEq, Eq, Deserialize, Serialize)]
#[cfg_attr(feature = "ts-rs", derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub struct NewSessionLogEntry {
    #[cfg_attr(feature = "ts-rs", ts(type = "number"))]
    pub at: i64,
    pub device_id: String,
    pub paired_name: String,
    pub dir_id: String,
    pub dir_label: String,
    pub dir_path: String,
    pub provider: String,
    pub permission_mode: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts-rs", ts(optional))]
    pub session_id: Option<String>,
    pub accepted: bool,
    pub pending: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts-rs", ts(optional))]
    pub error_code: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts-rs", ts(optional, type = "number"))]
    pub retry_after_ms: Option<i64>,
    #[cfg_attr(feature = "ts-rs", ts(type = "number"))]
    pub text_bytes: usize,
    pub text_sha256_prefix: String,
    pub client_id: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize, Serialize)]
#[cfg_attr(feature = "ts-rs", derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub struct PhoneNewSessionLogEntry {
    #[cfg_attr(feature = "ts-rs", ts(type = "number"))]
    pub at: i64,
    pub dir_label: String,
    pub dir_path: String,
    pub provider: String,
    pub permission_mode: String,
    pub accepted: bool,
    pub pending: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts-rs", ts(optional))]
    pub error_code: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct IdempotencyRecord {
    pub at: i64,
    pub device_id: String,
    pub client_id: String,
    pub provider: String,
    pub session_id: String,
    pub pending: bool,
    pub dir_label: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PhoneSessionRecord {
    pub provider: String,
    pub session_id: String,
    pub device_id: String,
    #[serde(default)]
    pub fingerprint: String,
    #[serde(default)]
    pub paired_at: i64,
    pub at: i64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RateLimitHit {
    pub code: &'static str,
    pub retry_after_ms: i64,
}

#[derive(Debug, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
struct StoredLogsFile {
    version: u32,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    entries: Vec<NewSessionLogEntry>,
    #[serde(default)]
    accepted_entries: Vec<NewSessionLogEntry>,
    #[serde(default)]
    rejected_entries: Vec<NewSessionLogEntry>,
    #[serde(default)]
    rate_limits: BTreeMap<String, Vec<i64>>,
    #[serde(default)]
    idempotency: Vec<IdempotencyRecord>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    phone_sessions: Vec<PhoneSessionRecord>,
}

pub(crate) struct MobileNewSessionLedger {
    path: Option<PathBuf>,
    accepted: VecDeque<NewSessionLogEntry>,
    rejected: VecDeque<NewSessionLogEntry>,
    launch_times: BTreeMap<String, VecDeque<i64>>,
    idempotency: VecDeque<IdempotencyRecord>,
    phone_sessions: VecDeque<PhoneSessionRecord>,
    denied_times: BTreeMap<String, VecDeque<i64>>,
    last_denied_log: BTreeMap<(String, String), i64>,
    startup_cooldown_until: Option<i64>,
}

impl MobileNewSessionLedger {
    pub fn disabled() -> Self {
        Self {
            path: None,
            accepted: VecDeque::new(),
            rejected: VecDeque::new(),
            launch_times: BTreeMap::new(),
            idempotency: VecDeque::new(),
            phone_sessions: VecDeque::new(),
            denied_times: BTreeMap::new(),
            last_denied_log: BTreeMap::new(),
            startup_cooldown_until: None,
        }
    }

    pub fn load(path: PathBuf, now_ms: i64) -> Self {
        match read_logs_file(&path) {
            LoadedLogs::Empty => Self {
                path: Some(path),
                ..Self::disabled()
            },
            LoadedLogs::Corrupt => Self {
                path: Some(path),
                startup_cooldown_until: (now_ms > 0).then(|| now_ms.saturating_add(MIN_INTERVAL_MS)),
                ..Self::disabled()
            },
            LoadedLogs::Valid {
                accepted,
                rejected,
                launch_times,
                idempotency,
                phone_sessions,
            } => Self {
                path: Some(path),
                accepted,
                rejected,
                launch_times,
                idempotency,
                phone_sessions,
                denied_times: BTreeMap::new(),
                last_denied_log: BTreeMap::new(),
                startup_cooldown_until: None,
            },
        }
    }

    pub fn combined_logs(&self, limit: usize) -> Vec<NewSessionLogEntry> {
        let mut all: Vec<NewSessionLogEntry> = self
            .accepted
            .iter()
            .chain(self.rejected.iter())
            .cloned()
            .collect();
        all.sort_by_key(|a| std::cmp::Reverse(a.at));
        all.truncate(limit);
        all
    }

    pub fn accepted_logs(&self) -> Vec<NewSessionLogEntry> {
        self.accepted.iter().cloned().collect()
    }

    pub fn rejected_logs(&self) -> Vec<NewSessionLogEntry> {
        self.rejected.iter().cloned().collect()
    }

    pub fn phone_logs_for_device(
        &self,
        device_id: &str,
        home_dir: &Path,
        limit: usize,
    ) -> Vec<PhoneNewSessionLogEntry> {
        let trimmed = device_id.trim();
        if trimmed.is_empty() || limit == 0 {
            return Vec::new();
        }
        let mut all: Vec<&NewSessionLogEntry> = self
            .accepted
            .iter()
            .chain(self.rejected.iter())
            .filter(|entry| entry.device_id == trimmed)
            .collect();
        all.sort_by_key(|a| std::cmp::Reverse(a.at));
        all.into_iter()
            .take(limit)
            .map(|entry| PhoneNewSessionLogEntry {
                at: entry.at,
                dir_label: entry.dir_label.clone(),
                dir_path: if entry.dir_path.trim().is_empty() {
                    String::new()
                } else {
                    display_path_for_phone(Path::new(&entry.dir_path), home_dir)
                },
                provider: entry.provider.clone(),
                permission_mode: entry.permission_mode.clone(),
                accepted: entry.accepted,
                pending: entry.pending,
                error_code: entry.error_code.clone(),
            })
            .collect()
    }

    pub fn clear_display_logs(&mut self) -> Result<(), String> {
        let Some(path) = self.path.as_deref() else {
            return Err("Fuyu data directory is unavailable.".to_owned());
        };
        self.accepted.clear();
        self.rejected.clear();
        self.last_denied_log.clear();
        save_logs_file(path, self)
    }

    pub fn find_phone_session(&self, provider: &str, session_id: &str) -> Option<&PhoneSessionRecord> {
        self.phone_sessions
            .iter()
            .find(|item| item.provider == provider && item.session_id == session_id)
    }

    pub fn forget_device(&mut self, device_id: &str) {
        let trimmed = device_id.trim();
        if trimmed.is_empty() {
            return;
        }
        self.accepted.retain(|entry| entry.device_id != trimmed);
        self.rejected.retain(|entry| entry.device_id != trimmed);
        self.idempotency.retain(|entry| entry.device_id != trimmed);
        self.launch_times.remove(trimmed);
        self.denied_times.remove(trimmed);
        self.last_denied_log.retain(|(device, _), _| device != trimmed);
        self.persist();
    }

    fn register_phone_session(&mut self, entry: &NewSessionLogEntry, binding: Option<(String, i64)>) {
        let Some(session_id) = entry.session_id.as_deref() else {
            return;
        };
        if self.find_phone_session(&entry.provider, session_id).is_some() {
            return;
        }
        let (fingerprint, paired_at) = binding.unwrap_or_default();
        self.phone_sessions.push_front(PhoneSessionRecord {
            provider: entry.provider.clone(),
            session_id: session_id.to_owned(),
            device_id: entry.device_id.clone(),
            fingerprint,
            paired_at,
            at: entry.at,
        });
        self.phone_sessions.truncate(MAX_PHONE_SESSIONS);
    }

    pub fn register_phone_session_alias(
        &mut self,
        provider: &str,
        source_session_id: &str,
        alias_session_id: &str,
    ) -> bool {
        let trimmed = alias_session_id.trim();
        if trimmed.is_empty()
            || trimmed == source_session_id
            || self.find_phone_session(provider, trimmed).is_some()
        {
            return false;
        }
        let Some(source) = self.find_phone_session(provider, source_session_id).cloned() else {
            return false;
        };
        self.phone_sessions.push_front(PhoneSessionRecord {
            session_id: trimmed.to_owned(),
            ..source
        });
        self.phone_sessions.truncate(MAX_PHONE_SESSIONS);
        self.persist();
        true
    }

    pub fn find_idempotent(&self, device_id: &str, client_id: &str, now_ms: i64) -> Option<&IdempotencyRecord> {
        let cutoff = now_ms.saturating_sub(IDEMPOTENCY_WINDOW_MS);
        self.idempotency.iter().find(|entry| {
            entry.at >= cutoff && entry.device_id == device_id && entry.client_id == client_id
        })
    }

    pub fn check_denied_rate_limit(&mut self, device_id: &str, now_ms: i64) -> Result<(), RateLimitHit> {
        let cutoff = now_ms.saturating_sub(DENIED_WINDOW_MS);
        self.denied_times.retain(|_, times| {
            while times.front().is_some_and(|at| *at < cutoff) {
                times.pop_front();
            }
            !times.is_empty()
        });
        let Some(times) = self.denied_times.get(device_id) else {
            return Ok(());
        };
        if times.len() >= MAX_DENIED_PER_MINUTE {
            let retry = times
                .front()
                .map(|at| at.saturating_add(DENIED_WINDOW_MS).saturating_sub(now_ms))
                .unwrap_or(DENIED_WINDOW_MS)
                .max(1);
            return Err(RateLimitHit {
                code: "RATE_LIMITED",
                retry_after_ms: retry,
            });
        }
        Ok(())
    }

    pub fn check_launch_rate_limit(
        &mut self,
        device_id: &str,
        running_count: usize,
        now_ms: i64,
    ) -> Result<(), RateLimitHit> {
        if running_count >= MAX_RUNNING {
            return Err(RateLimitHit {
                code: "TOO_MANY_RUNNING",
                retry_after_ms: BUSY_RETRY_AFTER_MS,
            });
        }
        if let Some(until) = self.startup_cooldown_until {
            if now_ms < until {
                return Err(RateLimitHit {
                    code: "RATE_LIMITED",
                    retry_after_ms: until.saturating_sub(now_ms).max(1),
                });
            }
            self.startup_cooldown_until = None;
        }
        let day_cutoff = now_ms.saturating_sub(ONE_DAY_MS);
        self.launch_times.retain(|_, times| {
            while times.front().is_some_and(|at| *at < day_cutoff) {
                times.pop_front();
            }
            !times.is_empty()
        });
        let Some(times) = self.launch_times.get(device_id) else {
            return Ok(());
        };
        if let Some(&last) = times.back() {
            let elapsed = now_ms.saturating_sub(last);
            if elapsed < MIN_INTERVAL_MS {
                return Err(RateLimitHit {
                    code: "RATE_LIMITED",
                    retry_after_ms: (MIN_INTERVAL_MS - elapsed).max(1),
                });
            }
        }
        let ten_cutoff = now_ms.saturating_sub(TEN_MINUTES_MS);
        let mut ten_count = 0usize;
        let mut oldest_ten: Option<i64> = None;
        for &at in times {
            if at >= ten_cutoff {
                if oldest_ten.is_none() {
                    oldest_ten = Some(at);
                }
                ten_count += 1;
            }
        }
        if ten_count >= PER_TEN_MINUTES {
            let retry = oldest_ten
                .map(|at| at.saturating_add(TEN_MINUTES_MS).saturating_sub(now_ms))
                .unwrap_or(MIN_INTERVAL_MS)
                .max(1);
            return Err(RateLimitHit {
                code: "RATE_LIMITED",
                retry_after_ms: retry,
            });
        }
        if times.len() >= PER_DAY {
            let retry = times
                .front()
                .map(|at| at.saturating_add(ONE_DAY_MS).saturating_sub(now_ms))
                .unwrap_or(MIN_INTERVAL_MS)
                .max(1);
            return Err(RateLimitHit {
                code: "RATE_LIMITED",
                retry_after_ms: retry,
            });
        }
        Ok(())
    }

    pub fn reserve_launch_time(&mut self, device_id: &str, now_ms: i64) {
        self.launch_times
            .entry(device_id.to_owned())
            .or_default()
            .push_back(now_ms);
    }

    pub fn record_accepted(&mut self, entry: NewSessionLogEntry, already_reserved: bool, binding: Option<(String, i64)>) {
        self.register_phone_session(&entry, binding);
        if !already_reserved {
            self.reserve_launch_time(&entry.device_id, entry.at);
        }
        if let Some(session_id) = entry.session_id.clone() {
            let cutoff = entry.at.saturating_sub(IDEMPOTENCY_WINDOW_MS);
            while self.idempotency.back().is_some_and(|item| item.at < cutoff) {
                self.idempotency.pop_back();
            }
            self.idempotency.push_front(IdempotencyRecord {
                at: entry.at,
                device_id: entry.device_id.clone(),
                client_id: entry.client_id.clone(),
                provider: entry.provider.clone(),
                session_id,
                pending: entry.pending,
                dir_label: entry.dir_label.clone(),
            });
            while self.idempotency.len() > MAX_IDEMPOTENCY_ENTRIES {
                self.idempotency.pop_back();
            }
        }
        self.accepted.push_front(entry);
        while self.accepted.len() > MAX_LOG_ENTRIES {
            self.accepted.pop_back();
        }
        self.persist();
    }

    pub fn record_denied(
        &mut self,
        entry: NewSessionLogEntry,
        unauthorized: bool,
        counts_as_launch: bool,
        already_reserved: bool,
        binding: Option<(String, i64)>,
    ) -> bool {
        self.register_phone_session(&entry, binding);
        let cutoff = entry.at.saturating_sub(DENIED_WINDOW_MS);
        let times = self.denied_times.entry(entry.device_id.clone()).or_default();
        while times.front().is_some_and(|at| *at < cutoff) {
            times.pop_front();
        }
        times.push_back(entry.at);

        if counts_as_launch {
            if !already_reserved {
                self.reserve_launch_time(&entry.device_id, entry.at);
            }
            self.rejected.push_front(entry);
            while self.rejected.len() > MAX_REJECTED_LOG_ENTRIES {
                self.rejected.pop_back();
            }
            self.persist();
            return true;
        }

        let bucket = if unauthorized {
            "unauth".to_owned()
        } else {
            entry.error_code.clone().unwrap_or_else(|| "ERR".to_owned())
        };
        let key = (entry.device_id.clone(), bucket);
        if let Some(&last_at) = self.last_denied_log.get(&key) {
            if entry.at.saturating_sub(last_at) < DENIED_LOG_COOLDOWN_MS {
                return false;
            }
        }
        self.last_denied_log.insert(key, entry.at);
        self.rejected.push_front(entry);
        while self.rejected.len() > MAX_REJECTED_LOG_ENTRIES {
            self.rejected.pop_back();
        }
        self.persist();
        true
    }

    fn persist(&self) {
        if let Some(path) = self.path.as_deref() {
            let _ = save_logs_file(path, self);
        }
    }
}

enum LoadedLogs {
    Empty,
    Corrupt,
    Valid {
        accepted: VecDeque<NewSessionLogEntry>,
        rejected: VecDeque<NewSessionLogEntry>,
        launch_times: BTreeMap<String, VecDeque<i64>>,
        idempotency: VecDeque<IdempotencyRecord>,
        phone_sessions: VecDeque<PhoneSessionRecord>,
    },
}

fn known_phone_sessions(
    stored: Vec<PhoneSessionRecord>,
    accepted: &VecDeque<NewSessionLogEntry>,
    idempotency: &VecDeque<IdempotencyRecord>,
) -> VecDeque<PhoneSessionRecord> {
    let mut out: VecDeque<PhoneSessionRecord> = stored.into_iter().take(MAX_PHONE_SESSIONS).collect();
    let from_log = accepted
        .iter()
        .filter_map(|entry| Some((entry.provider.as_str(), entry.session_id.as_deref()?, entry.device_id.as_str(), entry.at)));
    let from_keys = idempotency
        .iter()
        .map(|item| (item.provider.as_str(), item.session_id.as_str(), item.device_id.as_str(), item.at));
    for (provider, session_id, device_id, at) in from_log.chain(from_keys) {
        if out.len() >= MAX_PHONE_SESSIONS {
            break;
        }
        if out.iter().any(|item| item.provider == provider && item.session_id == session_id) {
            continue;
        }
        out.push_back(PhoneSessionRecord {
            provider: provider.to_owned(),
            session_id: session_id.to_owned(),
            device_id: device_id.to_owned(),
            fingerprint: String::new(),
            paired_at: 0,
            at,
        });
    }
    out
}

fn read_logs_file(path: &Path) -> LoadedLogs {
    let raw = match fs::read_to_string(path) {
        Ok(raw) => raw,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return LoadedLogs::Empty,
        Err(_) => return LoadedLogs::Corrupt,
    };
    let Ok(parsed) = serde_json::from_str::<StoredLogsFile>(&raw) else {
        return LoadedLogs::Corrupt;
    };
    match parsed.version {
        LOG_VERSION_V1 => {
            let mut accepted = VecDeque::new();
            let mut rejected = VecDeque::new();
            let mut launch_times: BTreeMap<String, VecDeque<i64>> = BTreeMap::new();
            let mut idempotency = VecDeque::new();
            for entry in parsed.entries.iter().rev() {
                if entry.accepted || entry.error_code.as_deref() == Some("SPAWN_FAILED") {
                    launch_times.entry(entry.device_id.clone()).or_default().push_back(entry.at);
                }
            }
            for entry in parsed.entries {
                if entry.accepted {
                    if let Some(session_id) = entry.session_id.clone() {
                        if idempotency.len() < MAX_IDEMPOTENCY_ENTRIES {
                            idempotency.push_back(IdempotencyRecord {
                                at: entry.at,
                                device_id: entry.device_id.clone(),
                                client_id: entry.client_id.clone(),
                                provider: entry.provider.clone(),
                                session_id,
                                pending: entry.pending,
                                dir_label: entry.dir_label.clone(),
                            });
                        }
                    }
                    if accepted.len() < MAX_LOG_ENTRIES {
                        accepted.push_back(entry);
                    }
                } else if rejected.len() < MAX_REJECTED_LOG_ENTRIES {
                    rejected.push_back(entry);
                }
            }
            let phone_sessions = known_phone_sessions(Vec::new(), &accepted, &idempotency);
            LoadedLogs::Valid {
                accepted,
                rejected,
                launch_times,
                idempotency,
                phone_sessions,
            }
        }
        LOG_VERSION_V2 => {
            let accepted: VecDeque<NewSessionLogEntry> = parsed.accepted_entries.into_iter().take(MAX_LOG_ENTRIES).collect();
            let rejected = parsed.rejected_entries.into_iter().take(MAX_REJECTED_LOG_ENTRIES).collect();
            let launch_times = parsed
                .rate_limits
                .into_iter()
                .map(|(device_id, mut times)| {
                    times.sort_unstable();
                    (device_id, times.into_iter().collect())
                })
                .collect();
            let idempotency: VecDeque<IdempotencyRecord> = parsed.idempotency.into_iter().take(MAX_IDEMPOTENCY_ENTRIES).collect();
            let phone_sessions = known_phone_sessions(parsed.phone_sessions, &accepted, &idempotency);
            LoadedLogs::Valid {
                accepted,
                rejected,
                launch_times,
                idempotency,
                phone_sessions,
            }
        }
        _ => LoadedLogs::Corrupt,
    }
}

fn save_logs_file(path: &Path, ledger: &MobileNewSessionLedger) -> Result<(), String> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).map_err(|error| format!("Could not create logs directory: {error}"))?;
    }
    let rate_limits: BTreeMap<String, Vec<i64>> = ledger
        .launch_times
        .iter()
        .filter(|(_, times)| !times.is_empty())
        .map(|(device_id, times)| (device_id.clone(), times.iter().copied().collect()))
        .collect();
    let stored = StoredLogsFile {
        version: LOG_VERSION_V2,
        entries: Vec::new(),
        accepted_entries: ledger.accepted.iter().cloned().collect(),
        rejected_entries: ledger.rejected.iter().cloned().collect(),
        rate_limits,
        idempotency: ledger.idempotency.iter().cloned().collect(),
        phone_sessions: ledger.phone_sessions.iter().cloned().collect(),
    };
    let body = serde_json::to_vec_pretty(&stored)
        .map_err(|error| format!("Could not encode mobile new-session log: {error}"))?;
    fuyu_base::fs_write::replace_file(path, &body)
        .map_err(|error| format!("Could not write mobile new-session log: {error}"))
}

pub fn text_sha256_prefix(text: &str) -> String {
    let digest = Sha256::digest(text.as_bytes());
    let mut hex = String::with_capacity(16);
    for byte in &digest[..8] {
        use std::fmt::Write;
        let _ = write!(&mut hex, "{byte:02x}");
    }
    hex
}

fn is_bidi_control(ch: char) -> bool {
    matches!(
        ch,
        '\u{061C}' | '\u{200E}' | '\u{200F}' | '\u{202A}'..='\u{202E}' | '\u{2066}'..='\u{2069}'
    )
}

fn sanitize_single_line(raw: &str) -> String {
    let mut out = String::new();
    let mut prev_space = true;
    for ch in raw.chars() {
        if ch.is_control() || is_bidi_control(ch) {
            if !prev_space && (ch == '\n' || ch == '\r' || ch == '\t') {
                out.push(' ');
                prev_space = true;
            }
            continue;
        }
        if ch.is_whitespace() {
            if !prev_space {
                out.push(' ');
                prev_space = true;
            }
        } else {
            out.push(ch);
            prev_space = false;
        }
    }
    out.trim().to_owned()
}

pub fn clip_display_name(raw: &str) -> String {
    let cleaned: String = sanitize_single_line(raw)
        .chars()
        .take(MAX_NAME_CHARS)
        .collect();
    if cleaned.is_empty() {
        "Phone".to_owned()
    } else {
        cleaned
    }
}

pub fn sanitize_reminder_label(raw: &str, max_chars: usize, fallback: &str) -> String {
    let replaced: String = raw
        .chars()
        .map(|ch| {
            if matches!(ch, '"' | '\'' | '「' | '」' | '『' | '』' | '“' | '”') {
                ' '
            } else {
                ch
            }
        })
        .collect();
    let single = sanitize_single_line(&replaced);
    if single.is_empty() {
        return fallback.to_owned();
    }
    let count = single.chars().count();
    if count <= max_chars {
        return single;
    }
    let mut clipped: String = single.chars().take(max_chars.saturating_sub(1)).collect();
    clipped = clipped.trim_end().to_owned();
    clipped.push('…');
    clipped
}

pub fn format_new_session_reminder_title(
    locale: Locale,
    paired_name: &str,
    dir_label: &str,
    provider_label: &str,
) -> String {
    let safe_name = sanitize_reminder_label(paired_name, MAX_REMINDER_NAME_CHARS, "Phone");
    let safe_dir = sanitize_reminder_label(dir_label, MAX_REMINDER_DIR_CHARS, "—");
    match locale {
        Locale::Chinese => format!("手机「{safe_name}」在「{safe_dir}」里新建了 {provider_label} 会话"),
        Locale::English => format!("Phone \"{safe_name}\" started a {provider_label} session in \"{safe_dir}\""),
    }
}
