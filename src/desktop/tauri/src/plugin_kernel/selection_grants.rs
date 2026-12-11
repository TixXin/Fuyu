use std::{
    collections::{BTreeMap, VecDeque},
    fs,
    path::PathBuf,
};

use serde::{Deserialize, Serialize};

use super::system_control_grants::valid_plugin_id;

pub(crate) const GRANTS_FILE_NAME: &str = "selection-plugin-grants.json";
pub(crate) const GRANTS_CHANGED_EVENT: &str = "selection-plugin-grants-changed";
pub(crate) const RATE_LIMIT_MAX: usize = 10;
pub(crate) const RATE_LIMIT_WINDOW_MS: i64 = 10_000;
pub(crate) const AUDIT_LIMIT: usize = 50;
const GRANTS_VERSION: u32 = 1;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(rename_all = "lowercase")]
pub enum SelectionSource {
    Accessibility,
    Clipboard,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PluginSelectionGrant {
    pub plugin_id: String,
    pub updated_at: i64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum SelectionAuditOutcome {
    Succeeded,
    Empty,
    Denied,
    RateLimited,
    Blocked,
    Failed,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SelectionAuditEntry {
    pub at: i64,
    pub plugin_id: String,
    pub source: Option<SelectionSource>,
    pub app: Option<String>,
    pub outcome: SelectionAuditOutcome,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum ReadCheckError {
    PermissionDenied,
    RateLimited,
}

#[derive(Debug, Default, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
struct StoredFile {
    version: u32,
    grants: BTreeMap<String, i64>,
}

pub(crate) struct GrantStore {
    path: PathBuf,
    grants: BTreeMap<String, i64>,
    calls: BTreeMap<String, VecDeque<i64>>,
    audit: VecDeque<SelectionAuditEntry>,
}

impl GrantStore {
    pub(crate) fn load(path: PathBuf) -> Self {
        let grants = read_file(&path);
        Self {
            path,
            grants,
            calls: BTreeMap::new(),
            audit: VecDeque::new(),
        }
    }

    pub(crate) fn list(&self) -> Vec<PluginSelectionGrant> {
        self.grants
            .iter()
            .map(|(plugin_id, updated_at)| PluginSelectionGrant {
                plugin_id: plugin_id.clone(),
                updated_at: *updated_at,
            })
            .collect()
    }

    pub(crate) fn is_granted(&self, plugin_id: &str) -> bool {
        self.grants.contains_key(plugin_id)
    }

    pub(crate) fn set(&mut self, plugin_id: &str, granted: bool, now_ms: i64) -> Result<Option<PluginSelectionGrant>, String> {
        let trimmed = plugin_id.trim();
        if !valid_plugin_id(trimmed) {
            return Err("Invalid plugin id.".to_owned());
        }
        if granted {
            self.grants.insert(trimmed.to_owned(), now_ms);
        } else {
            self.grants.remove(trimmed);
            self.calls.remove(trimmed);
        }
        self.save()?;
        Ok(self.grants.get(trimmed).map(|updated_at| PluginSelectionGrant {
            plugin_id: trimmed.to_owned(),
            updated_at: *updated_at,
        }))
    }

    pub(crate) fn clear(&mut self, plugin_id: &str) -> Result<bool, String> {
        let trimmed = plugin_id.trim();
        self.calls.remove(trimmed);
        if self.grants.remove(trimmed).is_none() {
            return Ok(false);
        }
        self.save()?;
        Ok(true)
    }

    pub(crate) fn check_read(&mut self, plugin_id: &str, now_ms: i64) -> Result<(), ReadCheckError> {
        if !self.is_granted(plugin_id) {
            self.record(plugin_id, None, None, SelectionAuditOutcome::Denied, now_ms);
            return Err(ReadCheckError::PermissionDenied);
        }
        let cutoff = now_ms.saturating_sub(RATE_LIMIT_WINDOW_MS);
        let window = self.calls.entry(plugin_id.to_owned()).or_default();
        while window.front().is_some_and(|at| *at < cutoff) {
            window.pop_front();
        }
        if window.len() >= RATE_LIMIT_MAX {
            self.record(plugin_id, None, None, SelectionAuditOutcome::RateLimited, now_ms);
            return Err(ReadCheckError::RateLimited);
        }
        window.push_back(now_ms);
        Ok(())
    }

    pub(crate) fn record(
        &mut self,
        plugin_id: &str,
        source: Option<SelectionSource>,
        app: Option<String>,
        outcome: SelectionAuditOutcome,
        now_ms: i64,
    ) {
        self.audit.push_front(SelectionAuditEntry {
            at: now_ms,
            plugin_id: plugin_id.to_owned(),
            source,
            app,
            outcome,
        });
        while self.audit.len() > AUDIT_LIMIT {
            self.audit.pop_back();
        }
    }

    pub(crate) fn audit(&self) -> Vec<SelectionAuditEntry> {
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
        let body = serde_json::to_vec_pretty(&file).map_err(|error| format!("Could not encode selection grants: {error}"))?;
        crate::fs_write::replace_file(&self.path, &body).map_err(|error| format!("Could not write selection grants: {error}"))
    }
}

pub(crate) fn authorize_grant_window(label: &str, granting: bool) -> Result<(), String> {
    if label == crate::settings_window::WINDOW_LABEL {
        return Ok(());
    }
    if !granting && label == crate::island::WINDOW_LABEL {
        return Ok(());
    }
    Err("This window is not allowed to change plugin selection grants.".to_owned())
}

pub(crate) fn authorize_read_window(label: &str) -> Result<(), String> {
    if label == crate::settings_window::WINDOW_LABEL || label == crate::island::WINDOW_LABEL {
        return Ok(());
    }
    Err("This window is not allowed to read plugin selection grants.".to_owned())
}

fn read_file(path: &PathBuf) -> BTreeMap<String, i64> {
    let Ok(raw) = fs::read_to_string(path) else {
        return BTreeMap::new();
    };
    let Ok(parsed) = serde_json::from_str::<StoredFile>(&raw) else {
        return BTreeMap::new();
    };
    if parsed.version != GRANTS_VERSION {
        return BTreeMap::new();
    }
    parsed.grants.into_iter().filter(|(id, _)| valid_plugin_id(id)).collect()
}
