use std::{
    collections::{BTreeMap, VecDeque},
    fs,
    path::PathBuf,
    time::{SystemTime, UNIX_EPOCH},
};

use serde::{Deserialize, Serialize};

pub const GRANTS_FILE_NAME: &str = "system-control-plugin-grants.json";
pub const GRANTS_CHANGED_EVENT: &str = "system-control-plugin-grants-changed";
pub const CONTINUOUS_RATE_LIMIT_MAX: usize = 40;
pub const DISCRETE_RATE_LIMIT_MAX: usize = 5;
pub const RATE_LIMIT_WINDOW_MS: i64 = 10_000;
pub const COMPUTER_RATE_LIMIT_MAX: usize = 20;
pub const TRIM_COOLDOWN_MS: i64 = 30_000;
pub const AUDIT_LIMIT: usize = 100;
const GRANTS_VERSION: u32 = 1;

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Deserialize, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum SystemControlScope {
    Audio,
    Display,
    Power,
    Apps,
    Computer,
    WindowsRead,
    WindowsWrite,
    Radio,
    Input,
    CaptureScreen,
    DragFiles,
    Biometrics,
    AgentsTranscript,
    ClipboardRead,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PluginSystemGrant {
    pub plugin_id: String,
    pub scopes: Vec<SystemControlScope>,
    pub updated_at: i64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum SystemControlAuditOutcome {
    Succeeded,
    Denied,
    RateLimited,
    Failed,
    ScreenLocked,
    RestrictedApp,
    Stopped,
    Stale,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SystemControlAuditEntry {
    pub at: i64,
    pub plugin_id: String,
    pub scope: SystemControlScope,
    pub action: String,
    pub outcome: SystemControlAuditOutcome,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub target: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WriteCheckError {
    PermissionDenied,
    RateLimited,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RateBucket {
    Continuous,
    Discrete,
    TrimMemory,
    Computer,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
struct StoredPluginGrants {
    scopes: BTreeMap<SystemControlScope, i64>,
    #[serde(skip)]
    biometric_revision: u64,
}

#[derive(Debug, Default, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
struct StoredFile {
    version: u32,
    grants: BTreeMap<String, StoredPluginGrants>,
}

pub struct GrantStore {
    next_biometric_revision: u64,
    path: PathBuf,
    grants: BTreeMap<String, StoredPluginGrants>,
    continuous_calls: BTreeMap<String, VecDeque<i64>>,
    discrete_calls: BTreeMap<String, VecDeque<i64>>,
    computer_calls: BTreeMap<String, VecDeque<i64>>,
    last_trim: BTreeMap<String, i64>,
    audit: VecDeque<SystemControlAuditEntry>,
}

impl GrantStore {
    pub fn load(path: PathBuf) -> Self {
        let grants = read_file(&path);
        Self {
            path,
            grants,
            next_biometric_revision: 1,
            continuous_calls: BTreeMap::new(),
            discrete_calls: BTreeMap::new(),
            computer_calls: BTreeMap::new(),
            last_trim: BTreeMap::new(),
            audit: VecDeque::new(),
        }
    }

    pub fn list(&self) -> Vec<PluginSystemGrant> {
        self.grants
            .iter()
            .filter(|(_, entry)| !entry.scopes.is_empty())
            .map(|(plugin_id, entry)| to_public_grant(plugin_id, entry))
            .collect()
    }

    pub fn has_scope(&self, plugin_id: &str, scope: SystemControlScope) -> bool {
        self.grants
            .get(plugin_id)
            .is_some_and(|entry| entry.scopes.contains_key(&scope))
    }

    pub fn biometric_revision(&self, plugin_id: &str) -> Option<u64> {
        let grant = self.grants.get(plugin_id)?;
        grant.scopes.contains_key(&SystemControlScope::Biometrics).then_some(grant.biometric_revision)
    }

    pub fn scopes_of(&self, plugin_id: &str) -> [bool; 7] {
        let Some(entry) = self.grants.get(plugin_id) else {
            return [false; 7];
        };
        [
            entry.scopes.contains_key(&SystemControlScope::Audio),
            entry.scopes.contains_key(&SystemControlScope::Display),
            entry.scopes.contains_key(&SystemControlScope::Power),
            entry.scopes.contains_key(&SystemControlScope::Apps),
            entry.scopes.contains_key(&SystemControlScope::Computer),
            entry.scopes.contains_key(&SystemControlScope::Radio),
            entry.scopes.contains_key(&SystemControlScope::Input),
        ]
    }

    pub fn set_scope(
        &mut self,
        plugin_id: &str,
        scope: SystemControlScope,
        granted: bool,
        now_ms: i64,
    ) -> Result<Option<PluginSystemGrant>, String> {
        let trimmed = plugin_id.trim();
        if !valid_plugin_id(trimmed) {
            return Err("Invalid plugin id.".to_owned());
        }
        if granted {
            let entry = self.grants.entry(trimmed.to_owned()).or_default();
            if scope == SystemControlScope::Biometrics && !entry.scopes.contains_key(&scope) {
                entry.biometric_revision = self.next_biometric_revision;
                self.next_biometric_revision += 1;
            }
            entry.scopes.insert(scope, now_ms);
        } else if let Some(entry) = self.grants.get_mut(trimmed) {
            entry.scopes.remove(&scope);
            if entry.scopes.is_empty() {
                self.grants.remove(trimmed);
            }
        }
        self.save()?;
        Ok(self.grants.get(trimmed).map(|entry| to_public_grant(trimmed, entry)))
    }

    pub fn clear(&mut self, plugin_id: &str) -> Result<bool, String> {
        let trimmed = plugin_id.trim();
        if self.grants.remove(trimmed).is_none() {
            return Ok(false);
        }
        self.save()?;
        Ok(true)
    }

    pub fn check_write(
        &mut self,
        plugin_id: &str,
        scope: SystemControlScope,
        action: &str,
        bucket: RateBucket,
        now_ms: i64,
    ) -> Result<(), WriteCheckError> {
        self.check_write_on(plugin_id, scope, action, None, bucket, now_ms)
    }

    pub fn check_write_on(
        &mut self,
        plugin_id: &str,
        scope: SystemControlScope,
        action: &str,
        target: Option<&str>,
        bucket: RateBucket,
        now_ms: i64,
    ) -> Result<(), WriteCheckError> {
        if !self.has_scope(plugin_id, scope) {
            self.record_audit(SystemControlAuditEntry {
                at: now_ms,
                plugin_id: plugin_id.to_owned(),
                scope,
                action: action.to_owned(),
                outcome: SystemControlAuditOutcome::Denied,
                target: target.map(str::to_owned),
            });
            return Err(WriteCheckError::PermissionDenied);
        }
        let allowed = match bucket {
            RateBucket::Continuous => check_window(&mut self.continuous_calls, plugin_id, now_ms, CONTINUOUS_RATE_LIMIT_MAX),
            RateBucket::Discrete => check_window(&mut self.discrete_calls, plugin_id, now_ms, DISCRETE_RATE_LIMIT_MAX),
            RateBucket::Computer => check_window(&mut self.computer_calls, plugin_id, now_ms, COMPUTER_RATE_LIMIT_MAX),
            RateBucket::TrimMemory => {
                let discrete_ok = check_window(&mut self.discrete_calls, plugin_id, now_ms, DISCRETE_RATE_LIMIT_MAX);
                let cooldown_ok = self
                    .last_trim
                    .get(plugin_id)
                    .is_none_or(|last| now_ms.saturating_sub(*last) >= TRIM_COOLDOWN_MS);
                if discrete_ok && cooldown_ok {
                    self.last_trim.insert(plugin_id.to_owned(), now_ms);
                    true
                } else {
                    false
                }
            }
        };
        if !allowed {
            self.record_audit(SystemControlAuditEntry {
                at: now_ms,
                plugin_id: plugin_id.to_owned(),
                scope,
                action: action.to_owned(),
                outcome: SystemControlAuditOutcome::RateLimited,
                target: target.map(str::to_owned),
            });
            return Err(WriteCheckError::RateLimited);
        }
        Ok(())
    }

    pub fn record_audit(&mut self, entry: SystemControlAuditEntry) {
        self.audit.push_front(entry);
        while self.audit.len() > AUDIT_LIMIT {
            self.audit.pop_back();
        }
    }

    pub fn audit(&self) -> Vec<SystemControlAuditEntry> {
        self.audit.iter().cloned().collect()
    }

    fn save(&self) -> Result<(), String> {
        if let Some(parent) = self.path.parent() {
            fs::create_dir_all(parent).map_err(|error| format!("Could not create grants directory: {error}"))?;
        }
        let file = StoredFile {
            version: GRANTS_VERSION,
            grants: self.grants.clone(),
        };
        let body = serde_json::to_vec_pretty(&file)
            .map_err(|error| format!("Could not encode system control grants: {error}"))?;
        fuyu_base::fs_write::replace_file(&self.path, &body)
            .map_err(|error| format!("Could not write system control grants: {error}"))
    }
}

fn check_window(
    table: &mut BTreeMap<String, VecDeque<i64>>,
    plugin_id: &str,
    now_ms: i64,
    limit: usize,
) -> bool {
    let cutoff = now_ms.saturating_sub(RATE_LIMIT_WINDOW_MS);
    let window = table.entry(plugin_id.to_owned()).or_default();
    while window.front().is_some_and(|at| *at < cutoff) {
        window.pop_front();
    }
    if window.len() >= limit {
        return false;
    }
    window.push_back(now_ms);
    true
}

fn to_public_grant(plugin_id: &str, entry: &StoredPluginGrants) -> PluginSystemGrant {
    let scopes = entry.scopes.keys().copied().collect();
    let updated_at = entry.scopes.values().copied().max().unwrap_or(0);
    PluginSystemGrant {
        plugin_id: plugin_id.to_owned(),
        scopes,
        updated_at,
    }
}

pub fn authorize_grant_window(label: &str, granting: bool) -> Result<(), String> {
    if label == "settings" {
        return Ok(());
    }
    if !granting && (label == "main" || label.starts_with("desktop-widgets")) {
        return Ok(());
    }
    Err("This window is not allowed to change plugin system control grants.".to_owned())
}

pub fn authorize_read_window(label: &str, settings_only: bool) -> Result<(), String> {
    if label == "settings" {
        return Ok(());
    }
    if !settings_only && (label == "main" || label.starts_with("desktop-widgets")) {
        return Ok(());
    }
    Err("This window is not allowed to read plugin system control grants.".to_owned())
}

pub fn unix_millis() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|elapsed| i64::try_from(elapsed.as_millis()).unwrap_or(i64::MAX))
        .unwrap_or(0)
}

pub fn valid_plugin_id(id: &str) -> bool {
    if id.is_empty() || id.len() > 214 {
        return false;
    }
    let parts: Vec<&str> = id.split('/').collect();
    let shaped = parts.len() == 1 || (parts.len() == 2 && parts[0].starts_with('@'));
    shaped
        && parts.iter().all(|part| {
            !part.is_empty()
                && *part != "."
                && *part != ".."
                && part
                    .chars()
                    .all(|ch| ch.is_ascii_alphanumeric() || "@._-".contains(ch))
        })
}

fn read_file(path: &PathBuf) -> BTreeMap<String, StoredPluginGrants> {
    let Ok(raw) = fs::read_to_string(path) else {
        return BTreeMap::new();
    };
    let Ok(parsed) = serde_json::from_str::<StoredFile>(&raw) else {
        return BTreeMap::new();
    };
    if parsed.version != GRANTS_VERSION {
        return BTreeMap::new();
    }
    parsed
        .grants
        .into_iter()
        .filter(|(id, entry)| valid_plugin_id(id) && !entry.scopes.is_empty())
        .collect()
}

#[cfg(test)]
#[path = "system_control_tests.rs"]
mod tests;
