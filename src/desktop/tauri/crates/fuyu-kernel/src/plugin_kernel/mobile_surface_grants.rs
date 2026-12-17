use std::{
    collections::{BTreeMap, BTreeSet, VecDeque},
    fs,
    path::PathBuf,
};

use serde::{Deserialize, Serialize};

pub const GRANTS_FILE_NAME: &str = "mobile-surface-grants.json";
pub const GRANTS_CHANGED_EVENT: &str = "mobile-surface-grants-changed";
pub const CONTINUOUS_RATE_LIMIT_MAX: usize = 40;
pub const DISCRETE_RATE_LIMIT_MAX: usize = 5;
pub const RATE_LIMIT_WINDOW_MS: i64 = 10_000;
pub const AUDIT_LIMIT: usize = 100;
pub const BUILTIN_PREFIX: &str = "builtin:";
pub const DEFAULT_READ_SURFACES: [&str; 7] = [
    "builtin:media",
    "builtin:system",
    "builtin:timers",
    "builtin:file-shelf",
    "builtin:actions",
    "builtin:calendar",
    "builtin:desktop",
];
pub const DEFAULT_WRITE_SURFACES: [&str; 4] = [
    "builtin:clipboard",
    "builtin:media",
    "builtin:timers",
    "builtin:file-shelf",
];
pub const DEFAULT_CONTROL_SURFACES: [&str; 4] = [
    "builtin:clipboard",
    "builtin:system",
    "builtin:actions",
    "builtin:desktop",
];
const LEGACY_READ_SURFACES: [&str; 6] = [
    "builtin:media",
    "builtin:system",
    "builtin:timers",
    "builtin:file-shelf",
    "builtin:actions",
    "builtin:calendar",
];
const LEGACY_WRITE_SURFACES: [&str; 1] = ["builtin:clipboard"];
const DEFAULTS_EPOCH: u32 = 1;
const MAX_DEVICE_CHARS: usize = 64;
const MAX_DEVICE_ID_CHARS: usize = 128;
const SHORT_DEVICE_ID_CHARS: usize = 8;
const MAX_METHOD_CHARS: usize = 64;
const GRANTS_VERSION: u32 = 1;

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Deserialize, Serialize)]
#[cfg_attr(feature = "ts-rs", derive(ts_rs::TS))]
#[serde(rename_all = "kebab-case")]
pub enum MobileSurfaceLevel {
    Read,
    Write,
    Control,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, Serialize)]
