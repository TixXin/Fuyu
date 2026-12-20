use std::{
    collections::{BTreeMap, BTreeSet, VecDeque},
    fs,
    path::{Path, PathBuf},
};

use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

#[path = "mobile_new_session_paths.rs"]
mod paths;

pub use paths::{
    claude_dir_trusted, display_path_for_phone, validate_allowed_dir_path, verify_allowed_dir_for_launch,
    DirValidationError,
};
use paths::path_compare_key;

pub const GRANTS_FILE_NAME: &str = "mobile-new-session-grants.json";
pub const LOG_FILE_NAME: &str = "mobile-new-sessions.json";
pub const GRANTS_CHANGED_EVENT: &str = "mobile-new-session-grants-changed";
pub const SUPPORTED_AGENTS: &[&str] = &["claudeCode"];
pub const MAX_DIRS: usize = 20;
pub const MAX_DEVICES: usize = 32;
pub const MAX_LOG_ENTRIES: usize = 200;
pub const MIN_INTERVAL_MS: i64 = 30_000;
pub const TEN_MINUTES_MS: i64 = 10 * 60 * 1000;
pub const PER_TEN_MINUTES: usize = 3;
pub const ONE_DAY_MS: i64 = 24 * 60 * 60 * 1000;
pub const PER_DAY: usize = 20;
pub const MAX_RUNNING: usize = 2;
pub const IDEMPOTENCY_WINDOW_MS: i64 = 24 * 60 * 60 * 1000;
pub const BUSY_RETRY_AFTER_MS: i64 = 10_000;

const GRANTS_VERSION: u32 = 1;
const LOG_VERSION: u32 = 1;
const MAX_ID_CHARS: usize = 64;
const MAX_DEVICE_ID_CHARS: usize = 128;
const MAX_LABEL_CHARS: usize = 80;
const MAX_NAME_CHARS: usize = 64;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Deserialize, Serialize)]
#[cfg_attr(feature = "ts-rs", derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub enum NewSessionPermissionCap {
    #[default]
    Default,
    AcceptEdits,
}

impl NewSessionPermissionCap {
    pub fn allowed_modes(self) -> &'static [&'static str] {
        match self {
            Self::Default => &["default", "plan"],
            Self::AcceptEdits => &["default", "plan", "acceptEdits"],
        }
    }

    pub fn allows(self, mode: &str) -> bool {
        self.allowed_modes().contains(&mode)
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize, Serialize)]
#[cfg_attr(feature = "ts-rs", derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub struct AllowedNewSessionDir {
    pub id: String,
    pub path: String,
    pub label: String,
    #[cfg_attr(feature = "ts-rs", ts(type = "number"))]
    pub added_at: i64,
}

