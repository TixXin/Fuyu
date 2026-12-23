use std::{
    collections::{BTreeMap, BTreeSet, VecDeque},
    fs,
    path::{Path, PathBuf},
};

use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::{
    settings::DESKTOP_WIDGETS_KEY,
    settings_file::{self, Commit, SettingChange, Switches},
};

use super::system_control_grants::valid_plugin_id;

#[path = "desktop_widgets_owner.rs"]
mod owner;
pub use owner::{
    confirm_add_text, is_builtin_widget_id, owner_plugin_of_widget, sanitize_plugin_display_name,
    validate_desktop_widgets_payload, validate_plugin_widgets_payload, validate_user_widgets_payload,
    PayloadSizeError, BUILTIN_DESKTOP_WIDGETS_OWNER, BUILTIN_WIDGET_IDS, MAX_LAYOUT_BYTES,
    MAX_PLUGIN_CONFIG_BYTES, MAX_PLUGIN_DISPLAY_NAME_CHARS, MAX_USER_STORAGE_CEILING_BYTES,
    MAX_WIDGET_CONFIG_BYTES,
};

pub const GRANTS_FILE_NAME: &str = "desktop-widgets-plugin-grants.json";
pub const GRANTS_CHANGED_EVENT: &str = "desktop-widgets-plugin-grants-changed";
pub const SETTINGS_CHANGED_WINDOW_EVENT: &str = "desktop-widgets-settings-changed";
pub const GRANT_DECISION_HOST_EVENT: &str = "desktopWidgets.grantDecision";
pub const DENY_COOLDOWN_MS: i64 = 5 * 60 * 1000;
pub const PROMPT_PENDING_TTL_MS: i64 = 2 * 60 * 1000;
pub const ACTIVE_PROMPT_TIMEOUT_MS: i64 = 10 * 60 * 1000;
pub const MAX_PENDING_PROMPTS: usize = 16;
const GRANTS_VERSION: u32 = 1;

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PluginDesktopWidgetGrant {
    pub plugin_id: String,
    pub updated_at: i64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[cfg_attr(feature = "ts-rs", derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub struct HostDesktopWidgetGrantStatus {
    pub granted: bool,
    pub status: Option<String>,
    #[cfg_attr(feature = "ts-rs", ts(type = "number | null"))]
    pub request_id: Option<u64>,
    #[cfg_attr(feature = "ts-rs", ts(type = "number | null"))]
    pub retry_after_ms: Option<i64>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[cfg_attr(feature = "ts-rs", derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub struct HostDesktopWidgetGrantClear {
    pub cleared: bool,
    #[cfg_attr(feature = "ts-rs", ts(type = "number"))]
    pub removed_widgets: usize,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[cfg_attr(feature = "ts-rs", derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub struct HostDesktopWidgetsMutateResult {
    pub conflict: bool,
    pub current: Option<String>,
    #[cfg_attr(feature = "ts-rs", ts(type = "number"))]
    pub version: u64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DesktopWidgetsSettingsSnapshot {
    pub raw: Option<String>,
    pub version: u64,
    pub source: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DesktopWidgetsSaveResult {
    pub saved: bool,
    pub conflict: bool,
    pub raw: Option<String>,
    pub version: u64,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DesktopWidgetsWriteOutcome {
    pub conflict: bool,
    pub current: Option<String>,
    pub previous: Option<Value>,
    pub written: Option<String>,
}

#[derive(Debug, Default, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
struct StoredFile {
    version: u32,
    #[serde(default)]
    grants: BTreeMap<String, i64>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    denied: BTreeMap<String, i64>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    owned_widgets: BTreeMap<String, BTreeSet<String>>,
}

pub struct GrantStore {
    path: PathBuf,
    grants: BTreeMap<String, i64>,
    denied: BTreeMap<String, i64>,
    owned_widgets: BTreeMap<String, BTreeSet<String>>,
}

fn valid_widget_id(raw: &str) -> bool {
    let bytes = raw.as_bytes();
    if bytes.is_empty() || bytes.len() > 64 || !bytes[0].is_ascii_alphanumeric() {
        return false;
    }
    bytes
        .iter()
        .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'.' | b'_' | b':' | b'-'))
}

impl GrantStore {
    pub fn load(path: PathBuf) -> Self {
        let loaded = read_file(&path);
        Self {
            path,
            grants: loaded.grants,
            denied: loaded.denied,
            owned_widgets: loaded.owned_widgets,
        }
    }

    pub fn list(&self) -> Vec<PluginDesktopWidgetGrant> {
        self.grants
            .iter()
            .map(|(plugin_id, updated_at)| PluginDesktopWidgetGrant {
                plugin_id: plugin_id.clone(),
                updated_at: *updated_at,
            })
            .collect()
    }

    pub fn is_granted(&self, plugin_id: &str) -> bool {
        self.grants.contains_key(plugin_id)
    }

    pub fn owned_widgets(&self) -> &BTreeMap<String, BTreeSet<String>> {
        &self.owned_widgets
    }

    pub fn known_plugin_ids(&self) -> BTreeSet<String> {
        let mut out = BTreeSet::new();
        for id in self.grants.keys() {
            out.insert(id.clone());
        }
        for id in self.denied.keys() {
            out.insert(id.clone());
        }
        for id in self.owned_widgets.keys() {
            out.insert(id.clone());
        }
        out
    }

    pub fn sync_owned_widgets(
        &mut self,
        incoming: BTreeMap<String, BTreeSet<String>>,
    ) -> Result<bool, String> {
        let mut cleaned = BTreeMap::new();
        for (plugin_id, ids) in incoming {
            let trimmed = plugin_id.trim();
            if !valid_plugin_id(trimmed) {
                continue;
            }
            let valid_ids: BTreeSet<String> = ids
                .into_iter()
                .map(|item| item.trim().to_owned())
                .filter(|item| valid_widget_id(item))
                .collect();
            if !valid_ids.is_empty() {
                cleaned.insert(trimmed.to_owned(), valid_ids);
            }
        }
        if cleaned == self.owned_widgets {
            return Ok(false);
        }
        self.owned_widgets = cleaned;
        self.save()?;
        Ok(true)
    }

    pub fn cooldown_remaining_ms(&self, plugin_id: &str, now_ms: i64, cooldown_ms: i64) -> Option<i64> {
        let denied_at = *self.denied.get(plugin_id)?;
        let expires_at = denied_at.saturating_add(cooldown_ms);
        if now_ms < expires_at {
            Some(expires_at.saturating_sub(now_ms))
        } else {
            None
        }
    }

    pub fn record_denial(&mut self, plugin_id: &str, now_ms: i64) -> Result<(), String> {
        let trimmed = plugin_id.trim();
        if !valid_plugin_id(trimmed) {
            return Err("Invalid plugin id.".to_owned());
        }
        self.denied.insert(trimmed.to_owned(), now_ms);
        self.save()
    }

    pub fn set(
        &mut self,
        plugin_id: &str,
        granted: bool,
        now_ms: i64,
    ) -> Result<Option<PluginDesktopWidgetGrant>, String> {
        let trimmed = plugin_id.trim();
        if !valid_plugin_id(trimmed) {
            return Err("Invalid plugin id.".to_owned());
        }
        if granted {
            self.grants.insert(trimmed.to_owned(), now_ms);
            self.denied.remove(trimmed);
        } else {
            self.grants.remove(trimmed);
            self.denied.insert(trimmed.to_owned(), now_ms);
        }
        self.save()?;
        Ok(self.grants.get(trimmed).map(|updated_at| PluginDesktopWidgetGrant {
            plugin_id: trimmed.to_owned(),
            updated_at: *updated_at,
        }))
    }

    pub fn revoke(&mut self, plugin_id: &str, now_ms: i64) -> Result<bool, String> {
        let trimmed = plugin_id.trim();
        if !valid_plugin_id(trimmed) {
            return Err("Invalid plugin id.".to_owned());
        }
        let removed_grant = self.grants.remove(trimmed).is_some();
        self.denied.insert(trimmed.to_owned(), now_ms);
        self.save()?;
        Ok(removed_grant)
    }

    pub fn clear(&mut self, plugin_id: &str) -> Result<bool, String> {
        let trimmed = plugin_id.trim();
        let removed_grant = self.grants.remove(trimmed).is_some();
        let removed_denial = self.denied.remove(trimmed).is_some();
        let removed_owned = self.owned_widgets.remove(trimmed).is_some();
        if !removed_grant && !removed_denial && !removed_owned {
            return Ok(false);
        }
        self.save()?;
        Ok(true)
    }

    fn save(&self) -> Result<(), String> {
        if let Some(parent) = self.path.parent() {
            fs::create_dir_all(parent)
                .map_err(|error| format!("Could not create grants directory: {error}"))?;
        }
        let file = StoredFile {
            version: GRANTS_VERSION,
            grants: self.grants.clone(),
            denied: self.denied.clone(),
            owned_widgets: self.owned_widgets.clone(),
        };
        let body = serde_json::to_vec_pretty(&file)
            .map_err(|error| format!("Could not encode desktop widget grants: {error}"))?;
        fuyu_base::fs_write::replace_file(&self.path, &body)
            .map_err(|error| format!("Could not write desktop widget grants: {error}"))
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PendingPrompt {
    pub plugin_id: String,
    pub plugin_name: Option<String>,
    pub request_id: u64,
    pub queued_at_ms: i64,
    pub started_at_ms: i64,
    pub cancelled: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum BeginPromptOutcome {
    AlreadyGranted,
    AlreadyPending,
    Cooldown { retry_after_ms: i64 },
    DeniedNoPrompt,
    ShowNow(PendingPrompt),
    Queued { request_id: u64 },
}

#[derive(Debug, Default)]
pub struct GrantPromptCoordinator {
    next_request_id: u64,
    active: Option<PendingPrompt>,
    queue: VecDeque<PendingPrompt>,
}

impl GrantPromptCoordinator {
    pub fn new() -> Self {
        Self::default()
    }

    fn prune_stale_queue(&mut self, now_ms: i64) {
        self.queue
            .retain(|item| now_ms.saturating_sub(item.queued_at_ms) < PROMPT_PENDING_TTL_MS);
    }

    fn has_pending(&self, plugin_id: &str) -> bool {
        self.active.as_ref().is_some_and(|item| item.plugin_id == plugin_id)
            || self.queue.iter().any(|item| item.plugin_id == plugin_id)
    }

    pub fn begin(
        &mut self,
        store: &GrantStore,
        plugin_id: &str,
        plugin_name: Option<String>,
        allow_prompt: bool,
        now_ms: i64,
        cooldown_ms: i64,
    ) -> BeginPromptOutcome {
        self.prune_stale_queue(now_ms);
        if store.is_granted(plugin_id) {
            return BeginPromptOutcome::AlreadyGranted;
        }
        if self.has_pending(plugin_id) {
            return BeginPromptOutcome::AlreadyPending;
        }
        if let Some(retry_after_ms) = store.cooldown_remaining_ms(plugin_id, now_ms, cooldown_ms) {
            return BeginPromptOutcome::Cooldown { retry_after_ms };
        }
        if !allow_prompt {
            return BeginPromptOutcome::DeniedNoPrompt;
        }
        if self.queue.len() >= MAX_PENDING_PROMPTS {
            return BeginPromptOutcome::AlreadyPending;
        }
        self.next_request_id = self.next_request_id.saturating_add(1);
        if self.active.is_none() {
            let prompt = PendingPrompt {
                plugin_id: plugin_id.to_owned(),
                plugin_name,
                request_id: self.next_request_id,
                queued_at_ms: now_ms,
                started_at_ms: now_ms,
                cancelled: false,
            };
            self.active = Some(prompt.clone());
            BeginPromptOutcome::ShowNow(prompt)
        } else {
            let prompt = PendingPrompt {
                plugin_id: plugin_id.to_owned(),
                plugin_name,
                request_id: self.next_request_id,
                queued_at_ms: now_ms,
                started_at_ms: 0,
                cancelled: false,
            };
            let request_id = prompt.request_id;
            self.queue.push_back(prompt);
            BeginPromptOutcome::Queued { request_id }
        }
    }

    pub fn mark_active_shown(&mut self, request_id: u64, shown_at_ms: i64) {
        if let Some(active) = self.active.as_mut() {
            if active.request_id == request_id {
                active.started_at_ms = shown_at_ms;
            }
        }
    }

    pub fn finish(
        &mut self,
        store: &mut GrantStore,
        plugin_id: &str,
        request_id: u64,
        accepted: bool,
        now_ms: i64,
    ) -> Result<(bool, Option<PendingPrompt>), String> {
        let mut matched = false;
        let mut was_cancelled = false;
        if self
            .active
            .as_ref()
            .is_some_and(|item| item.plugin_id == plugin_id && item.request_id == request_id)
        {
            matched = true;
            was_cancelled = self.active.as_ref().is_some_and(|item| item.cancelled);
            self.active = None;
        } else {
            let before = self.queue.len();
            self.queue
                .retain(|item| !(item.plugin_id == plugin_id && item.request_id == request_id));
            if self.queue.len() < before {
                matched = true;
            }
        }
        if !matched {
            return Ok((false, None));
        }
        let effective_granted = if was_cancelled {
            false
        } else if accepted {
            store.set(plugin_id, true, now_ms)?;
            true
        } else {
            store.record_denial(plugin_id, now_ms)?;
            false
        };
        Ok((effective_granted, self.take_next_for_show(now_ms)))
    }

    pub fn expire_stale_active(&mut self, now_ms: i64) -> Option<(PendingPrompt, Option<PendingPrompt>)> {
        let is_expired = self
            .active
            .as_ref()
            .is_some_and(|item| now_ms.saturating_sub(item.started_at_ms) >= ACTIVE_PROMPT_TIMEOUT_MS);
        if !is_expired {
            return None;
        }
        let expired = self.active.take()?;
        let next = self.take_next_for_show(now_ms);
        Some((expired, next))
    }

    pub fn expire_active_if_matches(
        &mut self,
        request_id: u64,
        now_ms: i64,
    ) -> Option<(PendingPrompt, Option<PendingPrompt>)> {
        let matches = self.active.as_ref().is_some_and(|item| {
            item.request_id == request_id
                && now_ms.saturating_sub(item.started_at_ms) >= ACTIVE_PROMPT_TIMEOUT_MS
        });
        if !matches {
            return None;
        }
        let expired = self.active.take()?;
        let next = self.take_next_for_show(now_ms);
        Some((expired, next))
    }

    pub fn cancel(&mut self, plugin_id: &str, request_id: u64, now_ms: i64) -> Option<PendingPrompt> {
        if self
            .active
            .as_ref()
            .is_some_and(|item| item.plugin_id == plugin_id && item.request_id == request_id)
        {
            self.active = None;
        } else {
            self.queue
                .retain(|item| !(item.plugin_id == plugin_id && item.request_id == request_id));
        }
        self.take_next_for_show(now_ms)
    }

    pub fn clear_plugin(&mut self, plugin_id: &str, _now_ms: i64) -> Option<PendingPrompt> {
        self.queue.retain(|item| item.plugin_id != plugin_id);
        if let Some(active) = self.active.as_mut() {
            if active.plugin_id == plugin_id {
                active.cancelled = true;
            }
        }
        None
    }

    fn take_next_for_show(&mut self, now_ms: i64) -> Option<PendingPrompt> {
        self.prune_stale_queue(now_ms);
        if self.active.is_some() {
            return None;
        }
        let mut next = self.queue.pop_front()?;
        next.started_at_ms = now_ms;
        self.active = Some(next.clone());
        Some(next)
    }
}

pub fn is_desktop_widgets_window(label: &str) -> bool {
    label == "desktop-widgets" || label.starts_with("desktop-widgets-")
}

pub fn authorize_settings_window(label: &str) -> Result<(), String> {
    if label == "main" || label == "settings" || is_desktop_widgets_window(label) {
        return Ok(());
    }
    Err("This window is not allowed to access desktop widgets settings.".to_owned())
}

pub fn authorize_grant_window(label: &str, granting: bool) -> Result<(), String> {
    if label == "settings" {
        return Ok(());
    }
    if !granting && label == "main" {
        return Ok(());
    }
    Err("This window is not allowed to change plugin desktop widget grants.".to_owned())
}

pub fn authorize_read_window(label: &str) -> Result<(), String> {
    if label == "settings" || label == "main" {
        return Ok(());
    }
    Err("This window is not allowed to read plugin desktop widget grants.".to_owned())
}

pub fn read_desktop_widgets_in(home: &Path) -> Result<Option<String>, String> {
    let _writing = settings_file::lock();
    if !home.join(settings_file::FILE_NAME).exists() {
        return Ok(None);
    }
    let keys = settings_file::store::current_keys(home)?.ok_or_else(settings_file::unreadable)?;
    Ok(keys.get(DESKTOP_WIDGETS_KEY).and_then(Value::as_str).map(str::to_owned))
}

pub fn mutate_desktop_widgets_unlocked(
    home: &Path,
    switches: Option<&Switches>,
    before: Option<String>,
    after: String,
    check_cas: bool,
) -> Result<DesktopWidgetsWriteOutcome, String> {
    validate_desktop_widgets_payload(&after).map_err(|error| error.to_string())?;
    write_desktop_widgets_unlocked(home, switches, before, after, check_cas)
}

pub fn write_desktop_widgets_unlocked(
    home: &Path,
    switches: Option<&Switches>,
    before: Option<String>,
    after: String,
    check_cas: bool,
) -> Result<DesktopWidgetsWriteOutcome, String> {
    if home.join(settings_file::FILE_NAME).exists() {
        let keys = settings_file::store::current_keys(home)?.ok_or_else(settings_file::unreadable)?;
        let current = keys.get(DESKTOP_WIDGETS_KEY).and_then(Value::as_str).map(str::to_owned);
        if check_cas && current != before {
            return Ok(DesktopWidgetsWriteOutcome {
                conflict: true,
                current,
                previous: None,
                written: None,
            });
        }
        let previous = current.as_ref().cloned().map(Value::String);
        let changes = [SettingChange {
            key: DESKTOP_WIDGETS_KEY.to_owned(),
            before: current,
            after: Some(after),
            ..SettingChange::default()
        }];
        let Commit { saved, written } = settings_file::store::commit(home, &changes, false, switches)?;
        let committed = saved
            .keys
            .as_ref()
            .and_then(|map| map.get(DESKTOP_WIDGETS_KEY).cloned());
        Ok(DesktopWidgetsWriteOutcome {
            conflict: false,
            current: committed,
            previous,
            written,
        })
    } else {
        if check_cas && before.is_some() {
            return Ok(DesktopWidgetsWriteOutcome {
                conflict: true,
                current: None,
                previous: None,
                written: None,
            });
        }
        let changes = [SettingChange {
            key: DESKTOP_WIDGETS_KEY.to_owned(),
            before: None,
            after: Some(after),
            ..SettingChange::default()
        }];
        let Commit { saved, written } = settings_file::store::commit(home, &changes, true, switches)?;
        let committed = saved
            .keys
            .as_ref()
            .and_then(|map| map.get(DESKTOP_WIDGETS_KEY).cloned());
        Ok(DesktopWidgetsWriteOutcome {
            conflict: false,
            current: committed,
            previous: None,
            written,
        })
    }
}

pub fn remove_plugin_widgets_unlocked(
    home: &Path,
    switches: Option<&Switches>,
    plugin_id: &str,
    known_plugins: &BTreeSet<String>,
    owned_widgets: &BTreeMap<String, BTreeSet<String>>,
) -> Result<(usize, DesktopWidgetsWriteOutcome), String> {
    let trimmed = plugin_id.trim();
    if trimmed.is_empty()
        || trimmed == BUILTIN_DESKTOP_WIDGETS_OWNER
        || !home.join(settings_file::FILE_NAME).exists()
    {
        return Ok((
            0,
            DesktopWidgetsWriteOutcome {
                conflict: false,
                current: None,
                previous: None,
                written: None,
            },
        ));
    }
    let keys = settings_file::store::current_keys(home)?.ok_or_else(settings_file::unreadable)?;
    let Some(current_raw) = keys.get(DESKTOP_WIDGETS_KEY).and_then(Value::as_str).map(str::to_owned) else {
        return Ok((
            0,
            DesktopWidgetsWriteOutcome {
                conflict: false,
                current: None,
                previous: None,
                written: None,
            },
        ));
    };
    let Ok(mut parsed) = serde_json::from_str::<Value>(&current_raw) else {
        return Ok((
            0,
            DesktopWidgetsWriteOutcome {
                conflict: false,
                current: Some(current_raw),
                previous: None,
                written: None,
            },
        ));
    };
    let Some(widgets) = parsed.get_mut("widgets").and_then(Value::as_array_mut) else {
        return Ok((
            0,
            DesktopWidgetsWriteOutcome {
                conflict: false,
                current: Some(current_raw),
                previous: None,
                written: None,
            },
        ));
    };
    let mut all_known = known_plugins.clone();
    all_known.insert(trimmed.to_owned());
    let before_len = widgets.len();
    widgets.retain(|entry| owner_plugin_of_widget(entry, &all_known, owned_widgets) != trimmed);
    let removed = before_len.saturating_sub(widgets.len());
    if removed == 0 {
        return Ok((
            0,
            DesktopWidgetsWriteOutcome {
                conflict: false,
                current: Some(current_raw),
                previous: None,
                written: None,
            },
        ));
    }
    let next_raw = serde_json::to_string(&parsed)
        .map_err(|error| format!("Could not encode desktop widgets settings: {error}"))?;
    let outcome = write_desktop_widgets_unlocked(home, switches, Some(current_raw), next_raw, true)?;
    Ok((removed, outcome))
}

#[derive(Default)]
struct LoadedGrants {
    grants: BTreeMap<String, i64>,
    denied: BTreeMap<String, i64>,
    owned_widgets: BTreeMap<String, BTreeSet<String>>,
}

fn read_file(path: &Path) -> LoadedGrants {
    let Ok(raw) = fs::read_to_string(path) else {
        return LoadedGrants::default();
    };
    let Ok(parsed) = serde_json::from_str::<StoredFile>(&raw) else {
        return LoadedGrants::default();
    };
    if parsed.version != GRANTS_VERSION {
        return LoadedGrants::default();
    }
    let grants = parsed
        .grants
        .into_iter()
        .filter(|(id, _)| valid_plugin_id(id))
        .collect();
    let denied = parsed
        .denied
        .into_iter()
        .filter(|(id, _)| valid_plugin_id(id))
        .collect();
    let owned_widgets = parsed
        .owned_widgets
        .into_iter()
        .filter(|(id, _)| valid_plugin_id(id))
        .map(|(id, set)| {
            let clean: BTreeSet<String> = set.into_iter().filter(|w| valid_widget_id(w)).collect();
            (id, clean)
        })
        .filter(|(_, set)| !set.is_empty())
        .collect();
    LoadedGrants {
        grants,
        denied,
        owned_widgets,
    }
}

#[cfg(test)]
#[path = "desktop_widgets_grants_tests.rs"]
mod tests;
