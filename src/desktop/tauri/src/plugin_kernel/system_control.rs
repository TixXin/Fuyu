use std::sync::{
    atomic::{AtomicBool, Ordering},
    Mutex, OnceLock, PoisonError,
};

use plugin_base::{host_service, ServeError};
use serde::Serialize;
use serde_json::json;
use tauri::{AppHandle, Emitter, Manager, WebviewWindow};

use crate::{
    system::keep_awake::{self, PluginKeepAwakeSnapshot},
    system_levels::{self, outputs::AudioOutputDevice, SystemLevels},
    system_widgets::{
        self,
        memory_apps::{self, MemoryTrimResult, TopMemoryApp},
        SystemStats,
    },
};

use super::system_control_grants::{
    self as grants, GrantStore, PluginSystemGrant, RateBucket, SystemControlAuditEntry,
    SystemControlAuditOutcome, SystemControlScope, WriteCheckError,
};

const HOST_CHANGED_EVENT: &str = "systemControl.changed";
const MAX_WATCH_CONNECTIONS: usize = 8;
const DEFAULT_TOP_LIMIT: usize = 8;

#[derive(Debug, Clone, PartialEq, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub(crate) struct HostSystemGrantStatus {
    pub(super) audio: bool,
    pub(super) display: bool,
    pub(super) power: bool,
    pub(super) apps: bool,
    pub(super) computer: bool,
    pub(super) radio: bool,
    pub(super) input: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub(crate) struct HostSystemGrantClear {
    pub(super) cleared: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub(crate) struct HostSystemWatch {
    pub(super) watching: bool,
}

#[derive(Debug, Clone, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub(crate) struct HostAudioOutputs {
    pub(super) outputs: Vec<AudioOutputDevice>,
}

#[derive(Debug, Clone, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub(crate) struct HostTopMemoryApps {
    pub(super) apps: Vec<TopMemoryApp>,
    pub(super) trim_supported: bool,
    pub(super) reclaimable_count: usize,
    #[cfg_attr(test, ts(type = "number"))]
    pub(super) at: i64,
}

#[derive(Debug, Clone, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub(crate) struct HostSystemSnapshot {
    pub(super) levels: SystemLevels,
    pub(super) audio_outputs: Vec<AudioOutputDevice>,
    pub(super) stats: SystemStats,
    pub(super) keep_awake: PluginKeepAwakeSnapshot,
    #[cfg_attr(test, ts(type = "number"))]
    pub(super) at: i64,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub(crate) struct HostLaunchAppResult {
    pub(super) launched: bool,
}

#[derive(Default)]
struct WatchSlot {
    owner_connection: Option<u64>,
    last_seq: Vec<(u64, u64)>,
}

static APP: OnceLock<AppHandle> = OnceLock::new();
static GRANTS: OnceLock<Mutex<GrantStore>> = OnceLock::new();
static WATCHING: AtomicBool = AtomicBool::new(false);
static WATCH_SLOT: Mutex<WatchSlot> = Mutex::new(WatchSlot {
    owner_connection: None,
    last_seq: Vec::new(),
});

pub(super) fn init(app: &AppHandle) {
    let _ = APP.set(app.clone());
    let path = crate::home_dir::fuyu_home(app.path())
        .map(|home| home.join(grants::GRANTS_FILE_NAME))
        .unwrap_or_else(|_| std::env::temp_dir().join(grants::GRANTS_FILE_NAME));
    let _ = GRANTS.set(Mutex::new(GrantStore::load(path)));
}

fn grants_store() -> &'static Mutex<GrantStore> {
    GRANTS.get_or_init(|| {
        let path = APP
            .get()
            .and_then(|app| crate::home_dir::fuyu_home(app.path()).ok())
            .map(|home| home.join(grants::GRANTS_FILE_NAME))
            .unwrap_or_else(|| std::env::temp_dir().join(grants::GRANTS_FILE_NAME));
        Mutex::new(GrantStore::load(path))
    })
}

fn emit_grants_changed(app: &AppHandle, list: &[PluginSystemGrant]) {
    let _ = app.emit(grants::GRANTS_CHANGED_EVENT, list);
}

