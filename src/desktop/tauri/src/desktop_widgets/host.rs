use std::{
    collections::{BTreeMap, BTreeSet},
    path::{Path, PathBuf},
    sync::{
        atomic::{AtomicU64, Ordering},
        Mutex, OnceLock, PoisonError,
    },
    time::{Duration, Instant},
};

use fuyu_kernel::{
    settings::DESKTOP_WIDGETS_KEY,
    settings_file,
};
use plugin_base::{host_service, ServeError};
use serde::Serialize;
use serde_json::Value;
use tauri::{AppHandle, Emitter, Manager, WebviewWindow};

use crate::plugin_kernel::{
    builtins,
    desktop_widgets_grants::{
        self as grants, BeginPromptOutcome, DesktopWidgetsSaveResult, DesktopWidgetsSettingsSnapshot,
        DesktopWidgetsWriteOutcome, GrantPromptCoordinator, GrantStore, HostDesktopWidgetGrantClear,
        HostDesktopWidgetGrantStatus, HostDesktopWidgetsMutateResult,
        PluginDesktopWidgetGrant,
    },
    system_control_grants::{unix_millis, valid_plugin_id},
};

use super::{
    media::{DesktopMediaGrantInfo, DesktopMediaMode},
    prompt_dialog::{dispatch_grant_prompt, expire_stale_active_if_any, prompt_parent_window},
};

const STARTUP_BOOTSTRAP_GRACE: Duration = Duration::from_millis(1_500);
const MEDIA_PICK_LIMIT: usize = 3;
const MEDIA_PICK_WINDOW_MS: i64 = 10_000;

static APP: OnceLock<AppHandle> = OnceLock::new();
static STARTED_AT: OnceLock<Instant> = OnceLock::new();
static GRANTS: OnceLock<Mutex<GrantStore>> = OnceLock::new();
static PROMPTS: OnceLock<Mutex<GrantPromptCoordinator>> = OnceLock::new();
static MEDIA_PICK_HISTORY: OnceLock<Mutex<BTreeMap<String, Vec<i64>>>> = OnceLock::new();
static SETTINGS_VERSION: AtomicU64 = AtomicU64::new(0);

#[derive(Debug, Clone, PartialEq, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub struct HostDesktopRect {
    pub x: i32,
    pub y: i32,
    pub width: u32,
    pub height: u32,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub struct HostDesktopDisplayInfo {
    pub id: String,
    pub monitor_key: String,
    pub name: Option<String>,
    pub primary: bool,
    pub bounds: HostDesktopRect,
    pub work_area: HostDesktopRect,
    pub scale_factor: f64,
    pub logical_work_width: f64,
    pub logical_work_height: f64,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub struct HostDesktopWidgetsState {
    pub raw: Option<String>,
    #[cfg_attr(test, ts(type = "number"))]
    pub version: u64,
    pub bootstrapping: bool,
    pub supported: bool,
    pub open: bool,
    pub visible: bool,
    pub builtin_enabled: bool,
    pub displays: Vec<HostDesktopDisplayInfo>,
}

pub(super) fn init(app: &AppHandle) {
    let _ = APP.set(app.clone());
    let _ = STARTED_AT.set(Instant::now());
    let _ = GRANTS.set(Mutex::new(GrantStore::load(grants_path(Some(app)))));
    let _ = PROMPTS.set(Mutex::new(GrantPromptCoordinator::new()));
    if let Ok(home) = resolve_home(Some(app)) {
        if grants::read_desktop_widgets_in(&home).ok().flatten().is_some() {
            let _ = SETTINGS_VERSION.compare_exchange(0, 1, Ordering::AcqRel, Ordering::Acquire);
        }
    }
}

fn resolve_home(app: Option<&AppHandle>) -> Result<PathBuf, String> {
    if let Some(kernel) = crate::todos::try_kernel() {
        return Ok(kernel.foundation().dir().to_path_buf());
    }
    if let Some(app) = app {
        return crate::home_dir::fuyu_home(app.path()).map_err(|error| error.to_string());
    }
    crate::home_dir::current()
        .map(Path::to_path_buf)
        .ok_or_else(|| "The data folder is not known yet.".to_owned())
}

fn grants_path(app: Option<&AppHandle>) -> PathBuf {
    resolve_home(app)
        .map(|home| home.join(grants::GRANTS_FILE_NAME))
        .unwrap_or_else(|_| std::env::temp_dir().join(grants::GRANTS_FILE_NAME))
}

pub(super) fn grants_store() -> &'static Mutex<GrantStore> {
    GRANTS.get_or_init(|| Mutex::new(GrantStore::load(grants_path(APP.get()))))
}

