use std::collections::HashMap;

use serde::Serialize;

use super::specs::ImSourceSpec;
use super::unread::UnreadBadge;
use crate::integration_health::redact_sensitive_text;
use crate::integration_health::{
    classify_error_code, HealthTracker, IntegrationHealth, IntegrationHealthStatus,
};
use crate::toast_notifications::{ToastItem, ToastPoll};
use fuyu_base::user_error::UserError;

pub const MAX_ITEMS: usize = 20;
pub const FLASH_TOAST_WINDOW_MS: i64 = 2_000;
const HEALTH_SAMPLE_INTERVAL_MS: i64 = 60_000;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum ImNotificationKind {
    Toast,
    Flash,
    Badge,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ImNotificationItem {
    pub id: String,
    pub kind: ImNotificationKind,
    pub title: String,
    pub body: String,
    pub created_at: i64,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub unread: Option<u32>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum ImSourceStatus {
    Disabled,
    Waiting,
    Listening,
    PermissionDenied,
    PermissionRequired,
    Error,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ImSourceSnapshot {
    pub source: &'static str,
    pub revision: u64,
    pub enabled: bool,
    pub installed: bool,
    pub status: ImSourceStatus,
    pub items: Vec<ImNotificationItem>,
    pub error: Option<String>,
    pub health: IntegrationHealth,
}

impl ImSourceSnapshot {
    pub fn new(source: &'static str) -> Self {
        Self {
            source,
            revision: 0,
            enabled: false,
            installed: false,
            status: ImSourceStatus::Disabled,
            items: Vec::new(),
            error: None,
            health: IntegrationHealth::default(),
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct StateChange {
    pub changed: bool,
    pub newest_id: Option<String>,
    pub replaced_id: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum BadgeReading {
    NotAllowed,
    NotInDock,
    Label(Option<String>),
}

pub struct SourceState {
    pub spec: &'static ImSourceSpec,
    pub snapshot: ImSourceSnapshot,
    pub generation: u64,
    pub auto_clear: bool,
    toast_baseline: Option<HashMap<String, ImNotificationItem>>,
    last_toast_at: Option<i64>,
    last_flash_at: Option<i64>,
    flash_pending: bool,
    unread: UnreadBadge,
    pub last_packaged_aumid: Option<String>,
    health: HealthTracker,
    last_failure_recorded_at: Option<i64>,
}

impl SourceState {
    pub fn new(spec: &'static ImSourceSpec) -> Self {
        Self {
            spec,
            snapshot: ImSourceSnapshot::new(spec.id),
            generation: 0,
            auto_clear: false,
            toast_baseline: None,
            last_toast_at: None,
            last_flash_at: None,
            flash_pending: false,
            unread: UnreadBadge::default(),
            last_packaged_aumid: None,
            health: HealthTracker::new(),
            last_failure_recorded_at: None,
        }
    }

    fn record_healthy(&mut self, now_ms: i64) {
        self.last_failure_recorded_at = None;
        let current = self.health.snapshot();
        let should_update = current.status != IntegrationHealthStatus::Ok
            || current
                .last_success_at
                .is_none_or(|prev| now_ms.saturating_sub(prev) >= HEALTH_SAMPLE_INTERVAL_MS);
        if should_update {
            self.health.record_success(now_ms);
            self.snapshot.health = self.health.snapshot();
        }
    }

    fn record_problem(&mut self, now_ms: i64, error: &UserError) {
        let code = error.code();
        let status = classify_error_code(code);
        let current = self.health.snapshot();
        let status_changed = current.status != status || current.error_code.as_deref() != Some(code);
        let interval_elapsed = self
            .last_failure_recorded_at
            .is_none_or(|prev| now_ms.saturating_sub(prev) >= HEALTH_SAMPLE_INTERVAL_MS);
        if status_changed || interval_elapsed {
            self.last_failure_recorded_at = Some(now_ms);
            self.health.record_failure(now_ms, status, code);
            self.snapshot.health = self.health.snapshot();
        }
    }

    pub fn prepare_retry(&mut self) -> bool {
        self.last_failure_recorded_at = None;
        if !self.snapshot.enabled {
            return false;
        }
        let mut changed = false;
        if self.snapshot.status == ImSourceStatus::Error {
            self.snapshot.status = ImSourceStatus::Waiting;
            changed = true;
        }
        if self.snapshot.error.take().is_some() {
            changed = true;
        }
        if changed {
            self.snapshot.revision += 1;
        }
        changed
    }

    pub fn set_enabled(&mut self, enabled: bool) -> StateChange {
        if self.snapshot.enabled == enabled {
            return StateChange::default();
        }
        self.generation += 1;
        {
            self.toast_baseline = None;
        }
        self.last_toast_at = None;
        self.last_flash_at = None;
        self.flash_pending = false;
        self.unread = UnreadBadge::default();
        self.last_failure_recorded_at = None;
        self.health.reset_failures();
        self.snapshot.enabled = enabled;
        self.snapshot.status = if enabled {
            ImSourceStatus::Waiting
        } else {
            ImSourceStatus::Disabled
        };
        self.snapshot.items.clear();
        self.snapshot.error = None;
        self.snapshot.health = self.health.snapshot();
        self.snapshot.revision += 1;
        StateChange {
            changed: true,
            newest_id: None,
            replaced_id: None,
        }
    }

    pub fn set_installed(&mut self, installed: bool) -> bool {
        if self.snapshot.installed == installed {
            return false;
        }
        self.snapshot.installed = installed;
        self.snapshot.revision += 1;
        true
    }

    pub fn clear(&mut self) -> bool {
        self.flash_pending = false;
        if self.snapshot.items.is_empty() {
            return false;
        }
        self.snapshot.items.clear();
        self.snapshot.revision += 1;
        true
    }

    pub fn apply_foreground(&mut self, at_ms: i64) -> StateChange {
        if !self.snapshot.enabled {
            return StateChange::default();
        }
        self.flash_pending = false;
        if !self.auto_clear {
            return StateChange::default();
        }
        let before = self.snapshot.items.len();
        self.snapshot.items.retain(|item| item.created_at > at_ms);
        if self.snapshot.items.len() == before {
            return StateChange::default();
        }
        self.snapshot.revision += 1;
        StateChange {
            changed: true,
            newest_id: None,
            replaced_id: None,
        }
    }

    pub fn apply_toast_poll(&mut self, poll: ToastPoll, now_ms: i64) -> StateChange {
        if !self.snapshot.enabled {
            return StateChange::default();
        }
        let before = self.snapshot.clone();
        let mut newest_id = None;
        let mut replaced_id = None;
        match poll {
            ToastPoll::Listening(raw_items) => {
                for raw in &raw_items {
                    if raw.app.aumid.contains('!') {
                        self.last_packaged_aumid = Some(raw.app.aumid.clone());
                    }
                }
                let mut current: Vec<ImNotificationItem> = raw_items
                    .into_iter()
                    .map(|item| from_toast_item(self.spec, item))
                    .collect();
                current.sort_by(|a, b| a.created_at.cmp(&b.created_at).then_with(|| a.id.cmp(&b.id)));
                self.snapshot.status = ImSourceStatus::Listening;
                self.snapshot.error = None;
                self.record_healthy(now_ms);
                if let Some(previous) = &self.toast_baseline {
                    for item in &current {
                        if previous.get(&item.id) != Some(item) {
                            self.last_toast_at = Some(now_ms.max(item.created_at));
                            if let Some(flash_pos) = self.snapshot.items.iter().position(|existing| {
                                existing.kind == ImNotificationKind::Flash
                                    && within_window(existing.created_at, now_ms, item.created_at)
                            }) {
                                if replaced_id.is_none() {
                                    replaced_id = Some(self.snapshot.items[flash_pos].id.clone());
                                }
                                self.snapshot.items.retain(|existing| {
                                    !(existing.kind == ImNotificationKind::Flash
                                        && within_window(existing.created_at, now_ms, item.created_at))
                                });
                                self.flash_pending = false;
                            }
                            self.snapshot.items.retain(|existing| existing.id != item.id);
                            self.snapshot.items.insert(0, item.clone());
                            self.snapshot.items.truncate(MAX_ITEMS);
                            newest_id = Some(item.id.clone());
                        }
                    }
                }
                self.toast_baseline = Some(
                    current
                        .into_iter()
                        .map(|item| (item.id.clone(), item))
                        .collect(),
                );
            }
            ToastPoll::PermissionDenied => {
                self.toast_baseline = None;
                self.snapshot.status = ImSourceStatus::PermissionDenied;
                self.snapshot.error = None;
                let error = UserError::new(
                    "im.permissionDenied",
                    "Notification access was denied; allow it in system settings.",
                );
                self.record_problem(now_ms, &error);
            }
            ToastPoll::PermissionRequired => {
                self.toast_baseline = None;
                self.snapshot.status = ImSourceStatus::PermissionRequired;
                self.snapshot.error = None;
                let error = UserError::new(
                    "im.permissionRequired",
                    "Notification access has not been granted yet; grant access first.",
                );
                self.record_problem(now_ms, &error);
            }
            ToastPoll::Error(error) => {
                self.snapshot.status = ImSourceStatus::Error;
                self.snapshot.error = Some(redact_sensitive_text(&error, &[]));
                let user_error = UserError::new(
                    "im.pollFailed",
                    "Could not read message notifications; retry or check the system notification service.",
                );
                self.record_problem(now_ms, &user_error);
            }
        }
        if self.snapshot == before && newest_id.is_none() {
            return StateChange::default();
        }
        self.snapshot.revision += 1;
        StateChange {
            changed: true,
            newest_id,
            replaced_id,
        }
    }

    pub fn apply_flash(&mut self, now_ms: i64) -> StateChange {
        if !self.snapshot.enabled {
            return StateChange::default();
        }
        if self
            .last_toast_at
            .is_some_and(|at| (now_ms - at).abs() <= FLASH_TOAST_WINDOW_MS)
        {
            return StateChange::default();
        }
        if self
            .last_flash_at
            .is_some_and(|at| (now_ms - at).abs() <= FLASH_TOAST_WINDOW_MS)
        {
            return StateChange::default();
        }
        if self.flash_pending
            && self
                .snapshot
                .items
                .iter()
                .any(|item| item.kind == ImNotificationKind::Flash)
        {
            return StateChange::default();
        }
        self.last_flash_at = Some(now_ms);
        self.flash_pending = true;
        self.snapshot
            .items
            .retain(|item| item.kind != ImNotificationKind::Flash);
        if self.snapshot.status == ImSourceStatus::Waiting {
            self.snapshot.status = ImSourceStatus::Listening;
        }
        self.record_healthy(now_ms);
        let id = format!("{}:flash:{now_ms}", self.spec.id);
        self.snapshot.items.insert(
            0,
            ImNotificationItem {
                id: id.clone(),
                kind: ImNotificationKind::Flash,
                title: self.spec.display_name.into(),
                body: String::new(),
                created_at: now_ms,
                unread: None,
            },
        );
        self.snapshot.items.truncate(MAX_ITEMS);
        self.snapshot.revision += 1;
        StateChange {
            changed: true,
            newest_id: Some(id),
            replaced_id: None,
        }
    }

    pub fn apply_badge(&mut self, reading: BadgeReading, now_ms: i64) -> StateChange {
        if !self.snapshot.enabled {
            return StateChange::default();
        }
        let before = self.snapshot.clone();
        let mut newest_id = None;
        match reading {
            BadgeReading::NotAllowed => {
                self.snapshot.status = ImSourceStatus::PermissionRequired;
                self.snapshot.error = None;
                let error = UserError::new(
                    "im.permissionRequired",
                    "Notification access has not been granted yet; grant access first.",
                );
                self.record_problem(now_ms, &error);
            }
            BadgeReading::NotInDock => {
                self.snapshot.status = ImSourceStatus::Listening;
                self.snapshot.error = None;
                self.unread.out_of_sight();
                self.record_healthy(now_ms);
            }
            BadgeReading::Label(None) => {
                self.snapshot.status = ImSourceStatus::Listening;
                self.snapshot.error = None;
                self.unread.cleared(now_ms);
                self.record_healthy(now_ms);
                if self.auto_clear {
                    self.snapshot.items.retain(|item| item.created_at > now_ms);
                }
            }
            BadgeReading::Label(Some(label)) => {
                let unread = parse_badge_unread(&label);
                self.snapshot.status = ImSourceStatus::Listening;
                self.snapshot.error = None;
                self.record_healthy(now_ms);
                if self.unread.grew_to(unread, now_ms) {
                    let id = format!("{}:badge:{now_ms}", self.spec.id);
                    self.snapshot.items.insert(
                        0,
                        ImNotificationItem {
                            id: id.clone(),
                            kind: ImNotificationKind::Badge,
                            title: self.spec.display_name.into(),
                            body: String::new(),
                            created_at: now_ms,
                            unread: Some(unread),
                        },
                    );
                    self.snapshot.items.truncate(MAX_ITEMS);
                    newest_id = Some(id);
                }
            }
        }
        if self.snapshot == before && newest_id.is_none() {
            return StateChange::default();
        }
        self.snapshot.revision += 1;
        StateChange {
            changed: true,
            newest_id,
            replaced_id: None,
        }
    }
}

fn within_window(flash_at: i64, now_ms: i64, toast_at: i64) -> bool {
    (now_ms - flash_at).abs() <= FLASH_TOAST_WINDOW_MS
        || (toast_at - flash_at).abs() <= FLASH_TOAST_WINDOW_MS
}

fn from_toast_item(spec: &ImSourceSpec, item: ToastItem) -> ImNotificationItem {
    let title = item
        .texts
        .first()
        .filter(|text| !text.trim().is_empty())
        .cloned()
        .unwrap_or_else(|| spec.display_name.into());
    let body = item
        .texts
        .iter()
        .skip(1)
        .cloned()
        .collect::<Vec<_>>()
        .join("\n");
    ImNotificationItem {
        id: format!("{}:toast:{}:{}", spec.id, item.id, item.ticks),
        kind: ImNotificationKind::Toast,
        title: title.chars().take(120).collect(),
        body: body.chars().take(4000).collect(),
        created_at: item.created_at,
        unread: None,
    }
}

pub fn parse_badge_unread(label: &str) -> u32 {
    let digits: String = label.chars().filter(char::is_ascii_digit).collect();
    digits.parse().unwrap_or(1).max(1)
}
