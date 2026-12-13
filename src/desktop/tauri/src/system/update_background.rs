use std::{
    collections::HashSet,
    sync::{Condvar, Mutex, OnceLock, PoisonError},
    time::Duration,
};

use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use tauri::AppHandle;

use crate::kernel::{
    self, outlet,
    reminders::{Reminder, ReminderAction, ReminderIcon},
    settings::{Settings, Stored},
    Locale,
};

use super::{
    fullscreen, network_cost, update_backup, update_channel,
    update_runtime::{updater_state, OperationKind, Stage, UpdateSnapshot},
    updater,
};

pub(crate) const UPDATE_PREFERENCES_KEY: &str = "fuyu-update-preferences";
pub(crate) const UPDATE_CHANNEL_KEY: &str = "fuyu-update-channel";

pub(crate) const STARTUP_DELAY_MS: i64 = 20_000;
pub(crate) const AUTOSTART_DELAY_MS: i64 = 5 * 60_000;
pub(crate) const RETRY_DELAYS_MS: [i64; 3] = [60_000, 5 * 60_000, 15 * 60_000];
pub(crate) const IDLE_INSTALL_SECONDS: u32 = 10 * 60;
const IDLE_CHECK_INTERVAL: Duration = Duration::from_secs(30);
const MAX_WAIT: Duration = Duration::from_secs(60);