#[cfg_attr(feature = "ts-rs", derive(ts_rs::TS))]
#[serde(rename_all = "kebab-case")]
pub enum MobileSurfaceRateBucket {
    Continuous,
    Discrete,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[cfg_attr(feature = "ts-rs", derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub struct MobileSurfaceGrant {
    pub plugin_id: String,
    pub read: bool,
    pub write: bool,
    pub control: bool,
    pub builtin: bool,
    #[cfg_attr(feature = "ts-rs", ts(type = "number"))]
    pub updated_at: i64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, Serialize)]
#[cfg_attr(feature = "ts-rs", derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub enum MobileSurfaceAuditOutcome {
    Succeeded,
    Denied,
    RateLimited,
    Failed,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[cfg_attr(feature = "ts-rs", derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub struct MobileSurfaceAuditEntry {
    #[cfg_attr(feature = "ts-rs", ts(type = "number"))]
    pub at: i64,
    pub device: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts-rs", ts(optional))]
    pub device_id: Option<String>,
    pub plugin_id: String,
    pub level: MobileSurfaceLevel,
    pub method: String,
    pub outcome: MobileSurfaceAuditOutcome,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CheckError {
    PermissionDenied,
    RateLimited,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
struct StoredLevel {
    granted: bool,
    at: i64,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
struct StoredPlugin {
    levels: BTreeMap<MobileSurfaceLevel, StoredLevel>,
}

#[derive(Debug, Default, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
struct StoredFile {
    version: u32,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    defaults_epoch: Option<u32>,
    grants: BTreeMap<String, StoredPlugin>,
}

fn default_allows(plugin_id: &str, level: MobileSurfaceLevel) -> bool {
    match level {
        MobileSurfaceLevel::Read => {
            DEFAULT_READ_SURFACES.contains(&plugin_id)
                || DEFAULT_WRITE_SURFACES.contains(&plugin_id)
                || DEFAULT_CONTROL_SURFACES.contains(&plugin_id)
        }
        MobileSurfaceLevel::Write => DEFAULT_WRITE_SURFACES.contains(&plugin_id),
        MobileSurfaceLevel::Control => DEFAULT_CONTROL_SURFACES.contains(&plugin_id),
    }
}

fn legacy_default_allows(plugin_id: &str, level: MobileSurfaceLevel) -> bool {
    match level {
        MobileSurfaceLevel::Read => LEGACY_READ_SURFACES.contains(&plugin_id) || LEGACY_WRITE_SURFACES.contains(&plugin_id),
        MobileSurfaceLevel::Write => LEGACY_WRITE_SURFACES.contains(&plugin_id),
        MobileSurfaceLevel::Control => false,
    }
}

fn pin_legacy_defaults(grants: &mut BTreeMap<String, StoredPlugin>) {
    let ids: BTreeSet<&str> = DEFAULT_READ_SURFACES
        .iter()
        .chain(DEFAULT_WRITE_SURFACES.iter())
        .chain(DEFAULT_CONTROL_SURFACES.iter())
        .copied()
        .collect();
    for id in ids {
        for level in [MobileSurfaceLevel::Read, MobileSurfaceLevel::Write, MobileSurfaceLevel::Control] {
            if default_allows(id, level) && !legacy_default_allows(id, level) {
                let entry = grants.entry(id.to_owned()).or_default();
                entry.levels.entry(level).or_insert(StoredLevel { granted: false, at: 0 });
            }
        }
    }
}

pub struct CallSite<'a> {
    pub plugin_id: &'a str,
    pub device: &'a str,
    pub device_id: Option<&'a str>,
    pub level: MobileSurfaceLevel,
    pub method: &'a str,
}

pub struct MobileGrantStore {
    path: PathBuf,
    grants: BTreeMap<String, StoredPlugin>,
    continuous_calls: BTreeMap<String, VecDeque<i64>>,
    discrete_calls: BTreeMap<String, VecDeque<i64>>,
    audit: VecDeque<MobileSurfaceAuditEntry>,
}

impl MobileGrantStore {
    pub fn load(path: PathBuf) -> Self {
        let disk = read_file(&path);
        let (mut grants, migrate, save) = match disk {
            DiskState::Unreadable => (BTreeMap::new(), true, false),
            DiskState::Missing => (BTreeMap::new(), has_paired_devices(&path), true),
            DiskState::Loaded(grants, Some(done)) if done >= DEFAULTS_EPOCH => (grants, false, false),
            DiskState::Loaded(grants, _) => {
                let old_user = !grants.is_empty() || has_paired_devices(&path);
                (grants, old_user, true)
            }
        };
        if migrate {
            pin_legacy_defaults(&mut grants);
        }
        let store = Self {
            path,
            grants,
            continuous_calls: BTreeMap::new(),
            discrete_calls: BTreeMap::new(),
            audit: VecDeque::new(),
        };
        if save {
            let _ = store.save();
        }
        store
    }

    pub fn list(&self) -> Vec<MobileSurfaceGrant> {
        let ids: BTreeSet<&str> = DEFAULT_READ_SURFACES
            .iter()
            .chain(DEFAULT_WRITE_SURFACES.iter())
            .chain(DEFAULT_CONTROL_SURFACES.iter())
            .copied()
            .chain(self.grants.keys().map(String::as_str))
            .collect();
        ids.into_iter().map(|id| self.status(id)).collect()
    }

    pub fn status(&self, plugin_id: &str) -> MobileSurfaceGrant {
        let entry = self.grants.get(plugin_id);
        MobileSurfaceGrant {
            plugin_id: plugin_id.to_owned(),
            read: self.allows(plugin_id, MobileSurfaceLevel::Read),
            write: self.allows(plugin_id, MobileSurfaceLevel::Write),
            control: self.allows(plugin_id, MobileSurfaceLevel::Control),
            builtin: plugin_id.starts_with(BUILTIN_PREFIX),
            updated_at: entry
                .and_then(|entry| entry.levels.values().map(|level| level.at).max())
                .unwrap_or(0),
        }
    }

    pub fn allows(&self, plugin_id: &str, level: MobileSurfaceLevel) -> bool {
        match self.grants.get(plugin_id).and_then(|entry| entry.levels.get(&level)) {
            Some(stored) => stored.granted,
            None => default_allows(plugin_id, level),
        }
    }

    pub fn set_level(
        &mut self,
        plugin_id: &str,
        level: MobileSurfaceLevel,
        granted: bool,
        now_ms: i64,
    ) -> Result<MobileSurfaceGrant, String> {
        let trimmed = plugin_id.trim();
        if !valid_surface_owner(trimmed) {
            return Err("Invalid plugin id.".to_owned());
        }
        let entry = self.grants.entry(trimmed.to_owned()).or_default();
        let stamp = StoredLevel { granted, at: now_ms };
        entry.levels.insert(level, stamp);
        match (level, granted) {
            (MobileSurfaceLevel::Read, false) => {
                entry.levels.insert(MobileSurfaceLevel::Write, stamp);
                entry.levels.insert(MobileSurfaceLevel::Control, stamp);
            }
            (MobileSurfaceLevel::Write | MobileSurfaceLevel::Control, true) => {
                entry.levels.insert(MobileSurfaceLevel::Read, stamp);
            }
            _ => {}
        }
        self.prune(trimmed);
        self.save()?;
        Ok(self.status(trimmed))
    }

    pub fn revoke_all(&mut self, plugin_id: &str, now_ms: i64) -> Result<bool, String> {
        let trimmed = plugin_id.trim();
        let before = self.status(trimmed);
        if !before.read && !before.write && !before.control {
            return Ok(false);
        }
        self.set_level(trimmed, MobileSurfaceLevel::Read, false, now_ms)?;
        Ok(true)
    }

    pub fn check(&mut self, call: &CallSite<'_>, bucket: Option<MobileSurfaceRateBucket>, now_ms: i64) -> Result<(), CheckError> {
        let audited = call.level != MobileSurfaceLevel::Read;
        if !self.allows(call.plugin_id, call.level) {
            if audited {
                self.record(call, MobileSurfaceAuditOutcome::Denied, now_ms);
            }
            return Err(CheckError::PermissionDenied);
        }
        if !audited {
            return Ok(());
        }
        let key = rate_limit_key(call);
        let allowed = match bucket.unwrap_or(MobileSurfaceRateBucket::Discrete) {
            MobileSurfaceRateBucket::Continuous => check_window(&mut self.continuous_calls, &key, now_ms, CONTINUOUS_RATE_LIMIT_MAX),
            MobileSurfaceRateBucket::Discrete => check_window(&mut self.discrete_calls, &key, now_ms, DISCRETE_RATE_LIMIT_MAX),
        };
        if !allowed {
            self.record(call, MobileSurfaceAuditOutcome::RateLimited, now_ms);
            return Err(CheckError::RateLimited);
        }
        Ok(())
    }

    pub fn record(&mut self, call: &CallSite<'_>, outcome: MobileSurfaceAuditOutcome, now_ms: i64) {
        let (device, device_id) = audit_identity(call);
        self.audit.push_front(MobileSurfaceAuditEntry {
            at: now_ms,
            device,
            device_id,
            plugin_id: call.plugin_id.to_owned(),
            level: call.level,
            method: clip(call.method, MAX_METHOD_CHARS),
            outcome,
        });
        while self.audit.len() > AUDIT_LIMIT {
            self.audit.pop_back();
        }
    }

    pub fn audit(&self) -> Vec<MobileSurfaceAuditEntry> {
        self.audit.iter().cloned().collect()
    }

    #[cfg(test)]
    pub(super) fn rate_bucket_count(&self) -> usize {
        self.continuous_calls.len() + self.discrete_calls.len()
    }

    fn prune(&mut self, plugin_id: &str) {
        let redundant = self.grants.get(plugin_id).is_some_and(|entry| {
            entry
                .levels
                .iter()
                .all(|(level, stored)| stored.granted == default_allows(plugin_id, *level))
        });
        if redundant {
            self.grants.remove(plugin_id);
        }
    }

    fn save(&self) -> Result<(), String> {
        if let Some(parent) = self.path.parent() {
            fs::create_dir_all(parent).map_err(|error| format!("Could not create grants directory: {error}"))?;
        }
        let file = StoredFile {
            version: GRANTS_VERSION,
            defaults_epoch: Some(DEFAULTS_EPOCH),
            grants: self.grants.clone(),
        };
        let body = serde_json::to_vec_pretty(&file)
            .map_err(|error| format!("Could not encode phone plugin grants: {error}"))?;
        fuyu_base::fs_write::replace_file(&self.path, &body)
            .map_err(|error| format!("Could not write phone plugin grants: {error}"))
    }
}

fn check_window(table: &mut BTreeMap<String, VecDeque<i64>>, key: &str, now_ms: i64, limit: usize) -> bool {
    let cutoff = now_ms.saturating_sub(RATE_LIMIT_WINDOW_MS);
    table.retain(|_, window| {
        while window.front().is_some_and(|at| *at < cutoff) {
            window.pop_front();
        }
        !window.is_empty()
    });
    let window = table.entry(key.to_owned()).or_default();
    if window.len() >= limit {
        return false;
    }
    window.push_back(now_ms);
    true
}

fn clean_device_id(value: Option<&str>) -> Option<String> {
    let raw = value?.trim();
    let cleaned: String = raw.chars().filter(|ch| !ch.is_control()).take(MAX_DEVICE_ID_CHARS).collect();
    (!cleaned.is_empty()).then_some(cleaned)
}

fn short_device_id(id: &str) -> String {
    let chars: Vec<char> = id.chars().collect();
    if chars.len() <= SHORT_DEVICE_ID_CHARS {
        chars.into_iter().collect()
    } else {
        chars[chars.len() - SHORT_DEVICE_ID_CHARS..].iter().collect()
    }
}

fn rate_limit_key(call: &CallSite<'_>) -> String {
    match clean_device_id(call.device_id) {
        Some(id) => format!("id:{id}\u{0}{}", call.plugin_id),
        None => format!("name:{}\u{0}{}", clip(call.device, MAX_DEVICE_CHARS), call.plugin_id),
    }
}

fn audit_identity(call: &CallSite<'_>) -> (String, Option<String>) {
    let display = clip(call.device, MAX_DEVICE_CHARS);
    match clean_device_id(call.device_id) {
        Some(id) => {
            let short = short_device_id(&id);
            (format!("{display} ({short})"), Some(short))
        }
        None => (display, None),
    }
}

fn clip(value: &str, max: usize) -> String {
    let trimmed = value.trim();
    if trimmed.is_empty() {
        return "unknown".to_owned();
    }
    trimmed.chars().filter(|ch| !ch.is_control()).take(max).collect()
}

pub fn valid_surface_owner(id: &str) -> bool {
    match id.strip_prefix(BUILTIN_PREFIX) {
        Some(name) => {
            !name.is_empty()
                && name.len() <= 32
                && name.chars().all(|ch| ch.is_ascii_lowercase() || ch.is_ascii_digit() || ch == '-')
        }
        None => super::system_control_grants::valid_plugin_id(id),
    }
}

pub fn authorize_grant_window(label: &str, granting: bool) -> Result<(), String> {
    if label == "settings" {
        return Ok(());
    }
    if !granting && label == "main" {
        return Ok(());
    }
    Err("This window is not allowed to change phone plugin grants.".to_owned())
}

pub fn authorize_read_window(label: &str) -> Result<(), String> {
    if label == "settings" || label == "main" {
        return Ok(());
    }
    Err("This window is not allowed to read phone plugin grants.".to_owned())
}

enum DiskState {
    Missing,
    Unreadable,
    Loaded(BTreeMap<String, StoredPlugin>, Option<u32>),
}

fn read_file(path: &PathBuf) -> DiskState {
    let raw = match fs::read_to_string(path) {
        Ok(raw) => raw,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return DiskState::Missing,
        Err(_) => return DiskState::Unreadable,
    };
    let Ok(parsed) = serde_json::from_str::<StoredFile>(&raw) else {
        return DiskState::Unreadable;
    };
    if parsed.version != GRANTS_VERSION {
        return DiskState::Unreadable;
    }
    let grants = parsed
        .grants
        .into_iter()
        .filter(|(id, entry)| valid_surface_owner(id) && !entry.levels.is_empty())
        .collect();
    DiskState::Loaded(grants, parsed.defaults_epoch)
}

fn bridge_devices_path(grants_path: &std::path::Path) -> PathBuf {
    let home = grants_path.parent().map(PathBuf::from).unwrap_or_default();
    home.join("plugins-v3").join("data").join("@fuyu").join("mobile-bridge").join("devices.json")
}

fn has_paired_devices(grants_path: &std::path::Path) -> bool {
    let raw = match fs::read_to_string(bridge_devices_path(grants_path)) {
        Ok(raw) => raw,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return false,
        Err(_) => return true,
    };
    let Ok(book) = serde_json::from_str::<serde_json::Value>(&raw) else {
        return true;
    };
    let Some(devices) = book.get("devices").and_then(serde_json::Value::as_array) else {
        return true;
    };
    devices.iter().any(is_paired_device)
}

fn is_paired_device(device: &serde_json::Value) -> bool {
    let text = |key: &str| device.get(key).is_some_and(serde_json::Value::is_string);
    let number = |key: &str| device.get(key).is_some_and(serde_json::Value::is_number);
    text("id") && text("publicKey") && text("name") && number("pairedAt") && number("lastSeenAt")
}

#[cfg(test)]
#[path = "mobile_surface_tests.rs"]
mod tests;

#[cfg(test)]
#[path = "mobile_surface_defaults_tests.rs"]
mod defaults_tests;