pub(super) fn prompt_coordinator() -> &'static Mutex<GrantPromptCoordinator> {
    PROMPTS.get_or_init(|| Mutex::new(GrantPromptCoordinator::new()))
}

fn ownership_snapshot() -> (BTreeSet<String>, BTreeMap<String, BTreeSet<String>>) {
    let store = grants_store().lock().unwrap_or_else(PoisonError::into_inner);
    (store.known_plugin_ids(), store.owned_widgets().clone())
}

fn is_bootstrapping(app: Option<&AppHandle>, raw: Option<&String>) -> bool {
    if raw.is_some() || crate::settings_file::is_window_synced() {
        return false;
    }
    let Some(app) = app else {
        return false;
    };
    if app.get_webview_window(crate::island::WINDOW_LABEL).is_none() {
        return false;
    }
    STARTED_AT
        .get()
        .is_some_and(|started| started.elapsed() < STARTUP_BOOTSTRAP_GRACE)
}

pub(super) fn emit_grants_changed(app: &AppHandle, list: &[PluginDesktopWidgetGrant]) {
    let _ = app.emit(grants::GRANTS_CHANGED_EVENT, list);
}

fn require_plugin_id(plugin_id: &str) -> Result<&str, ServeError> {
    let trimmed = plugin_id.trim();
    if valid_plugin_id(trimmed) {
        Ok(trimmed)
    } else {
        Err(ServeError::new("forbidden", "A valid plugin id is required."))
    }
}

fn allow_media_pick(
    history: &mut BTreeMap<String, Vec<i64>>,
    plugin_id: &str,
    now_ms: i64,
) -> bool {
    let cutoff = now_ms.saturating_sub(MEDIA_PICK_WINDOW_MS);
    history.retain(|_, list| {
        list.retain(|ts| *ts > cutoff);
        !list.is_empty()
    });
    let timestamps = history.entry(plugin_id.to_owned()).or_default();
    if timestamps.len() >= MEDIA_PICK_LIMIT {
        return false;
    }
    timestamps.push(now_ms);
    true
}

#[cfg(any(windows, target_os = "macos"))]
fn collect_host_displays(app: &AppHandle) -> Vec<HostDesktopDisplayInfo> {
    let monitors = app.available_monitors().unwrap_or_default();
    let primary = app
        .primary_monitor()
        .ok()
        .flatten()
        .map(|monitor| (*monitor.position(), *monitor.size()));
    monitors
        .iter()
        .enumerate()
        .map(|(index, monitor)| {
            let position = *monitor.position();
            let size = *monitor.size();
            let area = monitor.work_area();
            let origin = crate::island::screen::monitor_origin(monitor);
            let key_size = crate::island::screen::monitor_size(monitor);
            let monitor_key = format!("{},{}:{}x{}", origin.x, origin.y, key_size.width, key_size.height);
            let work = crate::island::screen::monitor_work_rect(monitor);
            let work_scale = crate::island::screen::monitor_scale(monitor);
            let factor = if work_scale.is_finite() && work_scale > 0.0 { work_scale } else { 1.0 };
            HostDesktopDisplayInfo {
                id: format!("{index}:{}x{}@{},{}", size.width, size.height, position.x, position.y),
                monitor_key,
                name: monitor.name().cloned(),
                primary: primary == Some((position, size)),
                bounds: HostDesktopRect {
                    x: position.x,
                    y: position.y,
                    width: size.width,
                    height: size.height,
                },
                work_area: HostDesktopRect {
                    x: area.position.x,
                    y: area.position.y,
                    width: area.size.width,
                    height: area.size.height,
                },
                scale_factor: monitor.scale_factor(),
                logical_work_width: f64::from(work.2.max(1)) / factor,
                logical_work_height: f64::from(work.3.max(1)) / factor,
            }
        })
        .collect()
}

