use std::{
    collections::{BTreeMap, VecDeque},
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

pub const GRANTS_FILE_NAME: &str = "desktop-widgets-plugin-grants.json";
pub const GRANTS_CHANGED_EVENT: &str = "desktop-widgets-plugin-grants-changed";
pub const SETTINGS_CHANGED_WINDOW_EVENT: &str = "desktop-widgets-settings-changed";
pub const GRANT_DECISION_HOST_EVENT: &str = "desktopWidgets.grantDecision";
pub const DENY_COOLDOWN_MS: i64 = 5 * 60 * 1000;
pub const PROMPT_PENDING_TTL_MS: i64 = 2 * 60 * 1000;
pub const MAX_PENDING_PROMPTS: usize = 16;
pub const MAX_LAYOUT_BYTES: usize = 256 * 1024;
pub const MAX_WIDGET_CONFIG_BYTES: usize = 16 * 1024;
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

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PayloadSizeError {
    LayoutTooLarge { bytes: usize, limit: usize },
    ConfigTooLarge { widget_id: String, bytes: usize, limit: usize },
}

impl std::fmt::Display for PayloadSizeError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::LayoutTooLarge { bytes, limit } => {
                write!(f, "Desktop widgets layout is {bytes} bytes, exceeding the {limit}-byte limit.")
            }
            Self::ConfigTooLarge { widget_id, bytes, limit } => {
                write!(f, "Desktop widget \"{widget_id}\" config is {bytes} bytes, exceeding the {limit}-byte limit.")
            }
        }
    }
}

#[derive(Debug, Default, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
struct StoredFile {
    version: u32,
    #[serde(default)]
    grants: BTreeMap<String, i64>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    denied: BTreeMap<String, i64>,
}

pub struct GrantStore {
    path: PathBuf,
    grants: BTreeMap<String, i64>,
    denied: BTreeMap<String, i64>,
}

