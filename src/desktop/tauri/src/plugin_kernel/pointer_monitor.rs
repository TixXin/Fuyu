use std::{
    collections::BTreeMap,
    sync::{
        atomic::{AtomicBool, Ordering},
        Mutex, OnceLock, PoisonError,
    },
    thread,
    time::Duration,
};

use plugin_base::{host_service, ServeError};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use tauri::{AppHandle, Emitter, Manager, WebviewWindow};

use super::pointer_grants::{
    self as grants, PluginPointerGrant, PointerAuditEntry, PointerAuditOutcome, PointerGrantStore,
    PointerScope,
};

const HOST_EVENT: &str = "pointerMonitor.event";
pub(crate) const MAX_REGIONS_PER_PLUGIN: usize = 8;
pub(crate) const MIN_THROTTLE_MS: u64 = 33;
pub(crate) const MAX_THROTTLE_MS: u64 = 2_000;
const MAX_DELAY_MS: u64 = 5_000;
const POLL_INTERVAL_MS: u64 = 33;
const PRIVACY_CHECK_EVERY: u32 = 8;

#[derive(Debug, Clone, PartialEq, Deserialize, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
#[cfg_attr(test, ts(rename_all = "camelCase"))]
pub(crate) struct HostPointerRegionSpec {
    pub id: String,
    pub x: f64,
    pub y: f64,
    pub width: f64,
    pub height: f64,
    #[serde(default)]
    #[cfg_attr(test, ts(optional = nullable, type = "number | null"))]
    pub enter_delay_ms: Option<u64>,
    #[serde(default)]
    #[cfg_attr(test, ts(optional = nullable, type = "number | null"))]
    pub leave_delay_ms: Option<u64>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
#[cfg_attr(test, ts(rename_all = "camelCase"))]
pub(crate) struct HostPointerGrantStatus {
    pub region: bool,
    pub global: bool,
    pub os_ready: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
#[cfg_attr(test, ts(rename_all = "camelCase"))]
pub(crate) struct HostPointerSetRegionsResult {
    pub count: usize,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
#[cfg_attr(test, ts(rename_all = "camelCase"))]
pub(crate) struct HostPointerSubscribeResult {
    pub active: bool,
    #[cfg_attr(test, ts(type = "number"))]
    pub throttle_ms: u64,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
#[cfg_attr(test, ts(rename_all = "camelCase"))]
pub(crate) struct HostPointerClearResult {
    pub cleared: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ActivePointerWatcher {
    pub plugin_id: String,
    pub region_count: usize,
    pub global: bool,
}

#[derive(Debug, Clone)]
pub(super) struct TrackedRegion {
    pub id: String,
    pub x: f64,
    pub y: f64,
    pub width: f64,
    pub height: f64,
    pub enter_delay_ms: u64,
    pub leave_delay_ms: u64,
    pub inside: bool,
    pub pending_since_ms: Option<i64>,
    pub pending_inside: bool,
}

impl TrackedRegion {
    pub(super) fn from_spec(spec: HostPointerRegionSpec) -> Result<Self, ServeError> {
        let id = spec.id.trim().to_owned();
        if id.is_empty() || id.len() > 64 {
            return Err(ServeError::bad_params("pointerMonitor.setRegions", "region id must be 1..=64 chars"));
        }
        if !spec.x.is_finite() || !spec.y.is_finite() || !spec.width.is_finite() || !spec.height.is_finite() {
            return Err(ServeError::bad_params("pointerMonitor.setRegions", "region coordinates must be finite"));
        }
        if spec.width <= 0.0 || spec.height <= 0.0 {
            return Err(ServeError::bad_params("pointerMonitor.setRegions", "region width and height must be positive"));
        }
        Ok(Self {
            id,
            x: spec.x,
            y: spec.y,
            width: spec.width,
            height: spec.height,
            enter_delay_ms: spec.enter_delay_ms.unwrap_or(0).min(MAX_DELAY_MS),
            leave_delay_ms: spec.leave_delay_ms.unwrap_or(0).min(MAX_DELAY_MS),
            inside: false,
            pending_since_ms: None,
            pending_inside: false,
        })
    }

    pub(super) fn contains(&self, px: f64, py: f64) -> bool {
        px >= self.x && px < self.x + self.width && py >= self.y && py < self.y + self.height
    }

