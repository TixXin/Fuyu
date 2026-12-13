use std::{
    collections::HashSet,
    sync::{Condvar, Mutex, OnceLock, PoisonError},
    time::Duration,
};

use serde_json::json;
use tauri::AppHandle;

pub(crate) use fuyu_kernel::system::update::prefs::{
    opens_on_body_click, reminder_action_label, UPDATE_CHANNEL_KEY, UPDATE_PREFERENCES_KEY,
};
use fuyu_kernel::system::update::{
    prefs::{
        decide_reminder_action, next_update_check_at, read_prefs_and_channel, should_auto_download, should_auto_install,
        should_notify_update, update_reminder, AutoUpdateMode, IdleInstallCheck, ReminderEffect,
    },
    runtime::Stage,
};

use crate::kernel::{self, outlet, reminders::ReminderAction};

use super::{fullscreen, network_cost, update_backup, update_channel, update_runtime::updater_state, updater};

const IDLE_CHECK_INTERVAL: Duration = Duration::from_secs(30);
const MAX_WAIT: Duration = Duration::from_secs(60);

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
