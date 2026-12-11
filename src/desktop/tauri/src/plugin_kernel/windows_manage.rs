use std::{
    collections::{BTreeMap, VecDeque},
    sync::{mpsc, Mutex, OnceLock, PoisonError},
    time::Duration,
};

use plugin_base::{host_service, ServeError};
use serde::Serialize;
use tauri::AppHandle;

#[cfg(target_os = "macos")]
use crate::macos::managed_windows as native;
#[cfg(windows)]
use crate::win32::managed_windows as native;

use super::system_control::with_grants;
use super::system_control_grants::{
    unix_millis, valid_plugin_id, GrantStore, SystemControlAuditEntry, SystemControlAuditOutcome, SystemControlScope,
    RATE_LIMIT_WINDOW_MS,
};
use super::windows_manage_layout::{
    arrange, display_at_point, display_of, is_protected, logical_display, managed_window, pick_display, snap_rect, to_logical,
    to_native, ManagedRect, ManagedWindow, ManagedWindowList, NativeDisplay, NativeWindowInfo, SnapLayout,
};

pub(crate) const READ_RATE_LIMIT_MAX: usize = 30;
pub(crate) const WRITE_RATE_LIMIT_MAX: usize = 20;
const MAIN_THREAD_TIMEOUT: Duration = Duration::from_secs(2);
const MAX_EXTENT: f64 = 100_000.0;

#[derive(Debug, Clone, PartialEq, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
#[cfg_attr(test, ts(rename_all = "camelCase"))]
pub(crate) struct HostWindowsPermissions {
    pub(crate) read: bool,
    pub(crate) write: bool,
    pub(crate) os_ready: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum GateError {
    Forbidden,
    PermissionDenied,
    RateLimited,
}

#[derive(Debug, Default)]
pub(crate) struct WindowsRates {
    calls: BTreeMap<(String, bool), VecDeque<i64>>,
}

impl WindowsRates {
    pub(crate) const fn new() -> Self {
        Self { calls: BTreeMap::new() }
    }

    fn allow(&mut self, plugin_id: &str, write: bool, now_ms: i64) -> bool {
        let limit = if write { WRITE_RATE_LIMIT_MAX } else { READ_RATE_LIMIT_MAX };
        let cutoff = now_ms.saturating_sub(RATE_LIMIT_WINDOW_MS);
        let window = self.calls.entry((plugin_id.to_owned(), write)).or_default();
        while window.front().is_some_and(|at| *at < cutoff) {
            window.pop_front();
        }
        if window.len() >= limit {
            return false;
        }
        window.push_back(now_ms);
        true
    }
}

pub(crate) struct Gate<'a> {
    pub(crate) plugin_id: &'a str,
    pub(crate) restricted: bool,
    pub(crate) write: bool,
    pub(crate) action: &'a str,
    pub(crate) target: Option<&'a str>,
}

fn scope_of(write: bool) -> SystemControlScope {
    if write {
        SystemControlScope::WindowsWrite
    } else {
        SystemControlScope::WindowsRead
    }
}

fn audit(store: &mut GrantStore, gate: &Gate, now_ms: i64, outcome: SystemControlAuditOutcome) {
    store.record_audit(SystemControlAuditEntry {
        at: now_ms,
        plugin_id: gate.plugin_id.to_owned(),
        scope: scope_of(gate.write),
        action: gate.action.to_owned(),
        outcome,
        target: gate.target.map(str::to_owned),
    });
}

pub(crate) fn check_gate(store: &mut GrantStore, rates: &mut WindowsRates, gate: &Gate, now_ms: i64) -> Result<(), GateError> {
    if gate.restricted {
        audit(store, gate, now_ms, SystemControlAuditOutcome::Denied);
        return Err(GateError::Forbidden);
    }
    let read = store.has_scope(gate.plugin_id, SystemControlScope::WindowsRead);
    let write = store.has_scope(gate.plugin_id, SystemControlScope::WindowsWrite);
    if !read || (gate.write && !write) {
        audit(store, gate, now_ms, SystemControlAuditOutcome::Denied);
        return Err(GateError::PermissionDenied);
    }
    if !rates.allow(gate.plugin_id, gate.write, now_ms) {
        audit(store, gate, now_ms, SystemControlAuditOutcome::RateLimited);
        return Err(GateError::RateLimited);
    }
    Ok(())
}

type MainJob = Box<dyn FnOnce() + Send>;
type MainRunner = Box<dyn Fn(MainJob) -> bool + Send + Sync>;

static ON_MAIN: OnceLock<MainRunner> = OnceLock::new();
static RATES: Mutex<WindowsRates> = Mutex::new(WindowsRates::new());

pub(super) fn init(app: &AppHandle) {
    let app = app.clone();
    let _ = ON_MAIN.set(Box::new(move |job: MainJob| app.run_on_main_thread(job).is_ok()));
}