impl GrantStore {
    pub fn load(path: PathBuf) -> Self {
        let (grants, denied) = read_file(&path);
        Self { path, grants, denied }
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
            self.denied.remove(trimmed);
        }
        self.save()?;
        Ok(self.grants.get(trimmed).map(|updated_at| PluginDesktopWidgetGrant {
            plugin_id: trimmed.to_owned(),
            updated_at: *updated_at,
        }))
    }

    pub fn clear(&mut self, plugin_id: &str) -> Result<bool, String> {
        let trimmed = plugin_id.trim();
        let removed_grant = self.grants.remove(trimmed).is_some();
        let removed_denial = self.denied.remove(trimmed).is_some();
        if !removed_grant && !removed_denial {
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
    pub plugin_name: String,
    pub request_id: u64,
    pub started_at_ms: i64,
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

    fn prune_stale(&mut self, now_ms: i64) {
        if self
            .active
            .as_ref()
            .is_some_and(|item| now_ms.saturating_sub(item.started_at_ms) >= PROMPT_PENDING_TTL_MS)
        {
            self.active = None;
        }
        self.queue
            .retain(|item| now_ms.saturating_sub(item.started_at_ms) < PROMPT_PENDING_TTL_MS);
    }

    fn has_pending(&self, plugin_id: &str) -> bool {
        self.active.as_ref().is_some_and(|item| item.plugin_id == plugin_id)
            || self.queue.iter().any(|item| item.plugin_id == plugin_id)
    }

    pub fn begin(
        &mut self,
        store: &GrantStore,
        plugin_id: &str,
        plugin_name: String,
        allow_prompt: bool,
        now_ms: i64,
        cooldown_ms: i64,
    ) -> BeginPromptOutcome {
        self.prune_stale(now_ms);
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
        let prompt = PendingPrompt {
            plugin_id: plugin_id.to_owned(),
            plugin_name,
            request_id: self.next_request_id,
            started_at_ms: now_ms,
        };
        if self.active.is_none() {
            self.active = Some(prompt.clone());
            BeginPromptOutcome::ShowNow(prompt)
        } else {
            let request_id = prompt.request_id;
            self.queue.push_back(prompt);
            BeginPromptOutcome::Queued { request_id }
        }
    }

    pub fn finish(
        &mut self,
        store: &mut GrantStore,
        plugin_id: &str,
        request_id: u64,
        accepted: bool,
        now_ms: i64,
    ) -> Result<Option<PendingPrompt>, String> {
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
        if accepted {
            store.set(plugin_id, true, now_ms)?;
        } else {
            store.record_denial(plugin_id, now_ms)?;
        }
        Ok(self.take_next_for_show(now_ms))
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

    pub fn clear_plugin(&mut self, plugin_id: &str, now_ms: i64) -> Option<PendingPrompt> {
        self.queue.retain(|item| item.plugin_id != plugin_id);
        if self.active.as_ref().is_some_and(|item| item.plugin_id == plugin_id) {
            self.active = None;
        }
        self.take_next_for_show(now_ms)
    }

    fn take_next_for_show(&mut self, now_ms: i64) -> Option<PendingPrompt> {
        self.prune_stale(now_ms);
        if self.active.is_some() {
            return None;
        }
        let next = self.queue.pop_front()?;
        self.active = Some(next.clone());
        Some(next)
    }
}

pub fn validate_desktop_widgets_payload(raw: &str) -> Result<(), PayloadSizeError> {
    if raw.len() > MAX_LAYOUT_BYTES {
        return Err(PayloadSizeError::LayoutTooLarge {
            bytes: raw.len(),
            limit: MAX_LAYOUT_BYTES,
        });
    }
    let Ok(Value::Object(root)) = serde_json::from_str::<Value>(raw) else {
        return Ok(());
    };
    let Some(Value::Array(widgets)) = root.get("widgets") else {
        return Ok(());
    };
    for entry in widgets {
        let Some(obj) = entry.as_object() else { continue };
        let Some(config) = obj.get("config") else { continue };
        if let Ok(encoded) = serde_json::to_string(config) {
            if encoded.len() > MAX_WIDGET_CONFIG_BYTES {
                let widget_id = obj
                    .get("id")
                    .and_then(Value::as_str)
                    .unwrap_or("unknown")
                    .to_owned();
                return Err(PayloadSizeError::ConfigTooLarge {
                    widget_id,
                    bytes: encoded.len(),
                    limit: MAX_WIDGET_CONFIG_BYTES,
                });
            }
        }
    }
    Ok(())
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

pub fn confirm_add_text(locale: &str, name: &str) -> (String, String, String, String) {
    if locale.starts_with("zh") {
        (
            "放到桌面".to_owned(),
            format!(
                "插件「{name}」想在桌面画布上放一张组件卡片。\n\n允许后，该插件最多可以放置自己的 8 张卡片（不会挤动已有卡片），以后可在设置的插件详情里撤销。"
            ),
            "允许".to_owned(),
            "拒绝".to_owned(),
        )
    } else {
        (
            "Place on Desktop".to_owned(),
            format!(
                "The plugin \u{201c}{name}\u{201d} wants to place a widget card on your desktop canvas.\n\nIf you allow this, the plugin can place up to 8 of its own cards without moving existing ones. You can revoke this later in Settings > Plugins."
            ),
            "Allow".to_owned(),
            "Deny".to_owned(),
        )
    }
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
) -> Result<(usize, DesktopWidgetsWriteOutcome), String> {
    let trimmed = plugin_id.trim();
    if trimmed.is_empty() || !home.join(settings_file::FILE_NAME).exists() {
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
    let before_len = widgets.len();
    widgets.retain(|entry| !widget_belongs_to_plugin(entry, trimmed));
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
    let outcome = mutate_desktop_widgets_unlocked(home, switches, Some(current_raw), next_raw, true)?;
    Ok((removed, outcome))
}

fn widget_belongs_to_plugin(entry: &Value, plugin_id: &str) -> bool {
    let Some(obj) = entry.as_object() else {
        return false;
    };
    if let Some(owner) = obj.get("pluginId").and_then(Value::as_str).map(str::trim) {
        if !owner.is_empty() {
            return owner == plugin_id;
        }
    }
    let widget_id = obj
        .get("widgetId")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .or_else(|| obj.get("id").and_then(Value::as_str).map(str::trim));
    widget_id == Some(plugin_id)
}

fn read_file(path: &PathBuf) -> (BTreeMap<String, i64>, BTreeMap<String, i64>) {
    let Ok(raw) = fs::read_to_string(path) else {
        return (BTreeMap::new(), BTreeMap::new());
    };
    let Ok(parsed) = serde_json::from_str::<StoredFile>(&raw) else {
        return (BTreeMap::new(), BTreeMap::new());
    };
    if parsed.version != GRANTS_VERSION {
        return (BTreeMap::new(), BTreeMap::new());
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
    (grants, denied)
}

#[cfg(test)]
#[path = "desktop_widgets_grants_tests.rs"]
mod tests;