pub(crate) fn notify_change(kind: &'static str) {
    if !WATCHING.load(Ordering::Relaxed) {
        return;
    }
    let payload = json!({
        "kind": kind,
        "at": grants::unix_millis(),
    });
    super::emit_to_host(HOST_CHANGED_EVENT, payload);
}

pub(super) fn on_host_disconnected() {
    WATCHING.store(false, Ordering::SeqCst);
    let mut slot = WATCH_SLOT.lock().unwrap_or_else(PoisonError::into_inner);
    slot.owner_connection = None;
    drop(slot);
    keep_awake::release_all_plugin_holds();
}

fn is_stale(slot: &mut WatchSlot, connection_id: Option<u64>, seq: Option<u64>) -> bool {
    let (Some(connection), Some(seq)) = (connection_id, seq) else {
        return false;
    };
    match slot.last_seq.iter_mut().find(|(known, _)| *known == connection) {
        Some((_, last)) if seq <= *last => return true,
        Some((_, last)) => *last = seq,
        None => {
            if slot.last_seq.len() >= MAX_WATCH_CONNECTIONS {
                slot.last_seq.remove(0);
            }
            slot.last_seq.push((connection, seq));
        }
    }
    false
}

pub(super) fn require_plugin_id(plugin_id: &str) -> Result<&str, ServeError> {
    let trimmed = plugin_id.trim();
    if grants::valid_plugin_id(trimmed) {
        Ok(trimmed)
    } else {
        Err(ServeError::new("forbidden", "A valid plugin id is required."))
    }
}

pub(super) fn app() -> Option<&'static AppHandle> {
    APP.get()
}

pub(super) fn with_grants<T>(read: impl FnOnce(&mut GrantStore) -> T) -> T {
    let mut store = grants_store().lock().unwrap_or_else(PoisonError::into_inner);
    read(&mut store)
}

pub(super) fn check_write_permission(
    plugin_id: &str,
    scope: SystemControlScope,
    action: &str,
    bucket: RateBucket,
) -> Result<(), ServeError> {
    let mut store = grants_store().lock().unwrap_or_else(PoisonError::into_inner);
    let now_ms = grants::unix_millis();
    store
        .check_write(plugin_id, scope, action, bucket, now_ms)
        .map_err(|error| match error {
            WriteCheckError::PermissionDenied => ServeError::new(
                "permission-denied",
                "User has not granted this system control permission in plugin details.",
            ),
            WriteCheckError::RateLimited => ServeError::new(
                "rate-limited",
                "Too many system control requests from this plugin in a short period.",
            ),
        })
}

pub(super) fn record_outcome(
    plugin_id: &str,
    scope: SystemControlScope,
    action: &str,
    outcome: SystemControlAuditOutcome,
) {
    let mut store = grants_store().lock().unwrap_or_else(PoisonError::into_inner);
    store.record_audit(SystemControlAuditEntry {
        at: grants::unix_millis(),
        plugin_id: plugin_id.to_owned(),
        scope,
        action: action.to_owned(),
        outcome,
        target: None,
    });
}

#[tauri::command]
pub fn get_plugin_system_grants(window: WebviewWindow) -> Result<Vec<PluginSystemGrant>, String> {
    grants::authorize_read_window(window.label(), false)?;
    let store = grants_store().lock().unwrap_or_else(PoisonError::into_inner);
    Ok(store.list())
}

#[tauri::command]
pub fn set_plugin_system_grant(
    app: AppHandle,
    window: WebviewWindow,
    plugin_id: String,
    scope: SystemControlScope,
    granted: bool,
) -> Result<Option<PluginSystemGrant>, String> {
    grants::authorize_grant_window(window.label(), granted)?;
    let (updated, all) = {
        let mut store = grants_store().lock().unwrap_or_else(PoisonError::into_inner);
        let updated = store.set_scope(&plugin_id, scope, granted, grants::unix_millis())?;
        (updated, store.list())
    };
    if !granted && scope == SystemControlScope::Power {
        keep_awake::release_plugin_hold(plugin_id.trim());
    }
    if !granted && scope == SystemControlScope::Computer {
        super::computer_control::forget_plugin(plugin_id.trim());
    }
    emit_grants_changed(&app, &all);
    Ok(updated)
}