#[cfg(not(any(windows, target_os = "macos")))]
fn collect_host_displays(_app: &AppHandle) -> Vec<HostDesktopDisplayInfo> {
    Vec::new()
}

fn current_version_for(raw: Option<&String>) -> u64 {
    let current = SETTINGS_VERSION.load(Ordering::Acquire);
    if current == 0 && raw.is_some() {
        let _ = SETTINGS_VERSION.compare_exchange(0, 1, Ordering::AcqRel, Ordering::Acquire);
        return SETTINGS_VERSION.load(Ordering::Acquire);
    }
    current
}

fn broadcast_settings_change(
    app: &AppHandle,
    value: &str,
    previous: Option<Value>,
    version: u64,
    source: Option<String>,
    notify_settings_client: bool,
) {
    if notify_settings_client {
        let has_widget_window = app.webview_windows().keys().any(|label| {
            label == crate::settings_window::WINDOW_LABEL
                || grants::is_desktop_widgets_window(label)
        });
        if !has_widget_window {
            crate::settings_file::tell_a_window(
                app,
                &[(DESKTOP_WIDGETS_KEY.to_owned(), previous, Value::String(value.to_owned()))],
            );
        }
    }
    let payload = DesktopWidgetsSettingsSnapshot {
        raw: Some(value.to_owned()),
        version,
        source,
    };
    let _ = app.emit(grants::SETTINGS_CHANGED_WINDOW_EVENT, payload);
}

struct CommitRequest {
    before: Option<String>,
    expected_version: Option<u64>,
    after: String,
    check_cas: bool,
    source: Option<String>,
    notify_settings_client: bool,
    from_plugin: bool,
}

fn commit_desktop_widgets(
    home: &Path,
    app: Option<&AppHandle>,
    request: CommitRequest,
) -> Result<HostDesktopWidgetsMutateResult, String> {
    let CommitRequest {
        before,
        expected_version,
        after,
        check_cas,
        source,
        notify_settings_client,
        from_plugin,
    } = request;
    let (known_plugins, owned_widgets) = ownership_snapshot();
    if from_plugin {
        grants::validate_plugin_widgets_payload(&after, &known_plugins, &owned_widgets)
            .map_err(|error| error.to_string())?;
    } else {
        grants::validate_user_widgets_payload(&after, &known_plugins, &owned_widgets)
            .map_err(|error| error.to_string())?;
    }
    let writing = settings_file::lock();
    let current_before = if home.join(settings_file::FILE_NAME).exists() {
        settings_file::store::current_keys(home)?
            .and_then(|keys| keys.get(DESKTOP_WIDGETS_KEY).and_then(Value::as_str).map(str::to_owned))
    } else {
        None
    };
    let current_ver = current_version_for(current_before.as_ref());
    if let Some(expected) = expected_version {
        if expected != current_ver {
            return Ok(HostDesktopWidgetsMutateResult {
                conflict: true,
                current: current_before,
                version: current_ver,
            });
        }
    }
    let switches = settings_file::switches_for_settings();
    let DesktopWidgetsWriteOutcome {
        conflict,
        current,
        previous,
        written,
    } = grants::write_desktop_widgets_unlocked(home, switches.as_ref(), before, after, check_cas)?;
    if conflict {
        return Ok(HostDesktopWidgetsMutateResult {
            conflict: true,
            current,
            version: current_ver,
        });
    }
    let Some(text) = written else {
        return Ok(HostDesktopWidgetsMutateResult {
            conflict: false,
            current,
            version: current_ver,
        });
    };
    let next_ver = SETTINGS_VERSION.fetch_add(1, Ordering::AcqRel) + 1;
    let change = crate::kernel::settings_saved(&text);
    drop(writing);
    crate::sync::notify_local_change();
    crate::kernel::announce(change);
    if let (Some(app), Some(value)) = (app, current.as_ref()) {
        broadcast_settings_change(app, value, previous, next_ver, source, notify_settings_client);
    }
    Ok(HostDesktopWidgetsMutateResult {
        conflict: false,
        current,
        version: next_ver,
    })
}

