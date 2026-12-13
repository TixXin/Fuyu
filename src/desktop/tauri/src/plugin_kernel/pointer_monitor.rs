use std::{
    sync::{
        atomic::{AtomicBool, Ordering},
        Mutex, OnceLock, PoisonError,
    },
    thread,
    time::Duration,
};

use plugin_base::{host_service, ServeError};
use tauri::{AppHandle, Emitter, Manager, WebviewWindow};

pub use fuyu_kernel::plugin_kernel::pointer_monitor::ActivePointerWatcher;
use fuyu_kernel::plugin_kernel::pointer_monitor::{
    GlobalSub, HostPointerClearResult, HostPointerGrantStatus, HostPointerRegionSpec,
    HostPointerSetRegionsResult, HostPointerSubscribeResult, MonitorState, TrackedRegion,
    MAX_REGIONS_PER_PLUGIN, MAX_THROTTLE_MS, MIN_THROTTLE_MS,
};

use super::pointer_grants::{
    self as grants, PluginPointerGrant, PointerAuditEntry, PointerAuditOutcome, PointerGrantStore,
    PointerScope,
};

const HOST_EVENT: &str = "pointerMonitor.event";
const POLL_INTERVAL_MS: u64 = 33;
const PRIVACY_CHECK_EVERY: u32 = 8;

static APP: OnceLock<AppHandle> = OnceLock::new();
static GRANTS: OnceLock<Mutex<PointerGrantStore>> = OnceLock::new();
static MONITOR: OnceLock<Mutex<MonitorState>> = OnceLock::new();
static WORKER_RUNNING: AtomicBool = AtomicBool::new(false);

fn grants_store() -> &'static Mutex<PointerGrantStore> {
    GRANTS.get_or_init(|| {
        let path = APP
            .get()
            .and_then(|app| crate::home_dir::fuyu_home(app.path()).ok())
            .unwrap_or_else(std::env::temp_dir)
            .join(grants::GRANTS_FILE_NAME);
        Mutex::new(PointerGrantStore::load(path))
    })
}

fn monitor_state() -> &'static Mutex<MonitorState> {
    MONITOR.get_or_init(|| Mutex::new(MonitorState::default()))
}

pub(super) fn init(app: &AppHandle) {
    let _ = APP.set(app.clone());
    let _ = grants_store();
}

pub(super) fn on_host_disconnected() {
    {
        let mut state = monitor_state().lock().unwrap_or_else(PoisonError::into_inner);
        state.regions.clear();
        state.globals.clear();
        state.paused_reason = None;
    }
    emit_active_watchers();
}

fn emit_grants_changed(app: &AppHandle, list: &[PluginPointerGrant]) {
    let _ = app.emit_to(crate::settings_window::WINDOW_LABEL, grants::GRANTS_CHANGED_EVENT, list);
    let _ = crate::island::entry::tell(app, grants::GRANTS_CHANGED_EVENT, list);
}

fn emit_active_watchers() {
    let Some(app) = APP.get() else {
        return;
    };
    let watchers = monitor_state()
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .active_watchers();
    let _ = crate::island::entry::tell(app, grants::ACTIVE_WATCHERS_EVENT, &watchers);
    let _ = app.emit_to(crate::settings_window::WINDOW_LABEL, grants::ACTIVE_WATCHERS_EVENT, &watchers);
}

fn current_pause_reason() -> Option<&'static str> {
    if crate::platform::session::is_locked() {
        return Some("locked");
    }
    if APP
        .get()
        .and_then(|app| app.get_webview_window(crate::settings_window::WINDOW_LABEL))
        .and_then(|window| window.is_focused().ok())
        == Some(true)
    {
        return Some("settings-focused");
    }
    if let Some((name, id)) = foreground_app_identity() {
        if grants::is_sensitive_app(Some(&name), id.as_deref()) {
            return Some("sensitive-app");
        }
    }
    None
}

pub(super) fn foreground_app_identity() -> Option<(String, Option<String>)> {
    #[cfg(windows)]
    {
        let window = crate::win32::window::foreground_window();
        let pid = crate::win32::process::window_process_id(window);
        let path = crate::win32::process::image_path(pid)?;
        let (id, stem) = {
            let p = std::path::Path::new(&path);
            (
                p.file_name().map(|name| name.to_string_lossy().into_owned()),
                p.file_stem().map(|s| s.to_string_lossy().into_owned()),
            )
        };
        Some((stem.unwrap_or(path), id))
    }
    #[cfg(target_os = "macos")]
    {
        let path = crate::macos::apps::frontmost_path()?;
        let (id, stem) = {
            let p = std::path::Path::new(&path);
            (
                p.file_name().map(|name| name.to_string_lossy().into_owned()),
                p.file_stem().map(|s| s.to_string_lossy().into_owned()),
            )
        };
        Some((stem.unwrap_or(path), id))
    }
    #[cfg(not(any(windows, target_os = "macos")))]
    {
        None
    }
}