#[tauri::command]
pub fn revoke_plugin_system_grants(
    app: AppHandle,
    window: WebviewWindow,
    plugin_id: String,
) -> Result<bool, String> {
    grants::authorize_grant_window(window.label(), false)?;
    let (cleared, all) = {
        let mut store = grants_store().lock().unwrap_or_else(PoisonError::into_inner);
        let cleared = store.clear(&plugin_id)?;
        (cleared, store.list())
    };
    keep_awake::release_plugin_hold(plugin_id.trim());
    super::computer_control::forget_plugin(plugin_id.trim());
    if cleared {
        emit_grants_changed(&app, &all);
    }
    Ok(cleared)
}

#[tauri::command]
pub fn get_plugin_system_audit(
    window: WebviewWindow,
) -> Result<Vec<SystemControlAuditEntry>, String> {
    grants::authorize_read_window(window.label(), true)?;
    let store = grants_store().lock().unwrap_or_else(PoisonError::into_inner);
    Ok(store.audit())
}

#[host_service("systemControl.grantStatus")]
fn host_grant_status(plugin_id: String) -> Result<HostSystemGrantStatus, ServeError> {
    let plugin_id = require_plugin_id(&plugin_id)?;
    let store = grants_store().lock().unwrap_or_else(PoisonError::into_inner);
    let [audio, display, power, apps, computer, radio, input] = store.scopes_of(plugin_id);
    Ok(HostSystemGrantStatus { audio, display, power, apps, computer, radio, input })
}

#[host_service("systemControl.clearGrant")]
fn host_clear_grant(plugin_id: String) -> Result<HostSystemGrantClear, ServeError> {
    let trimmed = plugin_id.trim();
    if trimmed.is_empty() {
        return Ok(HostSystemGrantClear { cleared: false });
    }
    let (cleared, all) = {
        let mut store = grants_store().lock().unwrap_or_else(PoisonError::into_inner);
        let cleared = store
            .clear(trimmed)
            .map_err(|error| ServeError::new("failed", error))?;
        (cleared, store.list())
    };
    keep_awake::release_plugin_hold(trimmed);
    super::computer_control::forget_plugin(trimmed);
    if cleared {
        if let Some(app) = APP.get() {
            emit_grants_changed(app, &all);
        }
    }
    Ok(HostSystemGrantClear { cleared })
}

#[host_service("systemControl.releasePlugin")]
fn host_release_plugin(plugin_id: String) -> Result<HostSystemGrantClear, ServeError> {
    let trimmed = plugin_id.trim();
    if !trimmed.is_empty() {
        keep_awake::release_plugin_hold(trimmed);
    }
    Ok(HostSystemGrantClear { cleared: true })
}

#[host_service("systemControl.watch")]
fn host_watch(watching: bool, seq: Option<u64>) -> Result<HostSystemWatch, ServeError> {
    let mut slot = WATCH_SLOT.lock().unwrap_or_else(PoisonError::into_inner);
    if is_stale(&mut slot, Some(1), seq) {
        return Ok(HostSystemWatch {
            watching: WATCHING.load(Ordering::Relaxed),
        });
    }
    WATCHING.store(watching, Ordering::SeqCst);
    slot.owner_connection = if watching { Some(1) } else { None };
    Ok(HostSystemWatch { watching })
}

#[host_service("systemControl.levels")]
fn host_levels() -> Result<SystemLevels, ServeError> {
    Ok(system_levels::read_levels_snapshot())
}

#[host_service("systemControl.audioOutputs")]
fn host_audio_outputs() -> Result<HostAudioOutputs, ServeError> {
    Ok(HostAudioOutputs {
        outputs: system_levels::list_audio_outputs(),
    })
}

#[host_service("systemControl.stats")]
fn host_stats() -> Result<SystemStats, ServeError> {
    Ok(system_widgets::read_stats())
}

