use std::collections::HashSet;

use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::{
    locale::Locale,
    reminders::{Reminder, ReminderAction, ReminderIcon},
    settings::{Settings, Stored},
};

use super::runtime::{OperationKind, Stage, UpdateSnapshot};

pub use crate::settings::{UPDATE_CHANNEL_KEY, UPDATE_PREFERENCES_KEY};

pub const STARTUP_DELAY_MS: i64 = 20_000;
pub const AUTOSTART_DELAY_MS: i64 = 5 * 60_000;
pub const RETRY_DELAYS_MS: [i64; 3] = [60_000, 5 * 60_000, 15 * 60_000];
pub const IDLE_INSTALL_SECONDS: u32 = 10 * 60;
const REMINDER_PREFIX: &str = "update:";
const REMINDER_SOURCE: &str = "updater";

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum UpdateReminderMode {
    Badge,
    Notification,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum AutoUpdateMode {
    Off,
    Download,
    Install,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum UpdateChannel {
    Stable,
    Beta,
}

impl UpdateChannel {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Stable => "stable",
            Self::Beta => "beta",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct UpdatePrefs {
    pub auto_check: bool,
    pub check_interval_hours: u32,
    pub reminder_mode: UpdateReminderMode,
    pub auto_update: AutoUpdateMode,
    pub notification_unavailable: bool,
    pub last_notified_key: Option<String>,
    pub skipped_version: Option<String>,
    pub last_checked_at: Option<i64>,
}

impl Default for UpdatePrefs {
    fn default() -> Self {
        Self {
            auto_check: true,
            check_interval_hours: 1,
            reminder_mode: UpdateReminderMode::Badge,
            auto_update: AutoUpdateMode::Download,
            notification_unavailable: false,
            last_notified_key: None,
            skipped_version: None,
            last_checked_at: None,
        }
    }
}

impl Stored for UpdatePrefs {
    const KEY: &'static str = UPDATE_PREFERENCES_KEY;
}

pub fn is_prerelease(version: &str) -> bool {
    let Some((core, _)) = version.split_once('-') else {
        return false;
    };
    let mut parts = core.split('.');
    let valid_part = |part: Option<&str>| part.is_some_and(|p| !p.is_empty() && p.bytes().all(|b| b.is_ascii_digit()));
    valid_part(parts.next()) && valid_part(parts.next()) && valid_part(parts.next()) && parts.next().is_none()
}

pub fn normalize_update_channel(stored: Option<&str>, current_version: &str) -> UpdateChannel {
    match stored {
        Some("stable") => UpdateChannel::Stable,
        Some("beta") => UpdateChannel::Beta,
        _ if is_prerelease(current_version) => UpdateChannel::Beta,
        _ => UpdateChannel::Stable,
    }
}

pub fn normalize_check_interval(hours: u32) -> u32 {
    match hours {
        1 | 6 | 12 | 24 => hours,
        _ => 1,
    }
}

pub fn parse_update_prefs(raw: Option<&str>, now_ms: i64) -> UpdatePrefs {
    let Some(Value::Object(map)) = raw.and_then(|text| serde_json::from_str::<Value>(text).ok()) else {
        return UpdatePrefs::default();
    };
    let auto_check = map.get("autoCheck").and_then(Value::as_bool).unwrap_or(true);
    let check_interval_hours = map
        .get("checkIntervalHours")
        .and_then(Value::as_u64)
        .and_then(|value| u32::try_from(value).ok())
        .map(normalize_check_interval)
        .unwrap_or(1);
    let reminder_mode = match map.get("reminderMode").and_then(Value::as_str) {
        Some("notification") => UpdateReminderMode::Notification,
        _ => UpdateReminderMode::Badge,
    };
    let auto_update = match map.get("autoUpdate").and_then(Value::as_str) {
        Some("off") => AutoUpdateMode::Off,
        Some("install") => AutoUpdateMode::Install,
        _ => AutoUpdateMode::Download,
    };
    let notification_unavailable = map.get("notificationUnavailable").and_then(Value::as_bool) == Some(true);
    let last_notified_key = map.get("lastNotifiedKey").and_then(Value::as_str).map(str::to_owned);
    let skipped_version = map
        .get("skippedVersion")
        .and_then(Value::as_str)
        .filter(|value| !value.is_empty())
        .map(str::to_owned);
    let last_checked_at = map
        .get("lastCheckedAt")
        .and_then(Value::as_i64)
        .filter(|&value| value >= 0 && value <= now_ms);
    UpdatePrefs {
        auto_check,
        check_interval_hours,
        reminder_mode,
        auto_update,
        notification_unavailable,
        last_notified_key,
        skipped_version,
        last_checked_at,
    }
}

pub fn next_update_check_at(prefs: &UpdatePrefs, snapshot: &UpdateSnapshot, now_ms: i64) -> Option<i64> {
    if !prefs.auto_check
        || snapshot.started_at == 0
        || matches!(snapshot.stage, Stage::Checking | Stage::Downloading | Stage::Installing | Stage::Done)
    {
        return None;
    }
    let interval = i64::from(normalize_check_interval(prefs.check_interval_hours)) * 60 * 60 * 1000;
    if snapshot.check_failures > 0 {
        if let Some(last_attempt) = snapshot.last_attempt_at {
            let retry_delay = RETRY_DELAYS_MS
                .get((snapshot.check_failures - 1) as usize)
                .copied()
                .unwrap_or(interval);
            return Some(if last_attempt > now_ms { now_ms } else { last_attempt + retry_delay.min(interval) });
        }
    }
    let effective_checked = snapshot.last_checked_at.or(prefs.last_checked_at);
    let last_success = effective_checked.filter(|&at| at <= now_ms);
    let startup = if snapshot.started_at > now_ms {
        now_ms
    } else {
        snapshot.started_at + if snapshot.launched_at_startup { AUTOSTART_DELAY_MS } else { STARTUP_DELAY_MS }
    };
    Some(startup.max(last_success.map_or(0, |at| at + interval)))
}

pub fn reminder_version<'a>(snapshot: &'a UpdateSnapshot, prefs: &UpdatePrefs) -> Option<&'a str> {
    if snapshot.operation == OperationKind::Rollback
        || snapshot.next_version.is_empty()
        || prefs.skipped_version.as_deref() == Some(snapshot.next_version.as_str())
        || matches!(snapshot.stage, Stage::Downloading | Stage::Installing | Stage::Done)
    {
        return None;
    }
    Some(snapshot.next_version.as_str())
}

pub fn should_notify_update(
    prefs: &UpdatePrefs,
    snapshot: &UpdateSnapshot,
    channel: UpdateChannel,
    island_open: bool,
) -> Option<(String, String)> {
    if !prefs.auto_check || !matches!(snapshot.stage, Stage::Available | Stage::Ready) {
        return None;
    }
    if prefs.reminder_mode == UpdateReminderMode::Badge && island_open {
        return None;
    }
    let version = reminder_version(snapshot, prefs)?;
    let channel_name = snapshot.channel.as_deref().unwrap_or_else(|| channel.as_str());
    let key = format!("{channel_name}:{version}");
    if prefs.last_notified_key.as_deref() == Some(key.as_str()) {
        return None;
    }
    Some((version.to_owned(), key))
}

pub fn should_auto_download(
    prefs: &UpdatePrefs,
    snapshot: &UpdateSnapshot,
    channel: UpdateChannel,
    portable: bool,
    metered: bool,
    tried: &HashSet<String>,
) -> Option<(String, String)> {
    if portable
        || metered
        || snapshot.operation == OperationKind::Rollback
        || prefs.auto_update == AutoUpdateMode::Off
        || snapshot.stage != Stage::Available
        || snapshot.next_version.is_empty()
        || prefs.skipped_version.as_deref() == Some(snapshot.next_version.as_str())
    {
        return None;
    }
    let channel_name = snapshot.channel.as_deref().unwrap_or_else(|| channel.as_str());
    let key = format!("{channel_name}:{}", snapshot.next_version);
    if tried.contains(&key) {
        return None;
    }
    Some((snapshot.next_version.clone(), channel_name.to_owned()))
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct IdleInstallCheck<'a> {
    pub portable: bool,
    pub backup_failed: Option<&'a str>,
    pub island_open: bool,
    pub island_expanded: bool,
    pub agents_busy: bool,
    pub session_locked: bool,
    pub idle_seconds: Option<u32>,
    pub fullscreen_active: bool,
}

pub fn should_auto_install(
    prefs: &UpdatePrefs,
    snapshot: &UpdateSnapshot,
    channel: UpdateChannel,
    check: IdleInstallCheck<'_>,
) -> Option<(String, String)> {
    if check.portable
        || snapshot.operation == OperationKind::Rollback
        || snapshot.stage != Stage::Ready
        || prefs.auto_update != AutoUpdateMode::Install
        || snapshot.next_version.is_empty()
        || prefs.skipped_version.as_deref() == Some(snapshot.next_version.as_str())
        || check.backup_failed == Some(snapshot.next_version.as_str())
    {
        return None;
    }
    if (check.island_open && check.island_expanded) || check.agents_busy || check.fullscreen_active {
        return None;
    }
    let idle_enough = check.session_locked || check.idle_seconds.is_some_and(|secs| secs >= IDLE_INSTALL_SECONDS);
    if !idle_enough {
        return None;
    }
    let channel_name = snapshot.channel.as_deref().unwrap_or_else(|| channel.as_str());
    Some((snapshot.next_version.clone(), channel_name.to_owned()))
}

pub fn is_update_reminder(id: &str) -> bool {
    id.starts_with(REMINDER_PREFIX)
}

pub fn reminder_id(key: &str) -> String {
    format!("{REMINDER_PREFIX}{key}")
}

pub fn update_reminder(key: &str, version: &str, ready: bool, locale: Locale) -> Reminder {
    let (title, detail) = match (ready, locale) {
        (true, Locale::Chinese) => (
            "新版本已就绪".to_owned(),
            format!("浮屿 v{version} 已下载完成，点击前往更新页安装。"),
        ),
        (true, Locale::English) => (
            "Update ready to install".to_owned(),
            format!("Fuyu v{version} is downloaded and ready. Click to open Updates."),
        ),
        (false, Locale::Chinese) => (
            "发现新版本".to_owned(),
            format!("浮屿 v{version} 已发布，点击查看更新。"),
        ),
        (false, Locale::English) => (
            "Update available".to_owned(),
            format!("Fuyu v{version} is available. Click to open Updates."),
        ),
    };
    Reminder {
        id: reminder_id(key),
        source: REMINDER_SOURCE.to_owned(),
        icon: ReminderIcon::Bell,
        title,
        detail: Some(detail),
        snoozable: true,
        completable: true,
        owner_snoozes: false,
    }
}

pub const PUT_BACK: &str = "put-back";
pub const PUT_BACK_SCREENSHOTS: &str = "put-back-screenshots";

pub fn reminder_action_label(id: &str, locale: Locale) -> Option<&'static str> {
    if id == reminder_id(PUT_BACK_SCREENSHOTS) {
        return Some(match locale {
            Locale::Chinese => "清理旧截图",
            Locale::English => "Clean up screenshots",
        });
    }
    is_update_reminder(id).then_some(match locale {
        Locale::Chinese => "查看更新",
        Locale::English => "Open Updates",
    })
}

pub fn opens_on_body_click(id: &str) -> bool {
    is_update_reminder(id)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ReminderEffect {
    OpenUpdates,
    OpenScreenshotHistory,
    None,
}

pub fn decide_reminder_action(id: &str, action: ReminderAction) -> ReminderEffect {
    if !is_update_reminder(id) || action != ReminderAction::Complete || id == reminder_id(PUT_BACK) {
        ReminderEffect::None
    } else if id == reminder_id(PUT_BACK_SCREENSHOTS) {
        ReminderEffect::OpenScreenshotHistory
    } else {
        ReminderEffect::OpenUpdates
    }
}

pub fn read_prefs_and_channel(settings: &Settings, current_version: &str, now_ms: i64) -> (UpdatePrefs, UpdateChannel) {
    let prefs = parse_update_prefs(settings.text(UPDATE_PREFERENCES_KEY), now_ms);
    let channel = normalize_update_channel(settings.text(UPDATE_CHANNEL_KEY), current_version);
    (prefs, channel)
}

#[cfg(test)]
#[path = "prefs_tests.rs"]
mod tests;