const REMINDER_PREFIX: &str = "update:";
const REMINDER_SOURCE: &str = "updater";

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub(crate) enum UpdateReminderMode {
    Badge,
    Notification,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub(crate) enum AutoUpdateMode {
    Off,
    Download,
    Install,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum UpdateChannel {
    Stable,
    Beta,
}

impl UpdateChannel {
    pub(crate) fn as_str(self) -> &'static str {
        match self {
            Self::Stable => "stable",
            Self::Beta => "beta",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct UpdatePrefs {
    pub(crate) auto_check: bool,
    pub(crate) check_interval_hours: u32,
    pub(crate) reminder_mode: UpdateReminderMode,
    pub(crate) auto_update: AutoUpdateMode,
    pub(crate) notification_unavailable: bool,
    pub(crate) last_notified_key: Option<String>,
    pub(crate) skipped_version: Option<String>,
    pub(crate) last_checked_at: Option<i64>,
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

pub(crate) fn is_prerelease(version: &str) -> bool {
    let Some((core, _)) = version.split_once('-') else {
        return false;
    };
    let mut parts = core.split('.');
    let valid_part = |part: Option<&str>| part.is_some_and(|p| !p.is_empty() && p.bytes().all(|b| b.is_ascii_digit()));
    valid_part(parts.next()) && valid_part(parts.next()) && valid_part(parts.next()) && parts.next().is_none()
}

pub(crate) fn normalize_update_channel(stored: Option<&str>, current_version: &str) -> UpdateChannel {
    match stored {
        Some("stable") => UpdateChannel::Stable,
        Some("beta") => UpdateChannel::Beta,
        _ if is_prerelease(current_version) => UpdateChannel::Beta,
        _ => UpdateChannel::Stable,
    }
}

pub(crate) fn normalize_check_interval(hours: u32) -> u32 {
    match hours {
        1 | 6 | 12 | 24 => hours,
        _ => 1,
    }
}

pub(crate) fn parse_update_prefs(raw: Option<&str>, now_ms: i64) -> UpdatePrefs {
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

pub(crate) fn next_update_check_at(prefs: &UpdatePrefs, snapshot: &UpdateSnapshot, now_ms: i64) -> Option<i64> {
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

pub(crate) fn reminder_version<'a>(snapshot: &'a UpdateSnapshot, prefs: &UpdatePrefs) -> Option<&'a str> {
    if snapshot.operation == OperationKind::Rollback
        || snapshot.next_version.is_empty()
        || prefs.skipped_version.as_deref() == Some(snapshot.next_version.as_str())
        || matches!(snapshot.stage, Stage::Downloading | Stage::Installing | Stage::Done)
    {
        return None;
    }
    Some(snapshot.next_version.as_str())
}

pub(crate) fn should_notify_update(
    prefs: &UpdatePrefs,
    snapshot: &UpdateSnapshot,
    channel: UpdateChannel,
) -> Option<(String, String)> {
    if !prefs.auto_check || prefs.reminder_mode != UpdateReminderMode::Notification {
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

pub(crate) fn should_auto_download(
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
pub(crate) struct IdleInstallCheck<'a> {
    pub(crate) portable: bool,
    pub(crate) backup_failed: Option<&'a str>,
    pub(crate) island_open: bool,
    pub(crate) island_expanded: bool,
    pub(crate) agents_busy: bool,
    pub(crate) session_locked: bool,
    pub(crate) idle_seconds: Option<u32>,
    pub(crate) fullscreen_active: bool,
}

pub(crate) fn should_auto_install(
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

pub(crate) fn is_update_reminder(id: &str) -> bool {
    id.starts_with(REMINDER_PREFIX)
}

pub(crate) fn reminder_id(key: &str) -> String {
    format!("{REMINDER_PREFIX}{key}")
}

pub(crate) fn update_reminder(key: &str, version: &str, locale: Locale) -> Reminder {
    let (title, detail) = match locale {
        Locale::Chinese => ("发现新版本".to_owned(), format!("浮屿 v{version} 已发布，点击查看更新。")),
        Locale::English => ("Update available".to_owned(), format!("Fuyu v{version} is available. Click to open Updates.")),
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

pub(crate) fn reminder_action_label(id: &str, locale: Locale) -> Option<&'static str> {
    is_update_reminder(id).then_some(match locale {
        Locale::Chinese => "查看更新",
        Locale::English => "Open Updates",
    })
}

pub(crate) fn opens_on_body_click(id: &str) -> bool {
    is_update_reminder(id)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum ReminderEffect {
    OpenUpdates,
    None,
}

pub(crate) fn decide_reminder_action(id: &str, action: ReminderAction) -> ReminderEffect {
    if is_update_reminder(id) && action == ReminderAction::Complete {
        ReminderEffect::OpenUpdates
    } else {
        ReminderEffect::None
    }
}

pub(crate) fn handle_reminder_action(app: &AppHandle, id: &str, action: ReminderAction) {
    if decide_reminder_action(id, action) == ReminderEffect::OpenUpdates {
        if let Err(error) = crate::settings_window::open_section(app, "updates") {
            eprintln!("could not open the update page from its reminder: {error}");
        }
    }
}

static WAKE_LOCK: OnceLock<(Mutex<bool>, Condvar)> = OnceLock::new();
static STARTED: OnceLock<()> = OnceLock::new();

fn wake_signal() -> &'static (Mutex<bool>, Condvar) {
    WAKE_LOCK.get_or_init(|| (Mutex::new(false), Condvar::new()))
}

pub(crate) fn wake() {
    let (lock, condvar) = wake_signal();
    let mut signaled = lock.lock().unwrap_or_else(PoisonError::into_inner);
    *signaled = true;
    condvar.notify_one();
}

pub(crate) fn settings_changed(keys: &std::collections::BTreeSet<&'static str>) {
    if keys.contains(UPDATE_PREFERENCES_KEY) || keys.contains(UPDATE_CHANNEL_KEY) {
        wake();
    }
}

fn wait_for(duration: Duration) {
    let (lock, condvar) = wake_signal();
    let mut signaled = lock.lock().unwrap_or_else(PoisonError::into_inner);
    if !*signaled {
        let (guard, _) = condvar
            .wait_timeout_while(signaled, duration, |flag| !*flag)
            .unwrap_or_else(PoisonError::into_inner);
        signaled = guard;
    }
    *signaled = false;
}

fn read_prefs_and_channel(settings: &Settings, current_version: &str, now_ms: i64) -> (UpdatePrefs, UpdateChannel) {
    let prefs = parse_update_prefs(settings.text(UPDATE_PREFERENCES_KEY), now_ms);
    let channel = normalize_update_channel(settings.text(UPDATE_CHANNEL_KEY), current_version);
    (prefs, channel)
}

fn record_checked_at(app: &AppHandle, checked_at: i64) {
    let _ = crate::settings_file::patch_json_key(app, UPDATE_PREFERENCES_KEY, |object| {
        object.insert("lastCheckedAt".into(), json!(checked_at));
    });
}

fn record_notified_key(app: &AppHandle, key: &str) {
    let _ = crate::settings_file::patch_json_key(app, UPDATE_PREFERENCES_KEY, |object| {
        object.insert("lastNotifiedKey".into(), json!(key));
        object.insert("notificationUnavailable".into(), json!(false));
    });
}

async fn agents_are_busy(app: &AppHandle) -> bool {
    if crate::agent_approval::has_pending() {
        return true;
    }
    match crate::agent_status::get_agent_status(app.clone()).await {
        Ok(snapshot) => snapshot.any_busy(),
        Err(_) => false,
    }
}

fn run_loop(app: AppHandle) {
    let current_version = app.package_info().version.to_string();
    let mut download_tried: HashSet<String> = HashSet::new();
    let mut backup_failed: Option<String> = None;

    loop {
        if !updater::updater_configured(app.clone()) {
            wait_for(MAX_WAIT);
            continue;
        }
        let now_ms = chrono::Utc::now().timestamp_millis();
        let settings = kernel::settings();
        let (mut prefs, channel) = read_prefs_and_channel(&settings, &current_version, now_ms);
        let mut snapshot = updater_state();
        let portable = crate::home_dir::source() == crate::home_dir::Source::Portable;

        if let Some(deadline) = next_update_check_at(&prefs, &snapshot, now_ms) {
            if deadline <= now_ms {
                let checked = tauri::async_runtime::block_on(update_channel::check_channel(&app, channel.as_str())).is_ok();
                snapshot = updater_state();
                if let Some(at) = snapshot.last_checked_at {
                    record_checked_at(&app, at);
                    prefs.last_checked_at = Some(at);
                }
                if checked {
                    let fresh = kernel::settings();
                    let (latest_prefs, latest_channel) = read_prefs_and_channel(&fresh, &current_version, chrono::Utc::now().timestamp_millis());
                    if let Some((version, key)) = should_notify_update(&latest_prefs, &snapshot, latest_channel) {
                        outlet::push(update_reminder(&key, &version, kernel::locale()));
                        record_notified_key(&app, &key);
                    }
                }
            }
        }

        let fresh_settings = kernel::settings();
        let (prefs, channel) = read_prefs_and_channel(&fresh_settings, &current_version, chrono::Utc::now().timestamp_millis());
        snapshot = updater_state();

        if let Some((version, target_channel)) = should_auto_download(
            &prefs,
            &snapshot,
            channel,
            portable,
            network_cost::metered_now(),
            &download_tried,
        ) {
            download_tried.insert(format!("{target_channel}:{version}"));
            let _ = tauri::async_runtime::block_on(update_channel::download_version(&app, &version, &target_channel));
            snapshot = updater_state();
        }

        let can_check_idle = snapshot.stage == Stage::Ready && prefs.auto_update == AutoUpdateMode::Install;
        if can_check_idle {
            let check = IdleInstallCheck {
                portable,
                backup_failed: backup_failed.as_deref(),
                island_open: kernel::shell::island_open(),
                island_expanded: crate::island::is_expanded(),
                agents_busy: tauri::async_runtime::block_on(agents_are_busy(&app)),
                session_locked: crate::phone_push::is_session_locked(),
                idle_seconds: crate::phone_push::get_user_idle_seconds(),
                fullscreen_active: fullscreen::get_foreground_fullscreen().active(),
            };
            if let Some((version, target_channel)) = should_auto_install(&prefs, &snapshot, channel, check) {
                match update_backup::create_from_settings_file(&app, &version) {
                    Ok(_) => {
                        backup_failed = None;
                        if let Err(error) = tauri::async_runtime::block_on(update_channel::install_ready(&app, &version, &target_channel)) {
                            eprintln!("[updater] background install failed: {error}");
                        }
                    }
                    Err(error) => {
                        eprintln!("[updater] backup before background install failed: {error}");
                        backup_failed = Some(version);
                    }
                }
            }
        }

        let now_after = chrono::Utc::now().timestamp_millis();
        let check_wait = next_update_check_at(&prefs, &updater_state(), now_after)
            .map(|deadline| Duration::from_millis((deadline - now_after).clamp(1_000, MAX_WAIT.as_millis() as i64) as u64))
            .unwrap_or(MAX_WAIT);
        let sleep_for = if updater_state().stage == Stage::Ready && prefs.auto_update == AutoUpdateMode::Install {
            check_wait.min(IDLE_CHECK_INTERVAL)
        } else {
            check_wait
        };
        wait_for(sleep_for);
    }
}

pub(crate) fn init(app: &AppHandle) {
    if STARTED.set(()).is_err() {
        return;
    }
    let app = app.clone();
    let spawned = std::thread::Builder::new().name("fuyu-update-bg".into()).spawn(move || run_loop(app));
    if let Err(error) = spawned {
        eprintln!("[updater] background update thread could not start: {error}");
    }
}

#[cfg(test)]
#[path = "update_background_tests.rs"]
mod tests;