#[host_service("systemControl.topMemoryApps")]
fn host_top_memory_apps(limit: Option<u32>) -> Result<HostTopMemoryApps, ServeError> {
    let requested = limit.map(|value| value as usize).unwrap_or(DEFAULT_TOP_LIMIT);
    let snapshot = memory_apps::snapshot_top_apps(requested);
    Ok(HostTopMemoryApps {
        apps: snapshot.apps,
        trim_supported: snapshot.trim_supported,
        reclaimable_count: snapshot.reclaimable_count,
        at: grants::unix_millis(),
    })
}

#[host_service("systemControl.keepAwakeStatus")]
fn host_keep_awake_status(plugin_id: Option<String>) -> Result<PluginKeepAwakeSnapshot, ServeError> {
    Ok(keep_awake::plugin_snapshot(plugin_id.as_deref()))
}

#[host_service("systemControl.snapshot")]
fn host_snapshot(plugin_id: Option<String>) -> Result<HostSystemSnapshot, ServeError> {
    Ok(HostSystemSnapshot {
        levels: system_levels::read_levels_snapshot(),
        audio_outputs: system_levels::list_audio_outputs(),
        stats: system_widgets::read_stats(),
        keep_awake: keep_awake::plugin_snapshot(plugin_id.as_deref()),
        at: grants::unix_millis(),
    })
}

#[host_service("systemControl.setVolume")]
fn host_set_volume(plugin_id: String, level: f64) -> Result<SystemLevels, ServeError> {
    let plugin_id = require_plugin_id(&plugin_id)?;
    if !level.is_finite() || !(0.0..=1.0).contains(&level) {
        return Err(ServeError::new("bad-params", "Volume level must be between 0 and 1."));
    }
    check_write_permission(plugin_id, SystemControlScope::Audio, "setVolume", RateBucket::Continuous)?;
    if system_levels::set_volume_value(level as f32) {
        record_outcome(plugin_id, SystemControlScope::Audio, "setVolume", SystemControlAuditOutcome::Succeeded);
        Ok(system_levels::read_levels_snapshot())
    } else {
        record_outcome(plugin_id, SystemControlScope::Audio, "setVolume", SystemControlAuditOutcome::Failed);
        Err(ServeError::new("failed", "Could not change the system volume."))
    }
}

#[host_service("systemControl.setMuted")]
fn host_set_muted(plugin_id: String, muted: bool) -> Result<SystemLevels, ServeError> {
    let plugin_id = require_plugin_id(&plugin_id)?;
    check_write_permission(plugin_id, SystemControlScope::Audio, "setMuted", RateBucket::Discrete)?;
    if system_levels::set_muted_value(muted) {
        record_outcome(plugin_id, SystemControlScope::Audio, "setMuted", SystemControlAuditOutcome::Succeeded);
        Ok(system_levels::read_levels_snapshot())
    } else {
        record_outcome(plugin_id, SystemControlScope::Audio, "setMuted", SystemControlAuditOutcome::Failed);
        Err(ServeError::new("failed", "Could not change the system mute state."))
    }
}

#[host_service("systemControl.setAudioOutput")]
fn host_set_audio_output(plugin_id: String, id: String) -> Result<HostAudioOutputs, ServeError> {
    let plugin_id = require_plugin_id(&plugin_id)?;
    let trimmed = id.trim();
    if trimmed.is_empty() {
        return Err(ServeError::new("bad-params", "Audio output id cannot be empty."));
    }
    check_write_permission(plugin_id, SystemControlScope::Audio, "setAudioOutput", RateBucket::Discrete)?;
    if let Some(outputs) = system_levels::set_default_audio_output_by_id(APP.get(), trimmed) {
        record_outcome(plugin_id, SystemControlScope::Audio, "setAudioOutput", SystemControlAuditOutcome::Succeeded);
        Ok(HostAudioOutputs { outputs })
    } else {
        record_outcome(plugin_id, SystemControlScope::Audio, "setAudioOutput", SystemControlAuditOutcome::Failed);
        Err(ServeError::new("failed", "Could not switch the audio output device."))
    }
}

