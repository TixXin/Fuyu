use std::sync::{Mutex, OnceLock, PoisonError};

use plugin_base::{host_service, ServeError};
use tauri::{AppHandle, Emitter, Manager, WebviewWindow};

use fuyu_kernel::plugin_kernel::selection::{
    check_error, truncate, HostSelectionGrantClear, HostSelectionGrantStatus, HostSelectionResult,
};

use crate::translation::selection::{self as capture, Front, SelectionOrigin, SelectionRead};

use super::{
    pointer_grants::is_sensitive_app,
    pointer_monitor::foreground_app_identity,
    selection_grants::{
        self as grants, GrantStore, PluginSelectionGrant, SelectionAuditEntry, SelectionAuditOutcome,
        SelectionSource,
    },
    system_control_grants::{unix_millis, valid_plugin_id},
};

static APP: OnceLock<AppHandle> = OnceLock::new();
static GRANTS: OnceLock<Mutex<GrantStore>> = OnceLock::new();

pub(super) fn init(app: &AppHandle) {
    let _ = APP.set(app.clone());
    let _ = GRANTS.set(Mutex::new(GrantStore::load(grants_path(Some(app)))));
}

fn grants_path(app: Option<&AppHandle>) -> std::path::PathBuf {
    app.and_then(|app| crate::home_dir::fuyu_home(app.path()).ok())
        .map(|home| home.join(grants::GRANTS_FILE_NAME))
        .unwrap_or_else(|| std::env::temp_dir().join(grants::GRANTS_FILE_NAME))
}

fn grants_store() -> &'static Mutex<GrantStore> {
    GRANTS.get_or_init(|| Mutex::new(GrantStore::load(grants_path(APP.get()))))
}

