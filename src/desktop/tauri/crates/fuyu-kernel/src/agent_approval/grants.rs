use std::{
    collections::{BTreeMap, VecDeque},
    fs,
    path::PathBuf,
    time::{SystemTime, UNIX_EPOCH},
};

use serde::{Deserialize, Serialize};

use super::decision::Decision;

pub const GRANTS_FILE_NAME: &str = "approval-plugin-grants.json";
pub const GRANTS_CHANGED_EVENT: &str = "agent-approval-plugin-grants-changed";
pub(crate) const RATE_LIMIT_MAX: usize = 5;
pub(crate) const RATE_LIMIT_WINDOW_MS: i64 = 10_000;
pub(crate) const AUDIT_LIMIT: usize = 50;
const GRANTS_VERSION: u32 = 1;

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Deserialize, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum ApprovalGrantLevel {
    DenyOnly,
    AllowAndDeny,
    AllowSessionAndDeny,
}

impl ApprovalGrantLevel {
    pub fn allows(self, decision: Decision) -> bool {
        match self {
            Self::DenyOnly => matches!(decision, Decision::Deny),
            Self::AllowAndDeny => matches!(decision, Decision::Allow | Decision::Deny | Decision::Answer),
            Self::AllowSessionAndDeny => {
                matches!(decision, Decision::Allow | Decision::AllowSession | Decision::Deny | Decision::Answer)
            }
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PluginApprovalGrant {
    pub plugin_id: String,
    pub level: ApprovalGrantLevel,
    pub granted_at: i64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum PluginApprovalAuditOutcome {
    Allowed,
    Denied,
    NotPermitted,
    RateLimited,
    Rejected,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PluginApprovalAuditEntry {
    pub at: i64,
    pub plugin_id: String,
    pub approval_id: u64,
    pub agent: String,
    pub tool_name: String,
    pub decision: Decision,
    pub outcome: PluginApprovalAuditOutcome,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub scope: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum DecideCheckError {
    PermissionDenied,
    NotPermitted,
    RateLimited,
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
struct StoredGrant {
    level: ApprovalGrantLevel,
    granted_at: i64,
}

#[derive(Debug, Default, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
struct StoredFile {
    version: u32,
    grants: BTreeMap<String, StoredGrant>,
}

pub struct GrantStore {
    path: PathBuf,
    grants: BTreeMap<String, StoredGrant>,
    calls: BTreeMap<String, VecDeque<i64>>,
    audit: VecDeque<PluginApprovalAuditEntry>,
}

pub(crate) struct DecideCheck<'a> {
    pub(crate) plugin_id: &'a str,
    pub(crate) decision: Decision,
    pub(crate) approval_id: u64,
    pub(crate) agent: &'a str,
    pub(crate) tool_name: &'a str,
    pub(crate) scope: Option<String>,
    pub(crate) now_ms: i64,
}

impl GrantStore {
    pub(crate) fn load(path: PathBuf) -> Self {
        let grants = read_file(&path);
        Self { path, grants, calls: BTreeMap::new(), audit: VecDeque::new() }
    }

    pub(crate) fn list(&self) -> Vec<PluginApprovalGrant> {
        self.grants
            .iter()
            .map(|(plugin_id, grant)| PluginApprovalGrant {
                plugin_id: plugin_id.clone(),
                level: grant.level,
                granted_at: grant.granted_at,
            })
            .collect()
    }

    pub(crate) fn level_of(&self, plugin_id: &str) -> Option<ApprovalGrantLevel> {
        self.grants.get(plugin_id).map(|grant| grant.level)
    }

    pub(crate) fn set(
        &mut self,
        plugin_id: &str,
        level: Option<ApprovalGrantLevel>,
        now_ms: i64,
    ) -> Result<Option<PluginApprovalGrant>, String> {
        let trimmed = plugin_id.trim();
        if !valid_plugin_id(trimmed) {
            return Err("Invalid plugin id.".to_string());
        }
        let mut next = self.grants.clone();
        match level {
            Some(level) => next.insert(trimmed.to_string(), StoredGrant { level, granted_at: now_ms }),
            None => next.remove(trimmed),
        };
        let saved = self.save(&next);
        if saved.is_ok() || level.is_none_or(|level| self.level_of(trimmed).is_some_and(|held| level < held)) {
            self.grants = next;
        }
        saved?;
        Ok(level.map(|level| PluginApprovalGrant { plugin_id: trimmed.to_string(), level, granted_at: now_ms }))
    }

    pub(crate) fn clear(&mut self, plugin_id: &str) -> Result<bool, String> {
        if self.level_of(plugin_id.trim()).is_none() {
            return Ok(false);
        }
        self.set(plugin_id, None, 0)?;
        Ok(true)
    }

    pub(crate) fn check_decide(&mut self, check: DecideCheck<'_>) -> Result<ApprovalGrantLevel, DecideCheckError> {
        let DecideCheck { plugin_id, decision, approval_id, agent, tool_name, scope, now_ms } = check;
        let Some(level) = self.grants.get(plugin_id).map(|grant| grant.level) else {
            return Err(DecideCheckError::PermissionDenied);
        };
        if !level.allows(decision) {
            self.record_audit(PluginApprovalAuditEntry {
                at: now_ms,
                plugin_id: plugin_id.to_string(),
                approval_id,
                agent: agent.to_string(),
                tool_name: tool_name.to_string(),
                decision,
                outcome: PluginApprovalAuditOutcome::NotPermitted,
                scope,
            });
            return Err(DecideCheckError::NotPermitted);
        }
        let cutoff = now_ms.saturating_sub(RATE_LIMIT_WINDOW_MS);
        let window = self.calls.entry(plugin_id.to_string()).or_default();
        while window.front().is_some_and(|at| *at < cutoff) {
            window.pop_front();
        }
        if window.len() >= RATE_LIMIT_MAX {
            self.record_audit(PluginApprovalAuditEntry {
                at: now_ms,
                plugin_id: plugin_id.to_string(),
                approval_id,
                agent: agent.to_string(),
                tool_name: tool_name.to_string(),
                decision,
                outcome: PluginApprovalAuditOutcome::RateLimited,
                scope,
            });
            return Err(DecideCheckError::RateLimited);
        }
        window.push_back(now_ms);
        Ok(level)
    }

    pub(crate) fn record_audit(&mut self, entry: PluginApprovalAuditEntry) {
        self.audit.push_front(entry);
        while self.audit.len() > AUDIT_LIMIT {
            self.audit.pop_back();
        }
    }

    pub(crate) fn audit(&self) -> Vec<PluginApprovalAuditEntry> {
        self.audit.iter().cloned().collect()
    }

    fn save(&self, grants: &BTreeMap<String, StoredGrant>) -> Result<(), String> {
        if let Some(parent) = self.path.parent() {
            fs::create_dir_all(parent).map_err(|error| format!("Could not create grants directory: {error}"))?;
        }
        let file = StoredFile { version: GRANTS_VERSION, grants: grants.clone() };
        let body = serde_json::to_vec_pretty(&file).map_err(|error| format!("Could not encode approval grants: {error}"))?;
        fuyu_base::fs_write::replace_file(&self.path, &body).map_err(|error| format!("Could not write approval grants: {error}"))
    }
}

pub fn authorize_grant_window(label: &str, granting: bool) -> Result<(), String> {
    if label == "settings" {
        return Ok(());
    }
    if !granting && label == "main" {
        return Ok(());
    }
    Err("This window is not allowed to change plugin approval grants.".to_string())
}

pub fn authorize_read_window(label: &str, settings_only: bool) -> Result<(), String> {
    if label == "settings" {
        return Ok(());
    }
    if !settings_only && label == "main" {
        return Ok(());
    }
    Err("This window is not allowed to read plugin approval grants.".to_string())
}

pub fn unix_millis() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|elapsed| i64::try_from(elapsed.as_millis()).unwrap_or(i64::MAX))
        .unwrap_or(0)
}

fn valid_plugin_id(id: &str) -> bool {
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
                && part.chars().all(|ch| ch.is_ascii_alphanumeric() || "@._-".contains(ch))
        })
}

#[derive(Debug, Default, Deserialize)]
#[serde(rename_all = "camelCase", default)]
struct RawStoredFile {
    grants: BTreeMap<String, serde_json::Value>,
}

fn parse_stored_grant(raw: &serde_json::Value) -> Option<StoredGrant> {
    let obj = raw.as_object()?;
    let granted_at = obj.get("grantedAt").and_then(serde_json::Value::as_i64).unwrap_or(0);
    let level = match obj.get("level").and_then(serde_json::Value::as_str)? {
        "deny-only" => ApprovalGrantLevel::DenyOnly,
        "allow-and-deny" => ApprovalGrantLevel::AllowAndDeny,
        "allow-session-and-deny" => ApprovalGrantLevel::AllowSessionAndDeny,
        _ => return None,
    };
    Some(StoredGrant { level, granted_at })
}

fn read_file(path: &PathBuf) -> BTreeMap<String, StoredGrant> {
    let Ok(text) = fs::read_to_string(path) else {
        return BTreeMap::new();
    };
    let Ok(parsed) = serde_json::from_str::<RawStoredFile>(&text) else {
        return BTreeMap::new();
    };
    parsed
        .grants
        .into_iter()
        .filter(|(id, _)| valid_plugin_id(id))
        .filter_map(|(id, raw)| Some((id, parse_stored_grant(&raw)?)))
        .collect()
}
