use std::{
    collections::{BTreeMap, VecDeque},
    fs,
    path::PathBuf,
    time::{SystemTime, UNIX_EPOCH},
};

use serde::{Deserialize, Serialize};

pub(crate) const GRANTS_FILE_NAME: &str = "pointer-plugin-grants.json";
pub(crate) const GRANTS_CHANGED_EVENT: &str = "pointer-plugin-grants-changed";
pub(crate) const ACTIVE_WATCHERS_EVENT: &str = "pointer-monitor-active-changed";
pub(crate) const AUDIT_LIMIT: usize = 50;
const GRANTS_VERSION: u32 = 1;

const SENSITIVE_APP_TOKENS: [&str; 14] = [
    "1password",
    "bitwarden",
    "keepass",
    "keepassxc",
    "lastpass",
    "dashlane",
    "enpass",
    "keychain access",
    "passwords",
    "consent",
    "credentialuibroker",
    "securityagent",
    "coreautha",
    "localauthentication",
];

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Deserialize, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum PointerScope {
    Region,
    Global,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PluginPointerGrant {
    pub plugin_id: String,
    pub scopes: Vec<PointerScope>,
    pub updated_at: i64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum PointerAuditOutcome {
    Succeeded,
    Denied,
    Revoked,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PointerAuditEntry {
    pub at: i64,
    pub plugin_id: String,
    pub scope: PointerScope,
    pub action: String,
    pub outcome: PointerAuditOutcome,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
struct StoredPluginGrants {
    scopes: BTreeMap<PointerScope, i64>,
}

#[derive(Debug, Default, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
struct StoredFile {
    version: u32,
    grants: BTreeMap<String, StoredPluginGrants>,
}

pub(crate) struct PointerGrantStore {
    path: PathBuf,
    grants: BTreeMap<String, StoredPluginGrants>,
    audit: VecDeque<PointerAuditEntry>,
}

impl PointerGrantStore {
    pub(crate) fn load(path: PathBuf) -> Self {
        let grants = read_file(&path);
        Self {
            path,
            grants,
            audit: VecDeque::new(),
        }
    }

    pub(crate) fn list(&self) -> Vec<PluginPointerGrant> {
        self.grants
            .iter()
            .filter(|(_, entry)| !entry.scopes.is_empty())
            .map(|(plugin_id, entry)| to_public_grant(plugin_id, entry))
            .collect()
    }

    pub(crate) fn has_scope(&self, plugin_id: &str, scope: PointerScope) -> bool {
        self.grants
            .get(plugin_id)
            .is_some_and(|entry| entry.scopes.contains_key(&scope))
    }

    pub(crate) fn scopes_of(&self, plugin_id: &str) -> [bool; 2] {
        let Some(entry) = self.grants.get(plugin_id) else {
            return [false; 2];
        };
        [
            entry.scopes.contains_key(&PointerScope::Region),
            entry.scopes.contains_key(&PointerScope::Global),
        ]
    }

    pub(crate) fn set_scope(
        &mut self,
        plugin_id: &str,
        scope: PointerScope,
        granted: bool,
        now_ms: i64,
    ) -> Result<Option<PluginPointerGrant>, String> {
        let trimmed = plugin_id.trim();
        if !valid_plugin_id(trimmed) {
            return Err("Invalid plugin id.".to_owned());
        }
        if granted {
            let entry = self.grants.entry(trimmed.to_owned()).or_default();
            entry.scopes.insert(scope, now_ms);
        } else if let Some(entry) = self.grants.get_mut(trimmed) {
            entry.scopes.remove(&scope);
            if entry.scopes.is_empty() {
                self.grants.remove(trimmed);
            }
        }
        self.save()?;
        self.record_audit(PointerAuditEntry {
            at: now_ms,
            plugin_id: trimmed.to_owned(),
            scope,
            action: if granted { "grant" } else { "revoke" }.to_owned(),
            outcome: if granted {
                PointerAuditOutcome::Succeeded
            } else {
                PointerAuditOutcome::Revoked
            },
        });
        Ok(self.grants.get(trimmed).map(|entry| to_public_grant(trimmed, entry)))
    }

    pub(crate) fn clear(&mut self, plugin_id: &str, now_ms: i64) -> Result<bool, String> {
        let trimmed = plugin_id.trim();
        let Some(removed) = self.grants.remove(trimmed) else {
            return Ok(false);
        };
        self.save()?;
        for scope in removed.scopes.keys().copied() {
            self.record_audit(PointerAuditEntry {
                at: now_ms,
                plugin_id: trimmed.to_owned(),
                scope,
                action: "revokeAll".to_owned(),
                outcome: PointerAuditOutcome::Revoked,
            });
        }
        Ok(true)
    }

    pub(crate) fn record_audit(&mut self, entry: PointerAuditEntry) {
        self.audit.push_front(entry);
        while self.audit.len() > AUDIT_LIMIT {
            self.audit.pop_back();
        }
    }

    pub(crate) fn audit(&self) -> Vec<PointerAuditEntry> {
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
            .map_err(|error| format!("Could not encode pointer monitor grants: {error}"))?;
        crate::fs_write::replace_file(&self.path, &body)
            .map_err(|error| format!("Could not write pointer monitor grants: {error}"))
    }
}

fn to_public_grant(plugin_id: &str, entry: &StoredPluginGrants) -> PluginPointerGrant {
    let scopes = entry.scopes.keys().copied().collect();
    let updated_at = entry.scopes.values().copied().max().unwrap_or(0);
    PluginPointerGrant {
        plugin_id: plugin_id.to_owned(),
        scopes,
        updated_at,
    }
}

pub(crate) fn authorize_grant_window(label: &str, granting: bool) -> Result<(), String> {
    if label == crate::settings_window::WINDOW_LABEL {
        return Ok(());
    }
    if !granting && (label == crate::island::WINDOW_LABEL || label.starts_with("desktop-widgets")) {
        return Ok(());
    }
    Err("This window is not allowed to change plugin pointer monitor grants.".to_owned())
}

pub(crate) fn authorize_read_window(label: &str, settings_only: bool) -> Result<(), String> {
    if label == crate::settings_window::WINDOW_LABEL {
        return Ok(());
    }
    if !settings_only && (label == crate::island::WINDOW_LABEL || label.starts_with("desktop-widgets")) {
        return Ok(());
    }
    Err("This window is not allowed to read plugin pointer monitor grants.".to_owned())
}

pub(crate) fn is_sensitive_app(name: Option<&str>, id: Option<&str>) -> bool {
    let matches = |raw: &str| {
        let lower = raw.trim().to_ascii_lowercase();
        let stem = lower.strip_suffix(".exe").unwrap_or(&lower);
        SENSITIVE_APP_TOKENS.iter().any(|token| stem == *token || stem.contains(token))
    };
    name.is_some_and(matches) || id.is_some_and(matches)
}

pub(crate) fn unix_millis() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|elapsed| i64::try_from(elapsed.as_millis()).unwrap_or(i64::MAX))
        .unwrap_or(0)
}

pub(crate) fn valid_plugin_id(id: &str) -> bool {
    super::system_control_grants::valid_plugin_id(id)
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