fn emit_grants_changed(app: &AppHandle, list: &[PluginSelectionGrant]) {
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

fn record(plugin_id: &str, source: Option<SelectionSource>, app: Option<String>, outcome: SelectionAuditOutcome) {
    let mut store = grants_store().lock().unwrap_or_else(PoisonError::into_inner);
    store.record(plugin_id, source, app, outcome, unix_millis());
}

fn empty(app: Option<String>) -> HostSelectionResult {
    HostSelectionResult {
        text: None,
        truncated: false,
        source: None,
        app,
        at: unix_millis(),
    }
}

#[tauri::command]
pub fn get_plugin_selection_grants(window: WebviewWindow) -> Result<Vec<PluginSelectionGrant>, String> {
    grants::authorize_read_window(window.label())?;
    let store = grants_store().lock().unwrap_or_else(PoisonError::into_inner);
    Ok(store.list())
}

#[tauri::command]
pub fn set_plugin_selection_grant(
    app: AppHandle,
    window: WebviewWindow,
    plugin_id: String,
    granted: bool,
) -> Result<Option<PluginSelectionGrant>, String> {
    grants::authorize_grant_window(window.label(), granted)?;
    let (updated, all) = {
        let mut store = grants_store().lock().unwrap_or_else(PoisonError::into_inner);
        let updated = store.set(&plugin_id, granted, unix_millis())?;
        (updated, store.list())
    };
    emit_grants_changed(&app, &all);
    Ok(updated)
}

#[tauri::command]
pub fn revoke_plugin_selection_grants(app: AppHandle, window: WebviewWindow, plugin_id: String) -> Result<bool, String> {
    grants::authorize_grant_window(window.label(), false)?;
    let (cleared, all) = {
        let mut store = grants_store().lock().unwrap_or_else(PoisonError::into_inner);
        let cleared = store.clear(&plugin_id)?;
        (cleared, store.list())
    };
    if cleared {
        emit_grants_changed(&app, &all);
    }
    Ok(cleared)
}

#[tauri::command]
pub fn get_plugin_selection_audit(window: WebviewWindow) -> Result<Vec<SelectionAuditEntry>, String> {
    grants::authorize_read_window(window.label())?;
    let store = grants_store().lock().unwrap_or_else(PoisonError::into_inner);
    Ok(store.audit())
}

#[host_service("selection.grantStatus")]
fn host_grant_status(plugin_id: String) -> Result<HostSelectionGrantStatus, ServeError> {
    let plugin_id = require_plugin_id(&plugin_id)?;
    let granted = grants_store().lock().unwrap_or_else(PoisonError::into_inner).is_granted(plugin_id);
    Ok(HostSelectionGrantStatus {
        granted,
        os_ready: capture::can_read_selection(),
    })
}

#[host_service("selection.clearGrant")]
fn host_clear_grant(plugin_id: String) -> Result<HostSelectionGrantClear, ServeError> {
    let trimmed = plugin_id.trim();
    if trimmed.is_empty() {
        return Ok(HostSelectionGrantClear { cleared: false });
    }
    let (cleared, all) = {
        let mut store = grants_store().lock().unwrap_or_else(PoisonError::into_inner);
        let cleared = store.clear(trimmed).map_err(|error| ServeError::new("failed", error))?;
        (cleared, store.list())
    };
    if cleared {
        if let Some(app) = APP.get() {
            emit_grants_changed(app, &all);
        }
    }
    Ok(HostSelectionGrantClear { cleared })
}

#[host_service("selection.get", timeout_ms = 5_000)]
fn host_get(plugin_id: String, fallback: Option<bool>) -> Result<HostSelectionResult, ServeError> {
    Ok(read_for_plugin(&plugin_id, fallback.unwrap_or(true))?.unwrap_or_else(|| empty(None)))
}

#[cfg(any(windows, target_os = "macos", test))]
pub(super) fn capture_for_hotkey(plugin_id: &str) -> Result<Option<String>, ServeError> {
    Ok(read_for_plugin(plugin_id, true)?.map(|read| read.text.unwrap_or_default()))
}

pub(crate) fn is_sensitive_app_in_front() -> bool {
    foreground_app_identity().is_some_and(|(name, id)| is_sensitive_app(Some(&name), id.as_deref()))
}

fn read_for_plugin(plugin_id: &str, fallback: bool) -> Result<Option<HostSelectionResult>, ServeError> {
    let plugin_id = require_plugin_id(plugin_id)?;
    grants_store()
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .check_read(plugin_id, unix_millis())
        .map_err(check_error)?;
    if !capture::can_read_selection() {
        record(plugin_id, None, None, SelectionAuditOutcome::Failed);
        return Err(ServeError::new(
            "not-ready",
            "Fuyu needs the Accessibility permission in System Settings to read the selected text.",
        ));
    }
    let front = Front::now();
    let identity = foreground_app_identity();
    let app = identity.as_ref().map(|(name, _)| name.clone());
    if identity.as_ref().is_some_and(|(name, id)| is_sensitive_app(Some(name), id.as_deref())) {
        record(plugin_id, None, app.clone(), SelectionAuditOutcome::Blocked);
        return Ok(Some(empty(app)));
    }
    match capture::read_selection(front, fallback, || !is_sensitive_app_in_front()) {
        SelectionRead::Text(text, origin) => {
            let source = match origin {
                SelectionOrigin::Accessibility => SelectionSource::Accessibility,
                SelectionOrigin::Clipboard => SelectionSource::Clipboard,
            };
            let (text, truncated) = truncate(text);
            record(plugin_id, Some(source), app.clone(), SelectionAuditOutcome::Succeeded);
            Ok(Some(HostSelectionResult {
                text: Some(text),
                truncated,
                source: Some(source),
                app,
                at: unix_millis(),
            }))
        }
        SelectionRead::Nothing => {
            record(plugin_id, None, app.clone(), SelectionAuditOutcome::Empty);
            Ok(Some(empty(app)))
        }
        SelectionRead::Protected => {
            record(plugin_id, None, app.clone(), SelectionAuditOutcome::Blocked);
            Ok(Some(empty(app)))
        }
        SelectionRead::Unsaved => {
            record(plugin_id, None, app.clone(), SelectionAuditOutcome::Failed);
            Ok(Some(empty(app)))
        }
        SelectionRead::Busy => {
            record(plugin_id, None, app, SelectionAuditOutcome::Failed);
            Ok(None)
        }
    }
}