fn gate_error(error: GateError) -> ServeError {
    match error {
        GateError::Forbidden => ServeError::new(
            "forbidden",
            "A plugin installed by hand cannot manage windows; install it from the market or trust it on the plugins page.",
        ),
        GateError::PermissionDenied => ServeError::new(
            "permission-denied",
            "User has not granted window management to this plugin in plugin details.",
        ),
        GateError::RateLimited => ServeError::new("rate-limited", "Too many window management requests from this plugin in a short period."),
    }
}

fn pass_gate(gate: &Gate) -> Result<(), ServeError> {
    let now_ms = unix_millis();
    let mut rates = RATES.lock().unwrap_or_else(PoisonError::into_inner);
    with_grants(|store| check_gate(store, &mut rates, gate, now_ms)).map_err(gate_error)
}

fn record(gate: &Gate, outcome: SystemControlAuditOutcome) {
    with_grants(|store| audit(store, gate, unix_millis(), outcome));
}

fn require_plugin_id(plugin_id: &str) -> Result<&str, ServeError> {
    let trimmed = plugin_id.trim();
    if valid_plugin_id(trimmed) {
        Ok(trimmed)
    } else {
        Err(ServeError::new("forbidden", "A valid plugin id is required."))
    }
}

fn parse_id(id: &str) -> Result<u64, ServeError> {
    id.trim()
        .parse::<u64>()
        .ok()
        .filter(|value| *value != 0)
        .ok_or_else(|| ServeError::new("bad-params", "Window id must be an id from list()."))
}

fn require_finite(value: f64, name: &str) -> Result<f64, ServeError> {
    if value.is_finite() && value.abs() <= MAX_EXTENT {
        Ok(value)
    } else {
        Err(ServeError::new("bad-params", format!("{name} must be a finite number of logical pixels.")))
    }
}

fn require_extent(value: f64, name: &str) -> Result<f64, ServeError> {
    let value = require_finite(value, name)?;
    if value >= 1.0 {
        Ok(value)
    } else {
        Err(ServeError::new("bad-params", format!("{name} must be at least 1 logical pixel.")))
    }
}

fn displays() -> Vec<NativeDisplay> {
    let mut list = read_displays();
    arrange(&mut list);
    list
}

fn read_displays() -> Vec<NativeDisplay> {
    if let Some(run) = ON_MAIN.get() {
        let (sender, receiver) = mpsc::channel();
        if run(Box::new(move || {
            let _ = sender.send(native::displays());
        })) {
            if let Ok(list) = receiver.recv_timeout(MAIN_THREAD_TIMEOUT) {
                return list;
            }
        }
    }
    native::displays()
}

fn require_os_ready() -> Result<(), ServeError> {
    if native::os_ready() {
        Ok(())
    } else {
        Err(ServeError::new(
            "not-ready",
            "Fuyu needs the system accessibility permission to manage other apps' windows.",
        ))
    }
}

fn target_window(id: u64) -> Result<NativeWindowInfo, ServeError> {
    let window = native::window(id).ok_or_else(|| ServeError::new("not-found", "That window is no longer open."))?;
    if is_protected(&window, std::process::id()) {
        return Err(ServeError::new("protected", "Fuyu's own windows and system windows cannot be managed."));
    }
    Ok(window)
}

fn refreshed(id: u64, fallback: &NativeWindowInfo) -> ManagedWindow {
    let displays = displays();
    let window = native::window(id).unwrap_or_else(|| fallback.clone());
    managed_window(&window, &displays)
}

fn apply_frame(id: u64, frame: ManagedRect) -> Result<(), String> {
    native::set_frame(id, frame)?;
    let landed = native::window(id).is_some_and(|window| window.frame.same_as(&frame));
    if !landed {
        native::set_frame(id, frame)?;
    }
    Ok(())
}

fn write_call(
    plugin_id: &str,
    restricted: Option<bool>,
    id: &str,
    action: &str,
    run: impl FnOnce(&NativeWindowInfo, &[NativeDisplay]) -> Result<(), String>,
) -> Result<ManagedWindow, ServeError> {
    let plugin_id = require_plugin_id(plugin_id)?;
    let id = parse_id(id)?;
    require_os_ready()?;
    let lookup = target_window(id);
    let target = lookup.as_ref().ok().map(|window| window.app.clone());
    let gate = Gate { plugin_id, restricted: restricted.unwrap_or(false), write: true, action, target: target.as_deref() };
    if let Err(error) = &lookup {
        if error.code == "protected" {
            record(&gate, SystemControlAuditOutcome::Denied);
        }
    }
    let window = lookup?;
    pass_gate(&gate)?;
    let displays = displays();
    match run(&window, &displays) {
        Ok(()) => {
            record(&gate, SystemControlAuditOutcome::Succeeded);
            Ok(refreshed(id, &window))
        }
        Err(error) => {
            record(&gate, SystemControlAuditOutcome::Failed);
            Err(ServeError::new("failed", error))
        }
    }
}