    pub(super) fn step(&mut self, px: f64, py: f64, now_ms: i64) -> Option<bool> {
        let hit = self.contains(px, py);
        if hit == self.inside {
            self.pending_since_ms = None;
            return None;
        }
        let delay = if hit { self.enter_delay_ms } else { self.leave_delay_ms } as i64;
        if delay <= 0 {
            self.inside = hit;
            self.pending_since_ms = None;
            return Some(hit);
        }
        match self.pending_since_ms {
            Some(since) if self.pending_inside == hit => {
                if now_ms.saturating_sub(since) >= delay {
                    self.inside = hit;
                    self.pending_since_ms = None;
                    Some(hit)
                } else {
                    None
                }
            }
            _ => {
                self.pending_since_ms = Some(now_ms);
                self.pending_inside = hit;
                None
            }
        }
    }
}

#[derive(Debug, Clone)]
pub(super) struct GlobalSub {
    pub throttle_ms: u64,
    pub last_sent_ms: i64,
    pub last_point: Option<(f64, f64)>,
}

#[derive(Debug, Default)]
pub(super) struct MonitorState {
    pub regions: BTreeMap<String, Vec<TrackedRegion>>,
    pub globals: BTreeMap<String, GlobalSub>,
    pub paused_reason: Option<String>,
}

impl MonitorState {
    pub(super) fn is_empty(&self) -> bool {
        self.regions.is_empty() && self.globals.is_empty()
    }

    pub(super) fn active_watchers(&self) -> Vec<ActivePointerWatcher> {
        let mut map: BTreeMap<String, (usize, bool)> = BTreeMap::new();
        for (plugin_id, list) in &self.regions {
            if !list.is_empty() {
                map.entry(plugin_id.clone()).or_default().0 = list.len();
            }
        }
        for plugin_id in self.globals.keys() {
            map.entry(plugin_id.clone()).or_default().1 = true;
        }
        map.into_iter()
            .map(|(plugin_id, (region_count, global))| ActivePointerWatcher {
                plugin_id,
                region_count,
                global,
            })
            .collect()
    }

    pub(super) fn step(
        &mut self,
        cursor: Option<(f64, f64)>,
        now_ms: i64,
        pause_reason: Option<&str>,
    ) -> Vec<Value> {
        let mut events = Vec::new();
        let next_pause = pause_reason.map(str::to_owned);
        if next_pause != self.paused_reason {
            let paused = next_pause.is_some();
            let reason = next_pause.clone();
            self.paused_reason = next_pause;
            let targets: Vec<String> = self.active_watchers().into_iter().map(|w| w.plugin_id).collect();
            for plugin_id in targets {
                events.push(json!({
                    "pluginId": plugin_id,
                    "kind": "paused",
                    "data": { "paused": paused, "reason": reason },
                }));
            }
        }
        if self.paused_reason.is_some() {
            return events;
        }
        let Some((px, py)) = cursor else {
            return events;
        };
        for (plugin_id, list) in &mut self.regions {
            for region in list.iter_mut() {
                if let Some(entered) = region.step(px, py, now_ms) {
                    events.push(json!({
                        "pluginId": plugin_id,
                        "kind": if entered { "regionEnter" } else { "regionLeave" },
                        "data": { "regionId": region.id, "x": px, "y": py, "at": now_ms },
                    }));
                }
            }
        }
        for (plugin_id, sub) in &mut self.globals {
            let moved = sub.last_point.is_none_or(|(lx, ly)| (lx - px).abs() >= 0.5 || (ly - py).abs() >= 0.5);
            let due = now_ms.saturating_sub(sub.last_sent_ms) >= sub.throttle_ms as i64;
            if moved && due {
                sub.last_sent_ms = now_ms;
                sub.last_point = Some((px, py));
                events.push(json!({
                    "pluginId": plugin_id,
                    "kind": "move",
                    "data": { "x": px, "y": py, "at": now_ms },
                }));
            }
        }
        events
    }
}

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
    let _ = app.emit_to(crate::island::WINDOW_LABEL, grants::GRANTS_CHANGED_EVENT, list);
}

fn emit_active_watchers() {
    let Some(app) = APP.get() else {
        return;
    };
    let watchers = monitor_state()
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .active_watchers();
    let _ = app.emit_to(crate::island::WINDOW_LABEL, grants::ACTIVE_WATCHERS_EVENT, &watchers);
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

#[cfg(test)]
#[path = "pointer_monitor_tests.rs"]
mod tests;