fn ensure_worker_started() {
    if WORKER_RUNNING
        .compare_exchange(false, true, Ordering::SeqCst, Ordering::SeqCst)
        .is_err()
    {
        return;
    }
    let spawned = thread::Builder::new().name("pointer-monitor".into()).spawn(move || {
        let mut tick: u32 = 0;
        let mut cached_pause: Option<&'static str> = None;
        loop {
            if tick.is_multiple_of(PRIVACY_CHECK_EVERY) {
                cached_pause = current_pause_reason();
            }
            tick = tick.wrapping_add(1);
            let now_ms = grants::unix_millis();
            let cursor = if cached_pause.is_some() {
                None
            } else {
                crate::island::screen::cursor_position()
            };
            let (empty, events) = {
                let mut state = monitor_state().lock().unwrap_or_else(PoisonError::into_inner);
                if state.is_empty() {
                    (true, Vec::new())
                } else {
                    (false, state.step(cursor, now_ms, cached_pause))
                }
            };
            if empty {
                break;
            }
            for event in events {
                super::emit_to_host(HOST_EVENT, event);
            }
            thread::sleep(Duration::from_millis(POLL_INTERVAL_MS));
        }
        WORKER_RUNNING.store(false, Ordering::SeqCst);
        let should_restart = !monitor_state()
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .is_empty();
        if should_restart {
            ensure_worker_started();
        }
    });
    if spawned.is_err() {
        WORKER_RUNNING.store(false, Ordering::SeqCst);
    }
}

fn require_plugin_id(raw: &str) -> Result<&str, ServeError> {
    let trimmed = raw.trim();
    if !grants::valid_plugin_id(trimmed) {
        return Err(ServeError::bad_params("pointerMonitor", "invalid pluginId"));
    }
    Ok(trimmed)
}

fn require_grant(plugin_id: &str, scope: PointerScope, action: &str) -> Result<(), ServeError> {
    let mut store = grants_store().lock().unwrap_or_else(PoisonError::into_inner);
    if !store.has_scope(plugin_id, scope) {
        store.record_audit(PointerAuditEntry {
            at: grants::unix_millis(),
            plugin_id: plugin_id.to_owned(),
            scope,
            action: action.to_owned(),
            outcome: PointerAuditOutcome::Denied,
        });
        return Err(ServeError::new(
            "permission-denied",
            "User has not granted this pointer monitor permission in plugin details.",
        ));
    }
    Ok(())
}

#[tauri::command]
pub fn get_plugin_pointer_grants(window: WebviewWindow) -> Result<Vec<PluginPointerGrant>, String> {
    grants::authorize_read_window(window.label(), false)?;
    let store = grants_store().lock().unwrap_or_else(PoisonError::into_inner);
    Ok(store.list())
}

#[tauri::command]
pub fn set_plugin_pointer_grant(
    app: AppHandle,
    window: WebviewWindow,
    plugin_id: String,
    scope: PointerScope,
    granted: bool,
) -> Result<Option<PluginPointerGrant>, String> {
    grants::authorize_grant_window(window.label(), granted)?;
    let (updated, all) = {
        let mut store = grants_store().lock().unwrap_or_else(PoisonError::into_inner);
        let updated = store.set_scope(&plugin_id, scope, granted, grants::unix_millis())?;
        (updated, store.list())
    };
    if !granted {
        let trimmed = plugin_id.trim();
        let mut state = monitor_state().lock().unwrap_or_else(PoisonError::into_inner);
        match scope {
            PointerScope::Region => {
                state.regions.remove(trimmed);
            }
            PointerScope::Global => {
                state.globals.remove(trimmed);
            }
        }
        drop(state);
        emit_active_watchers();
    }
    emit_grants_changed(&app, &all);
    Ok(updated)
}

#[tauri::command]
pub fn revoke_plugin_pointer_grants(
    app: AppHandle,
    window: WebviewWindow,
    plugin_id: String,
) -> Result<bool, String> {
    grants::authorize_grant_window(window.label(), false)?;
    let trimmed = plugin_id.trim();
    let (cleared, all) = {
        let mut store = grants_store().lock().unwrap_or_else(PoisonError::into_inner);
        let cleared = store.clear(trimmed, grants::unix_millis())?;
        (cleared, store.list())
    };
    {
        let mut state = monitor_state().lock().unwrap_or_else(PoisonError::into_inner);
        state.regions.remove(trimmed);
        state.globals.remove(trimmed);
    }
    emit_active_watchers();
    if cleared {
        emit_grants_changed(&app, &all);
    }
    Ok(cleared)
}

#[tauri::command]
pub fn get_plugin_pointer_audit(window: WebviewWindow) -> Result<Vec<PointerAuditEntry>, String> {
    grants::authorize_read_window(window.label(), true)?;
    let store = grants_store().lock().unwrap_or_else(PoisonError::into_inner);
    Ok(store.audit())
}

#[tauri::command]
pub fn get_active_pointer_watchers(window: WebviewWindow) -> Result<Vec<ActivePointerWatcher>, String> {
    grants::authorize_read_window(window.label(), false)?;
    let state = monitor_state().lock().unwrap_or_else(PoisonError::into_inner);
    Ok(state.active_watchers())
}