fn remove_plugin_widgets(
    home: &Path,
    app: Option<&AppHandle>,
    plugin_id: &str,
    known_plugins: &BTreeSet<String>,
    owned_widgets: &BTreeMap<String, BTreeSet<String>>,
) -> Result<usize, String> {
    let writing = settings_file::lock();
    let switches = settings_file::switches_for_settings();
    let (removed, outcome) = grants::remove_plugin_widgets_unlocked(
        home,
        switches.as_ref(),
        plugin_id,
        known_plugins,
        owned_widgets,
    )?;
    let Some(text) = outcome.written else {
        return Ok(removed);
    };
    let next_ver = SETTINGS_VERSION.fetch_add(1, Ordering::AcqRel) + 1;
    let change = crate::kernel::settings_saved(&text);
    drop(writing);
    crate::sync::notify_local_change();
    crate::kernel::announce(change);
    if let (Some(app), Some(value)) = (app, outcome.current.as_ref()) {
        broadcast_settings_change(app, value, outcome.previous, next_ver, Some("host".to_owned()), true);
    }
    Ok(removed)
}

#[host_service("desktopWidgets.state")]
fn host_state() -> Result<HostDesktopWidgetsState, ServeError> {
    let app = APP.get();
    let home = resolve_home(app).map_err(|message| ServeError::new("failed", message))?;
    let raw = grants::read_desktop_widgets_in(&home).map_err(|message| ServeError::new("failed", message))?;
    let version = current_version_for(raw.as_ref());
    let bootstrapping = is_bootstrapping(app, raw.as_ref());
    let builtin_enabled = builtins::is_enabled(super::PLUGIN_ID);
    if let Some(app) = app {
        let runtime_status = super::imp::status(app);
        Ok(HostDesktopWidgetsState {
            raw,
            version,
            bootstrapping,
            supported: runtime_status.supported,
            open: runtime_status.open,
            visible: runtime_status.visible,
            builtin_enabled,
            displays: collect_host_displays(app),
        })
    } else {
        Ok(HostDesktopWidgetsState {
            raw,
            version,
            bootstrapping,
            supported: cfg!(any(windows, target_os = "macos")),
            open: false,
            visible: false,
            builtin_enabled,
            displays: Vec::new(),
        })
    }
}

#[host_service("desktopWidgets.mutate")]
fn host_mutate(
    before: Option<String>,
    expected_version: Option<u64>,
    after: String,
) -> Result<HostDesktopWidgetsMutateResult, ServeError> {
    let (known_plugins, owned_widgets) = ownership_snapshot();
    if let Err(error) = grants::validate_plugin_widgets_payload(&after, &known_plugins, &owned_widgets) {
        return Err(ServeError::new("too-large", error.to_string()));
    }
    let app = APP.get();
    let home = resolve_home(app).map_err(|message| ServeError::new("failed", message))?;
    if before.is_none() {
        let existing = grants::read_desktop_widgets_in(&home).map_err(|message| ServeError::new("failed", message))?;
        if is_bootstrapping(app, existing.as_ref()) {
            return Err(ServeError::new("not-ready", "Desktop widgets storage is still initializing."));
        }
    }
    commit_desktop_widgets(
        &home,
        app,
        CommitRequest {
            before,
            expected_version,
            after,
            check_cas: true,
            source: Some("host".to_owned()),
            notify_settings_client: true,
            from_plugin: true,
        },
    )
    .map_err(|message| ServeError::new("failed", message))
}