#[host_service("systemControl.setBrightness")]
fn host_set_brightness(plugin_id: String, level: f64) -> Result<SystemLevels, ServeError> {
    let plugin_id = require_plugin_id(&plugin_id)?;
    if !level.is_finite() || !(0.0..=1.0).contains(&level) {
        return Err(ServeError::new("bad-params", "Brightness level must be between 0 and 1."));
    }
    check_write_permission(plugin_id, SystemControlScope::Display, "setBrightness", RateBucket::Continuous)?;
    if system_levels::set_brightness_value(level as f32) {
        record_outcome(plugin_id, SystemControlScope::Display, "setBrightness", SystemControlAuditOutcome::Succeeded);
        Ok(system_levels::read_levels_snapshot())
    } else {
        record_outcome(plugin_id, SystemControlScope::Display, "setBrightness", SystemControlAuditOutcome::Failed);
        Err(ServeError::new("failed", "Could not change the screen brightness."))
    }
}

#[host_service("systemControl.setKeepAwake")]
fn host_set_keep_awake(
    plugin_id: String,
    active: bool,
    keep_display: Option<bool>,
) -> Result<PluginKeepAwakeSnapshot, ServeError> {
    let plugin_id = require_plugin_id(&plugin_id)?;
    check_write_permission(plugin_id, SystemControlScope::Power, "setKeepAwake", RateBucket::Discrete)?;
    match keep_awake::set_plugin_hold(plugin_id, active, keep_display.unwrap_or(false)) {
        Ok(snapshot) => {
            record_outcome(plugin_id, SystemControlScope::Power, "setKeepAwake", SystemControlAuditOutcome::Succeeded);
            Ok(snapshot)
        }
        Err(error) => {
            record_outcome(plugin_id, SystemControlScope::Power, "setKeepAwake", SystemControlAuditOutcome::Failed);
            Err(ServeError::new("failed", error))
        }
    }
}

#[host_service("systemControl.launchApp")]
fn host_launch_app(
    plugin_id: String,
    target: Option<String>,
    path: Option<String>,
) -> Result<HostLaunchAppResult, ServeError> {
    let plugin_id = require_plugin_id(&plugin_id)?;
    let target = target.as_deref().map(str::trim).filter(|s| !s.is_empty());
    let path = path.as_deref().map(str::trim).filter(|s| !s.is_empty());
    if target.is_some() == path.is_some() {
        return Err(ServeError::new("bad-params", "Provide exactly one of target or path."));
    }
    check_write_permission(plugin_id, SystemControlScope::Apps, "launchApp", RateBucket::Discrete)?;
    let outcome = match (target, path) {
        (Some(target), None) => system_widgets::launch_quick_target(target),
        (None, Some(path)) => system_widgets::launch_app_by_path(path),
        _ => Err("Invalid launch parameters.".to_owned()),
    };
    match outcome {
        Ok(()) => {
            record_outcome(plugin_id, SystemControlScope::Apps, "launchApp", SystemControlAuditOutcome::Succeeded);
            Ok(HostLaunchAppResult { launched: true })
        }
        Err(error) => {
            record_outcome(plugin_id, SystemControlScope::Apps, "launchApp", SystemControlAuditOutcome::Failed);
            Err(ServeError::new("failed", error))
        }
    }
}

#[host_service("systemControl.trimMemoryApps", timeout_ms = 60_000)]
fn host_trim_memory_apps(plugin_id: String) -> Result<MemoryTrimResult, ServeError> {
    let plugin_id = require_plugin_id(&plugin_id)?;
    check_write_permission(plugin_id, SystemControlScope::Apps, "trimMemoryApps", RateBucket::TrimMemory)?;
    match memory_apps::trim_background_apps() {
        Ok(result) => {
            record_outcome(plugin_id, SystemControlScope::Apps, "trimMemoryApps", SystemControlAuditOutcome::Succeeded);
            Ok(result)
        }
        Err(error) => {
            record_outcome(plugin_id, SystemControlScope::Apps, "trimMemoryApps", SystemControlAuditOutcome::Failed);
            Err(ServeError::new("failed", error.to_string()))
        }
    }
}

#[cfg(test)]
#[path = "system_control_tests.rs"]
mod tests;