#[host_service("pointerMonitor.grantStatus")]
fn host_grant_status(plugin_id: String) -> Result<HostPointerGrantStatus, ServeError> {
    let plugin_id = require_plugin_id(&plugin_id)?;
    let store = grants_store().lock().unwrap_or_else(PoisonError::into_inner);
    let [region, global] = store.scopes_of(plugin_id);
    Ok(HostPointerGrantStatus {
        region,
        global,
        os_ready: true,
    })
}

#[host_service("pointerMonitor.setRegions")]
fn host_set_regions(
    plugin_id: String,
    regions: Vec<HostPointerRegionSpec>,
) -> Result<HostPointerSetRegionsResult, ServeError> {
    let plugin_id = require_plugin_id(&plugin_id)?;
    if regions.len() > MAX_REGIONS_PER_PLUGIN {
        return Err(ServeError::bad_params(
            "pointerMonitor.setRegions",
            format!("at most {MAX_REGIONS_PER_PLUGIN} regions per plugin"),
        ));
    }
    if !regions.is_empty() {
        require_grant(plugin_id, PointerScope::Region, "setRegions")?;
    }
    let mut parsed = Vec::with_capacity(regions.len());
    for spec in regions {
        parsed.push(TrackedRegion::from_spec(spec)?);
    }
    let count = parsed.len();
    {
        let mut state = monitor_state().lock().unwrap_or_else(PoisonError::into_inner);
        if parsed.is_empty() {
            state.regions.remove(plugin_id);
        } else {
            state.regions.insert(plugin_id.to_owned(), parsed);
        }
    }
    if count > 0 {
        ensure_worker_started();
    }
    emit_active_watchers();
    Ok(HostPointerSetRegionsResult { count })
}

#[host_service("pointerMonitor.subscribe")]
fn host_subscribe(
    plugin_id: String,
    throttle_ms: Option<u64>,
) -> Result<HostPointerSubscribeResult, ServeError> {
    let plugin_id = require_plugin_id(&plugin_id)?;
    require_grant(plugin_id, PointerScope::Global, "subscribe")?;
    let clamped = throttle_ms.unwrap_or(MIN_THROTTLE_MS).clamp(MIN_THROTTLE_MS, MAX_THROTTLE_MS);
    {
        let mut state = monitor_state().lock().unwrap_or_else(PoisonError::into_inner);
        state.globals.insert(
            plugin_id.to_owned(),
            GlobalSub {
                throttle_ms: clamped,
                last_sent_ms: 0,
                last_point: None,
            },
        );
    }
    {
        let mut store = grants_store().lock().unwrap_or_else(PoisonError::into_inner);
        store.record_audit(PointerAuditEntry {
            at: grants::unix_millis(),
            plugin_id: plugin_id.to_owned(),
            scope: PointerScope::Global,
            action: "subscribe".to_owned(),
            outcome: PointerAuditOutcome::Succeeded,
        });
    }
    ensure_worker_started();
    emit_active_watchers();
    Ok(HostPointerSubscribeResult {
        active: true,
        throttle_ms: clamped,
    })
}

#[host_service("pointerMonitor.unsubscribe")]
fn host_unsubscribe(plugin_id: String) -> Result<HostPointerClearResult, ServeError> {
    let plugin_id = require_plugin_id(&plugin_id)?;
    let removed = {
        let mut state = monitor_state().lock().unwrap_or_else(PoisonError::into_inner);
        state.globals.remove(plugin_id).is_some()
    };
    if removed {
        emit_active_watchers();
    }
    Ok(HostPointerClearResult { cleared: removed })
}

#[host_service("pointerMonitor.releasePlugin")]
fn host_release_plugin(plugin_id: String) -> Result<HostPointerClearResult, ServeError> {
    let trimmed = plugin_id.trim();
    if trimmed.is_empty() {
        return Ok(HostPointerClearResult { cleared: false });
    }
    let removed = {
        let mut state = monitor_state().lock().unwrap_or_else(PoisonError::into_inner);
        let r = state.regions.remove(trimmed).is_some();
        let g = state.globals.remove(trimmed).is_some();
        r || g
    };
    if removed {
        emit_active_watchers();
    }
    Ok(HostPointerClearResult { cleared: removed })
}

#[host_service("pointerMonitor.clearGrant")]
fn host_clear_grant(plugin_id: String) -> Result<HostPointerClearResult, ServeError> {
    let trimmed = plugin_id.trim();
    if trimmed.is_empty() {
        return Ok(HostPointerClearResult { cleared: false });
    }
    let (cleared, all) = {
        let mut store = grants_store().lock().unwrap_or_else(PoisonError::into_inner);
        let cleared = store
            .clear(trimmed, grants::unix_millis())
            .map_err(|error| ServeError::new("failed", error))?;
        (cleared, store.list())
    };
    {
        let mut state = monitor_state().lock().unwrap_or_else(PoisonError::into_inner);
        state.regions.remove(trimmed);
        state.globals.remove(trimmed);
    }
    emit_active_watchers();
    if cleared {
        if let Some(app) = APP.get() {
            emit_grants_changed(app, &all);
        }
    }
    Ok(HostPointerClearResult { cleared })
}