#[host_service("desktopWidgets.pickMedia", timeout_ms = 60_000)]
fn host_pick_media(
    plugin_id: String,
    mode: DesktopMediaMode,
) -> Result<Option<DesktopMediaGrantInfo>, ServeError> {
    let plugin_id = require_plugin_id(&plugin_id)?;
    let Some(app) = APP.get() else {
        return Err(ServeError::new(
            "not-foreground",
            "Media selection requires an active foreground Fuyu window.",
        ));
    };
    if prompt_parent_window(app).is_none() {
        return Err(ServeError::new(
            "not-foreground",
            "Media selection requires an active foreground Fuyu window.",
        ));
    }
    let allowed = {
        let mut history = MEDIA_PICK_HISTORY
            .get_or_init(|| Mutex::new(BTreeMap::new()))
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        allow_media_pick(&mut history, plugin_id, unix_millis())
    };
    if !allowed {
        return Err(ServeError::new(
            "rate-limited",
            "Too many desktop media picker requests from this plugin.",
        ));
    }
    let home = resolve_home(Some(app)).map_err(|message| ServeError::new("failed", message))?;
    super::media::pick_media_blocking(app, &home, mode)
        .map_err(|error| ServeError::new("failed", error.to_string()))
}

#[host_service("desktopWidgets.listMedia")]
fn host_list_media(grant_id: String) -> Result<DesktopMediaGrantInfo, ServeError> {
    if !super::media::is_valid_grant_id(&grant_id) {
        return Err(ServeError::new("bad-params", "Invalid desktop media grant id."));
    }
    let home = resolve_home(APP.get()).map_err(|message| ServeError::new("failed", message))?;
    super::media::list_grant_in(&home, &grant_id)
        .map_err(|error| ServeError::new("not-found", error.to_string()))
}

#[host_service("desktopWidgets.removeMedia")]
fn host_remove_media(grant_id: String) -> Result<bool, ServeError> {
    if !super::media::is_valid_grant_id(&grant_id) {
        return Err(ServeError::new("bad-params", "Invalid desktop media grant id."));
    }
    let home = resolve_home(APP.get()).map_err(|message| ServeError::new("failed", message))?;
    super::media::remove_grant_in(&home, &grant_id)
        .map_err(|error| ServeError::new("failed", error.to_string()))
}

#[host_service("desktopWidgets.syncOwnedWidgets")]
fn host_sync_owned_widgets(owned_widgets: BTreeMap<String, Vec<String>>) -> Result<bool, ServeError> {
    let mapped: BTreeMap<String, BTreeSet<String>> = owned_widgets
        .into_iter()
        .map(|(plugin_id, list)| (plugin_id, list.into_iter().collect()))
        .collect();
    grants_store()
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .sync_owned_widgets(mapped)
        .map_err(|message| ServeError::new("failed", message))
}

#[host_service("desktopWidgets.grantStatus")]
fn host_grant_status(plugin_id: String) -> Result<HostDesktopWidgetGrantStatus, ServeError> {
    let plugin_id = require_plugin_id(&plugin_id)?;
    let granted = grants_store()
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .is_granted(plugin_id);
    Ok(HostDesktopWidgetGrantStatus {
        granted,
        status: Some(if granted { "granted" } else { "denied" }.to_owned()),
        request_id: None,
        retry_after_ms: None,
    })
}