#[derive(Debug, Clone, PartialEq, Eq, Default, Deserialize, Serialize)]
#[cfg_attr(feature = "ts-rs", derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub struct NewSessionGrant {
    pub enabled: bool,
    pub allowed_devices: Vec<String>,
    pub dirs: Vec<AllowedNewSessionDir>,
    pub agents: Vec<String>,
    pub max_permission_mode: NewSessionPermissionCap,
    #[cfg_attr(feature = "ts-rs", ts(type = "number"))]
    pub updated_at: i64,
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct NewSessionDirInput {
    pub id: Option<String>,
    pub path: String,
    pub label: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SetNewSessionGrantInput {
    pub enabled: bool,
    pub allowed_devices: Vec<String>,
    pub dirs: Vec<NewSessionDirInput>,
    pub agents: Vec<String>,
    pub max_permission_mode: NewSessionPermissionCap,
}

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

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RateLimitHit {
    pub code: &'static str,
    pub retry_after_ms: i64,
}

#[derive(Debug, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
struct StoredGrantsFile {
    version: u32,
    #[serde(default)]
    enabled: bool,
    #[serde(default)]
    allowed_devices: Vec<String>,
    #[serde(default)]
    dirs: Vec<AllowedNewSessionDir>,
    #[serde(default)]
    agents: Vec<String>,
    #[serde(default)]
    max_permission_mode: NewSessionPermissionCap,
    #[serde(default)]
    updated_at: i64,
}

#[derive(Debug, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
struct StoredLogsFile {
    version: u32,
    #[serde(default)]
    entries: Vec<NewSessionLogEntry>,
}

pub struct MobileNewSessionStore {
    grants_path: PathBuf,
    logs_path: PathBuf,
    grant: NewSessionGrant,
    logs: VecDeque<NewSessionLogEntry>,
    launch_times: BTreeMap<String, VecDeque<i64>>,
}

impl MobileNewSessionStore {
    pub fn load(grants_path: PathBuf, logs_path: PathBuf) -> Self {
        let grant = read_grants_file(&grants_path);
        let logs = read_logs_file(&logs_path);
        let mut launch_times: BTreeMap<String, VecDeque<i64>> = BTreeMap::new();
        for entry in logs.iter().rev() {
            if entry.accepted || entry.error_code.as_deref() == Some("SPAWN_FAILED") {
                launch_times.entry(entry.device_id.clone()).or_default().push_back(entry.at);
            }
        }
        Self {
            grants_path,
            logs_path,
            grant,
            logs,
            launch_times,
        }
    }

    pub fn grant(&self) -> &NewSessionGrant {
        &self.grant
    }

    pub fn logs(&self) -> Vec<NewSessionLogEntry> {
        self.logs.iter().cloned().collect()
    }

    pub fn logs_for_device(&self, device_id: &str, limit: usize) -> Vec<NewSessionLogEntry> {
        let trimmed = device_id.trim();
        if trimmed.is_empty() {
            return Vec::new();
        }
        self.logs
            .iter()
            .filter(|entry| entry.device_id == trimmed)
            .take(limit)
            .cloned()
            .collect()
    }

    pub fn is_device_allowed(&self, device_id: &str) -> bool {
        let trimmed = device_id.trim();
        !trimmed.is_empty() && self.grant.allowed_devices.iter().any(|item| item == trimmed)
    }

    pub fn find_dir(&self, dir_id: &str) -> Option<&AllowedNewSessionDir> {
        self.grant.dirs.iter().find(|dir| dir.id == dir_id)
    }

    pub fn apply_update(
        &mut self,
        input: SetNewSessionGrantInput,
        home_dir: &Path,
        app_dir: &Path,
        now_ms: i64,
    ) -> Result<NewSessionGrant, String> {
        if input.dirs.len() > MAX_DIRS {
            return Err(format!("At most {MAX_DIRS} folders may be allowed."));
        }
        let mut allowed_devices = Vec::new();
        let mut seen_devices = BTreeSet::new();
        for raw in input.allowed_devices {
            let cleaned = clean_device_id(&raw).ok_or_else(|| "Invalid device id.".to_owned())?;
            if seen_devices.insert(cleaned.clone()) && allowed_devices.len() < MAX_DEVICES {
                allowed_devices.push(cleaned);
            }
        }

        let mut agents = Vec::new();
        let mut seen_agents = BTreeSet::new();
        for raw in input.agents {
            let trimmed = raw.trim();
            if SUPPORTED_AGENTS.contains(&trimmed) && seen_agents.insert(trimmed.to_owned()) {
                agents.push(trimmed.to_owned());
            }
        }

        let mut dirs = Vec::new();
        let mut seen_paths = BTreeSet::new();
        for item in input.dirs {
            let canonical = validate_allowed_dir_path(&item.path, home_dir, app_dir)
                .map_err(|err| err.message().to_owned())?;
            if !claude_dir_trusted(home_dir, &canonical) {
                return Err(DirValidationError::NotTrustedByClaude.message().to_owned());
            }
            let normalized = canonical.to_string_lossy().to_string();
            let dedup_key = path_compare_key(&canonical);
            if !seen_paths.insert(dedup_key) {
                continue;
            }
            let existing = item
                .id
                .as_deref()
                .and_then(|id| {
                    self.grant
                        .dirs
                        .iter()
                        .find(|dir| dir.id == id && path_compare_key(Path::new(&dir.path)) == path_compare_key(&canonical))
                })
                .or_else(|| {
                    self.grant
                        .dirs
                        .iter()
                        .find(|dir| path_compare_key(Path::new(&dir.path)) == path_compare_key(&canonical))
                });
            let (id, added_at) = match existing {
                Some(old) => (old.id.clone(), old.added_at),
                None => (generate_random_dir_id()?, now_ms),
            };
            let label = clean_dir_label(item.label.as_deref(), &canonical);
            dirs.push(AllowedNewSessionDir {
                id,
                path: normalized,
                label,
                added_at,
            });
        }

        let next = NewSessionGrant {
            enabled: input.enabled,
            allowed_devices,
            dirs,
            agents,
            max_permission_mode: input.max_permission_mode,
            updated_at: now_ms,
        };
        save_grants_file(&self.grants_path, &next)?;
        self.grant = next.clone();
        Ok(next)
    }

    pub fn forget_device(&mut self, device_id: &str, now_ms: i64) -> Result<bool, String> {
        let trimmed = device_id.trim();
        let before = self.grant.allowed_devices.len();
        self.grant.allowed_devices.retain(|item| item != trimmed);
        if self.grant.allowed_devices.len() == before {
            return Ok(false);
        }
        self.grant.updated_at = now_ms;
        save_grants_file(&self.grants_path, &self.grant)?;
        Ok(true)
    }

    pub fn clear_logs(&mut self) -> Result<(), String> {
        self.logs.clear();
        save_logs_file(&self.logs_path, &self.logs)
    }

    pub fn find_idempotent(&self, device_id: &str, client_id: &str, now_ms: i64) -> Option<&NewSessionLogEntry> {
        let cutoff = now_ms.saturating_sub(IDEMPOTENCY_WINDOW_MS);
        self.logs.iter().find(|entry| {
            entry.at >= cutoff
                && entry.accepted
                && entry.device_id == device_id
                && entry.client_id == client_id
                && entry.session_id.is_some()
        })
    }

    pub fn check_rate_limit(&mut self, device_id: &str, running_count: usize, now_ms: i64) -> Result<(), RateLimitHit> {
        if running_count >= MAX_RUNNING {
            return Err(RateLimitHit {
                code: "TOO_MANY_RUNNING",
                retry_after_ms: BUSY_RETRY_AFTER_MS,
            });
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

    pub fn record_attempt(&mut self, entry: NewSessionLogEntry, counts_as_launch: bool) {
        if counts_as_launch {
            self.launch_times
                .entry(entry.device_id.clone())
                .or_default()
                .push_back(entry.at);
        }
        self.logs.push_front(entry);
        while self.logs.len() > MAX_LOG_ENTRIES {
            self.logs.pop_back();
        }
        let _ = save_logs_file(&self.logs_path, &self.logs);
    }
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

pub fn generate_random_dir_id() -> Result<String, String> {
    let mut bytes = [0u8; 16];
    getrandom::fill(&mut bytes).map_err(|error| format!("Could not generate folder id: {error}"))?;
    let mut id = String::with_capacity(36);
    id.push_str("dir-");
    for byte in bytes {
        use std::fmt::Write;
        let _ = write!(&mut id, "{byte:02x}");
    }
    Ok(id)
}

pub fn generate_uuid_v4() -> Result<String, String> {
    let mut bytes = [0u8; 16];
    getrandom::fill(&mut bytes).map_err(|error| format!("Could not generate session id: {error}"))?;
    bytes[6] = (bytes[6] & 0x0f) | 0x40;
    bytes[8] = (bytes[8] & 0x3f) | 0x80;
    Ok(format!(
        "{:02x}{:02x}{:02x}{:02x}-{:02x}{:02x}-{:02x}{:02x}-{:02x}{:02x}-{:02x}{:02x}{:02x}{:02x}{:02x}{:02x}",
        bytes[0], bytes[1], bytes[2], bytes[3],
        bytes[4], bytes[5],
        bytes[6], bytes[7],
        bytes[8], bytes[9],
        bytes[10], bytes[11], bytes[12], bytes[13], bytes[14], bytes[15]
    ))
}

pub fn authorize_grant_window(label: &str, granting: bool) -> Result<(), String> {
    if label == "settings" {
        return Ok(());
    }
    if !granting && label == "main" {
        return Ok(());
    }
    Err("This window is not allowed to change mobile new-session grants.".to_owned())
}

pub fn authorize_read_window(label: &str) -> Result<(), String> {
    if label == "settings" || label == "main" {
        return Ok(());
    }
    Err("This window is not allowed to read mobile new-session grants.".to_owned())
}

pub fn is_grant_escalation(current: &NewSessionGrant, next: &SetNewSessionGrantInput) -> bool {
    if next.enabled && !current.enabled {
        return true;
    }
    if next.max_permission_mode == NewSessionPermissionCap::AcceptEdits
        && current.max_permission_mode != NewSessionPermissionCap::AcceptEdits
    {
        return true;
    }
    if next.allowed_devices.iter().any(|dev| !current.allowed_devices.contains(dev)) {
        return true;
    }
    if next.agents.iter().any(|agent| !current.agents.contains(agent)) {
        return true;
    }
    next.dirs.iter().any(|dir| {
        !current
            .dirs
            .iter()
            .any(|existing| path_compare_key(Path::new(&existing.path)) == path_compare_key(Path::new(&dir.path)))
    })
}

pub fn clean_device_id(raw: &str) -> Option<String> {
    let trimmed = raw.trim();
    if trimmed.is_empty() || trimmed.len() > MAX_DEVICE_ID_CHARS || trimmed.chars().any(|ch| ch.is_control()) {
        return None;
    }
    Some(trimmed.to_owned())
}

pub fn clip_display_name(raw: &str) -> String {
    let cleaned: String = raw
        .trim()
        .chars()
        .filter(|ch| !ch.is_control())
        .take(MAX_NAME_CHARS)
        .collect();
    if cleaned.is_empty() {
        "Phone".to_owned()
    } else {
        cleaned
    }
}

fn clean_dir_label(raw: Option<&str>, path: &Path) -> String {
    let candidate = raw
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .map(|value| value.chars().filter(|ch| !ch.is_control()).take(MAX_LABEL_CHARS).collect::<String>())
        .filter(|value| !value.is_empty());
    if let Some(label) = candidate {
        return label;
    }
    path.file_name()
        .and_then(|name| name.to_str())
        .map(|name| name.chars().filter(|ch| !ch.is_control()).take(MAX_LABEL_CHARS).collect::<String>())
        .filter(|name| !name.is_empty())
        .unwrap_or_else(|| path.to_string_lossy().chars().take(MAX_LABEL_CHARS).collect())
}

fn valid_dir_id(id: &str) -> bool {
    !id.is_empty()
        && id.len() <= MAX_ID_CHARS
        && id.chars().all(|ch| ch.is_ascii_alphanumeric() || ch == '-' || ch == '_')
}

fn read_grants_file(path: &Path) -> NewSessionGrant {
    let Ok(raw) = fs::read_to_string(path) else {
        return NewSessionGrant::default();
    };
    let Ok(parsed) = serde_json::from_str::<StoredGrantsFile>(&raw) else {
        return NewSessionGrant::default();
    };
    if parsed.version != GRANTS_VERSION {
        return NewSessionGrant::default();
    }
    let allowed_devices = parsed
        .allowed_devices
        .into_iter()
        .filter_map(|id| clean_device_id(&id))
        .take(MAX_DEVICES)
        .collect();
    let agents = parsed
        .agents
        .into_iter()
        .filter(|agent| SUPPORTED_AGENTS.contains(&agent.as_str()))
        .collect();
    let dirs = parsed
        .dirs
        .into_iter()
        .filter(|dir| valid_dir_id(&dir.id) && !dir.path.trim().is_empty() && !dir.path.contains('\0'))
        .take(MAX_DIRS)
        .collect();
    NewSessionGrant {
        enabled: parsed.enabled,
        allowed_devices,
        dirs,
        agents,
        max_permission_mode: parsed.max_permission_mode,
        updated_at: parsed.updated_at,
    }
}

fn save_grants_file(path: &Path, grant: &NewSessionGrant) -> Result<(), String> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).map_err(|error| format!("Could not create grants directory: {error}"))?;
    }
    let stored = StoredGrantsFile {
        version: GRANTS_VERSION,
        enabled: grant.enabled,
        allowed_devices: grant.allowed_devices.clone(),
        dirs: grant.dirs.clone(),
        agents: grant.agents.clone(),
        max_permission_mode: grant.max_permission_mode,
        updated_at: grant.updated_at,
    };
    let body = serde_json::to_vec_pretty(&stored)
        .map_err(|error| format!("Could not encode mobile new-session grants: {error}"))?;
    fuyu_base::fs_write::replace_file(path, &body)
        .map_err(|error| format!("Could not write mobile new-session grants: {error}"))
}

fn read_logs_file(path: &Path) -> VecDeque<NewSessionLogEntry> {
    let Ok(raw) = fs::read_to_string(path) else {
        return VecDeque::new();
    };
    let Ok(parsed) = serde_json::from_str::<StoredLogsFile>(&raw) else {
        return VecDeque::new();
    };
    if parsed.version != LOG_VERSION {
        return VecDeque::new();
    }
    parsed.entries.into_iter().take(MAX_LOG_ENTRIES).collect()
}

fn save_logs_file(path: &Path, entries: &VecDeque<NewSessionLogEntry>) -> Result<(), String> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).map_err(|error| format!("Could not create logs directory: {error}"))?;
    }
    let stored = StoredLogsFile {
        version: LOG_VERSION,
        entries: entries.iter().cloned().collect(),
    };
    let body = serde_json::to_vec_pretty(&stored)
        .map_err(|error| format!("Could not encode mobile new-session log: {error}"))?;
    fuyu_base::fs_write::replace_file(path, &body)
        .map_err(|error| format!("Could not write mobile new-session log: {error}"))
}

#[cfg(test)]
#[path = "mobile_new_session_grants_tests.rs"]
mod tests;