fn current_display(window: &NativeWindowInfo, displays: &[NativeDisplay]) -> Result<usize, String> {
    display_of(displays, &window.frame).ok_or_else(|| "No display was found.".to_owned())
}

#[host_service("windowsManage.permissions")]
fn host_permissions(plugin_id: String) -> Result<HostWindowsPermissions, ServeError> {
    let plugin_id = require_plugin_id(&plugin_id)?;
    let (read, write) = with_grants(|store| {
        (
            store.has_scope(plugin_id, SystemControlScope::WindowsRead),
            store.has_scope(plugin_id, SystemControlScope::WindowsWrite),
        )
    });
    Ok(HostWindowsPermissions { read, write, os_ready: native::os_ready() })
}

#[host_service("windowsManage.list", timeout_ms = 10_000)]
fn host_list(plugin_id: String, restricted: Option<bool>, include_minimized: Option<bool>) -> Result<ManagedWindowList, ServeError> {
    let plugin_id = require_plugin_id(&plugin_id)?;
    let gate = Gate { plugin_id, restricted: restricted.unwrap_or(false), write: false, action: "list", target: None };
    pass_gate(&gate)?;
    let include_minimized = include_minimized.unwrap_or(false);
    let displays = displays();
    let own = std::process::id();
    let windows = native::windows(include_minimized)
        .iter()
        .filter(|window| include_minimized || !window.minimized)
        .filter(|window| !is_protected(window, own))
        .map(|window| managed_window(window, &displays))
        .collect();
    record(&gate, SystemControlAuditOutcome::Succeeded);
    Ok(ManagedWindowList { windows, displays: displays.iter().map(logical_display).collect(), at: unix_millis() })
}

#[host_service("windowsManage.focus")]
fn host_focus(plugin_id: String, restricted: Option<bool>, id: String) -> Result<ManagedWindow, ServeError> {
    write_call(&plugin_id, restricted, &id, "focus", |window, _| native::focus(window.id))
}

#[host_service("windowsManage.minimize")]
fn host_minimize(plugin_id: String, restricted: Option<bool>, id: String) -> Result<ManagedWindow, ServeError> {
    write_call(&plugin_id, restricted, &id, "minimize", |window, _| native::minimize(window.id)).map(|mut window| {
        window.minimized = true;
        window.focused = false;
        window
    })
}

#[host_service("windowsManage.move")]
fn host_move(plugin_id: String, restricted: Option<bool>, id: String, x: f64, y: f64) -> Result<ManagedWindow, ServeError> {
    let (x, y) = (require_finite(x, "x")?, require_finite(y, "y")?);
    write_call(&plugin_id, restricted, &id, "move", |window, displays| {
        let current = current_display(window, displays)?;
        let target = display_at_point(displays, current, x, y).unwrap_or(current);
        let size = to_logical(&displays[current], &window.frame);
        let frame = to_native(&displays[target], &ManagedRect::new(x, y, size.width, size.height));
        apply_frame(window.id, frame)
    })
}

#[host_service("windowsManage.resize")]
fn host_resize(plugin_id: String, restricted: Option<bool>, id: String, width: f64, height: f64) -> Result<ManagedWindow, ServeError> {
    let (width, height) = (require_extent(width, "width")?, require_extent(height, "height")?);
    write_call(&plugin_id, restricted, &id, "resize", |window, displays| {
        let current = current_display(window, displays)?;
        let rect = to_logical(&displays[current], &window.frame);
        let frame = to_native(&displays[current], &ManagedRect::new(rect.x, rect.y, width, height));
        apply_frame(window.id, frame)
    })
}

#[host_service("windowsManage.snap")]
fn host_snap(
    plugin_id: String,
    restricted: Option<bool>,
    id: String,
    layout: String,
    display: Option<String>,
) -> Result<ManagedWindow, ServeError> {
    let layout = SnapLayout::parse(layout.trim()).ok_or_else(|| ServeError::new("bad-params", "Unknown snap layout."))?;
    let display = display.unwrap_or_default();
    let probe = displays();
    if !matches!(display.as_str(), "" | "current" | "next" | "previous") && !probe.iter().any(|item| item.id == display) {
        return Err(ServeError::new("bad-params", "Unknown display id."));
    }
    write_call(&plugin_id, restricted, &id, "snap", |window, displays| {
        let current = current_display(window, displays)?;
        let target = pick_display(displays, current, &display).ok_or_else(|| "The display is gone.".to_owned())?;
        let work = logical_display(&displays[target]).work_area;
        let rect = to_logical(&displays[current], &window.frame);
        let frame = to_native(&displays[target], &snap_rect(&work, layout, &rect));
        apply_frame(window.id, frame)
    })
}

#[cfg(test)]
#[path = "windows_manage_tests.rs"]
mod tests;