#[host_service("desktopWidgets.ensureAddGrant")]
fn host_ensure_add_grant(
    plugin_id: String,
    plugin_name: Option<String>,
    prompt: Option<bool>,
) -> Result<HostDesktopWidgetGrantStatus, ServeError> {
    let plugin_id = require_plugin_id(&plugin_id)?;
    let allow_prompt = prompt.unwrap_or(false) && APP.get().is_some();
    let now = unix_millis();
    expire_stale_active_if_any(APP.get(), now);
    let outcome = {
        let store = grants_store().lock().unwrap_or_else(PoisonError::into_inner);
        let mut coord = prompt_coordinator().lock().unwrap_or_else(PoisonError::into_inner);
        coord.begin(
            &store,
            plugin_id,
            plugin_name,
            allow_prompt,
            now,
            grants::DENY_COOLDOWN_MS,
        )
    };
    match outcome {
        BeginPromptOutcome::AlreadyGranted => Ok(HostDesktopWidgetGrantStatus {
            granted: true,
            status: Some("granted".to_owned()),
            request_id: None,
            retry_after_ms: None,
        }),
        BeginPromptOutcome::AlreadyPending => Err(ServeError::new(
            "pending-confirmation",
            "Waiting for user confirmation for this plugin.",
        )),
        BeginPromptOutcome::Cooldown { retry_after_ms } => Ok(HostDesktopWidgetGrantStatus {
            granted: false,
            status: Some("cooldown".to_owned()),
            request_id: None,
            retry_after_ms: Some(retry_after_ms),
        }),
        BeginPromptOutcome::DeniedNoPrompt => Ok(HostDesktopWidgetGrantStatus {
            granted: false,
            status: Some("denied".to_owned()),
            request_id: None,
            retry_after_ms: None,
        }),
        BeginPromptOutcome::Queued { request_id } => Ok(HostDesktopWidgetGrantStatus {
            granted: false,
            status: Some("prompting".to_owned()),
            request_id: Some(request_id),
            retry_after_ms: None,
        }),
        BeginPromptOutcome::ShowNow(pending) => {
            let Some(app) = APP.get() else {
                let _ = prompt_coordinator()
                    .lock()
                    .unwrap_or_else(PoisonError::into_inner)
                    .cancel(&pending.plugin_id, pending.request_id, unix_millis());
                return Ok(HostDesktopWidgetGrantStatus {
                    granted: false,
                    status: Some("not-foreground".to_owned()),
                    request_id: None,
                    retry_after_ms: None,
                });
            };
            if prompt_parent_window(app).is_none() {
                let next = prompt_coordinator()
                    .lock()
                    .unwrap_or_else(PoisonError::into_inner)
                    .cancel(&pending.plugin_id, pending.request_id, unix_millis());
                if let Some(next_prompt) = next {
                    dispatch_grant_prompt(app, next_prompt);
                }
                return Ok(HostDesktopWidgetGrantStatus {
                    granted: false,
                    status: Some("not-foreground".to_owned()),
                    request_id: None,
                    retry_after_ms: None,
                });
            }
            let request_id = pending.request_id;
            dispatch_grant_prompt(app, pending);
            Ok(HostDesktopWidgetGrantStatus {
                granted: false,
                status: Some("prompting".to_owned()),
                request_id: Some(request_id),
                retry_after_ms: None,
            })
        }
    }
}

#[host_service("desktopWidgets.clearGrant")]
fn host_clear_grant(plugin_id: String) -> Result<HostDesktopWidgetGrantClear, ServeError> {
    let trimmed = plugin_id.trim();
    if trimmed.is_empty() {
        return Ok(HostDesktopWidgetGrantClear {
            cleared: false,
            removed_widgets: 0,
        });
    }
    let next_prompt = prompt_coordinator()
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .clear_plugin(trimmed, unix_millis());
    let (known_before, owned_before, cleared, all) = {
        let mut store = grants_store().lock().unwrap_or_else(PoisonError::into_inner);
        let known = store.known_plugin_ids();
        let owned = store.owned_widgets().clone();
        let cleared = store.clear(trimmed).map_err(|error| ServeError::new("failed", error))?;
        (known, owned, cleared, store.list())
    };
    let app = APP.get();
    if cleared {
        if let Some(app) = app {
            emit_grants_changed(app, &all);
        }
    }
    if let (Some(app), Some(prompt)) = (app, next_prompt) {
        dispatch_grant_prompt(app, prompt);
    }
    let removed_widgets = match resolve_home(app) {
        Ok(home) => match remove_plugin_widgets(&home, app, trimmed, &known_before, &owned_before) {
            Ok(count) => count,
            Err(error) => {
                eprintln!("[desktop-widgets] could not remove widgets for uninstalled plugin {trimmed}: {error}");
                0
            }
        },
        Err(error) => {
            eprintln!("[desktop-widgets] could not resolve data home while cleaning up {trimmed}: {error}");
            0
        }
    };
    Ok(HostDesktopWidgetGrantClear {
        cleared,
        removed_widgets,
    })
}

#[tauri::command]
pub async fn load_desktop_widgets_settings(
    app: AppHandle,
    window: WebviewWindow,
) -> Result<DesktopWidgetsSettingsSnapshot, String> {
    grants::authorize_settings_window(window.label())?;
    crate::settings_file::mark_window_synced();
    let home = resolve_home(Some(&app))?;
    tauri::async_runtime::spawn_blocking(move || {
        let raw = grants::read_desktop_widgets_in(&home)?;
        let version = current_version_for(raw.as_ref());
        Ok(DesktopWidgetsSettingsSnapshot {
            raw,
            version,
            source: None,
        })
    })
    .await
    .map_err(|error| error.to_string())?
}

#[tauri::command]
pub async fn save_desktop_widgets_settings(
    app: AppHandle,
    window: WebviewWindow,
    raw: String,
    expected_version: Option<u64>,
    before: Option<String>,
    source: Option<String>,
) -> Result<DesktopWidgetsSaveResult, String> {
    grants::authorize_settings_window(window.label())?;
    crate::settings_file::mark_window_synced();
    let home = resolve_home(Some(&app))?;
    tauri::async_runtime::spawn_blocking(move || {
        let check_cas = before.is_some();
        let outcome = commit_desktop_widgets(
            &home,
            Some(&app),
            CommitRequest {
                before,
                expected_version,
                after: raw,
                check_cas,
                source,
                notify_settings_client: false,
                from_plugin: false,
            },
        )?;
        Ok(DesktopWidgetsSaveResult {
            saved: !outcome.conflict,
            conflict: outcome.conflict,
            raw: outcome.current,
            version: outcome.version,
        })
    })
    .await
    .map_err(|error| error.to_string())?
}

#[tauri::command]
pub fn get_plugin_desktop_widget_grants(
    window: WebviewWindow,
) -> Result<Vec<PluginDesktopWidgetGrant>, String> {
    grants::authorize_read_window(window.label())?;
    let store = grants_store().lock().unwrap_or_else(PoisonError::into_inner);
    Ok(store.list())
}

#[tauri::command]
pub fn set_plugin_desktop_widget_grant(
    app: AppHandle,
    window: WebviewWindow,
    plugin_id: String,
    granted: bool,
) -> Result<Option<PluginDesktopWidgetGrant>, String> {
    grants::authorize_grant_window(window.label(), granted)?;
    if !granted {
        let _ = prompt_coordinator()
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .clear_plugin(plugin_id.trim(), unix_millis());
    }
    let (updated, all) = {
        let mut store = grants_store().lock().unwrap_or_else(PoisonError::into_inner);
        let updated = store.set(&plugin_id, granted, unix_millis())?;
        (updated, store.list())
    };
    emit_grants_changed(&app, &all);
    Ok(updated)
}

#[tauri::command]
pub fn revoke_plugin_desktop_widget_grants(
    app: AppHandle,
    window: WebviewWindow,
    plugin_id: String,
) -> Result<bool, String> {
    grants::authorize_grant_window(window.label(), false)?;
    let _ = prompt_coordinator()
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .clear_plugin(plugin_id.trim(), unix_millis());
    let (revoked, all) = {
        let mut store = grants_store().lock().unwrap_or_else(PoisonError::into_inner);
        let revoked = store.revoke(&plugin_id, unix_millis())?;
        (revoked, store.list())
    };
    if revoked {
        emit_grants_changed(&app, &all);
    }
    Ok(revoked)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn media_pick_rate_limiter_enforces_three_calls_per_ten_seconds_per_plugin() {
        let mut history = BTreeMap::new();
        assert!(allow_media_pick(&mut history, "@ann/a", 1_000));
        assert!(allow_media_pick(&mut history, "@ann/a", 2_000));
        assert!(allow_media_pick(&mut history, "@ann/a", 5_000));
        assert!(!allow_media_pick(&mut history, "@ann/a", 10_999));
        assert!(allow_media_pick(&mut history, "@ann/b", 10_999));
        assert!(allow_media_pick(&mut history, "@ann/a", 11_001));
    }
}
