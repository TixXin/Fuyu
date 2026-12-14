use std::sync::{Mutex, OnceLock, PoisonError};

use plugin_base::{host_service, ServeError};
use serde::Serialize;
use tauri::{AppHandle, Emitter, Manager, WebviewWindow};

use super::mobile_surface_grants::{
    self as grants, CallSite, CheckError, MobileGrantStore, MobileSurfaceAuditEntry, MobileSurfaceAuditOutcome,
    MobileSurfaceGrant, MobileSurfaceLevel, MobileSurfaceRateBucket,
};
use super::system_control_grants::unix_millis;

const HOST_CHANGED_EVENT: &str = "mobileSurface.changed";

#[derive(Debug, Clone, PartialEq, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub(crate) struct HostMobileGrants {
    pub(super) grants: Vec<MobileSurfaceGrant>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub(crate) struct HostMobileAudit {
    pub(super) entries: Vec<MobileSurfaceAuditEntry>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub(crate) struct HostMobileAuthorized {
    pub(super) allowed: bool,
}

static APP: OnceLock<AppHandle> = OnceLock::new();
static GRANTS: OnceLock<Mutex<MobileGrantStore>> = OnceLock::new();

fn grants_path(app: Option<&AppHandle>) -> std::path::PathBuf {
    app.and_then(|app| crate::home_dir::fuyu_home(app.path()).ok())
        .map(|home| home.join(grants::GRANTS_FILE_NAME))
        .unwrap_or_else(|| std::env::temp_dir().join(grants::GRANTS_FILE_NAME))
}

pub(super) fn init(app: &AppHandle) {
    let _ = APP.set(app.clone());
    let _ = GRANTS.set(Mutex::new(MobileGrantStore::load(grants_path(Some(app)))));
}

fn store() -> &'static Mutex<MobileGrantStore> {
    GRANTS.get_or_init(|| Mutex::new(MobileGrantStore::load(grants_path(APP.get()))))
}

fn broadcast(list: &[MobileSurfaceGrant]) {
    if let Some(app) = APP.get() {
        let _ = app.emit(grants::GRANTS_CHANGED_EVENT, list);
    }
    super::emit_to_host(HOST_CHANGED_EVENT, serde_json::json!({ "grants": list }));
}

fn require_owner(plugin_id: &str) -> Result<&str, ServeError> {
    let trimmed = plugin_id.trim();
    if grants::valid_surface_owner(trimmed) {
        Ok(trimmed)
    } else {
        Err(ServeError::new("bad-params", "A valid plugin id is required."))
    }
}

#[tauri::command]
pub fn get_mobile_surface_grants(window: WebviewWindow) -> Result<Vec<MobileSurfaceGrant>, String> {
    grants::authorize_read_window(window.label())?;
    Ok(store().lock().unwrap_or_else(PoisonError::into_inner).list())
}

#[tauri::command]
pub fn set_mobile_surface_grant(
    window: WebviewWindow,
    plugin_id: String,
    level: MobileSurfaceLevel,
    granted: bool,
) -> Result<MobileSurfaceGrant, String> {
    grants::authorize_grant_window(window.label(), granted)?;
    let (updated, all) = {
        let mut store = store().lock().unwrap_or_else(PoisonError::into_inner);
        let updated = store.set_level(&plugin_id, level, granted, unix_millis())?;
        (updated, store.list())
    };
    broadcast(&all);
    Ok(updated)
}

#[tauri::command]
pub fn revoke_mobile_surface_grants(window: WebviewWindow, plugin_id: String) -> Result<bool, String> {
    grants::authorize_grant_window(window.label(), false)?;
    let (cleared, all) = {
        let mut store = store().lock().unwrap_or_else(PoisonError::into_inner);
        let cleared = store.revoke_all(&plugin_id, unix_millis())?;
        (cleared, store.list())
    };
    if cleared {
        broadcast(&all);
    }
    Ok(cleared)
}

#[tauri::command]
pub fn get_mobile_surface_audit(window: WebviewWindow) -> Result<Vec<MobileSurfaceAuditEntry>, String> {
    grants::authorize_read_window(window.label())?;
    Ok(store().lock().unwrap_or_else(PoisonError::into_inner).audit())
}

#[host_service("mobileSurface.grants")]
fn host_grants() -> Result<HostMobileGrants, ServeError> {
    Ok(HostMobileGrants {
        grants: store().lock().unwrap_or_else(PoisonError::into_inner).list(),
    })
}

#[host_service("mobileSurface.audit")]
fn host_audit() -> Result<HostMobileAudit, ServeError> {
    Ok(HostMobileAudit {
        entries: store().lock().unwrap_or_else(PoisonError::into_inner).audit(),
    })
}

#[host_service("mobileSurface.authorize")]
fn host_authorize(
    plugin_id: String,
    device: String,
    level: MobileSurfaceLevel,
    method: String,
    bucket: Option<MobileSurfaceRateBucket>,
    device_id: Option<String>,
) -> Result<HostMobileAuthorized, ServeError> {
    let plugin_id = require_owner(&plugin_id)?;
    let call = CallSite {
        plugin_id,
        device: &device,
        device_id: device_id.as_deref(),
        level,
        method: &method,
    };
    let mut store = store().lock().unwrap_or_else(PoisonError::into_inner);
    store.check(&call, bucket, unix_millis()).map_err(|error| match error {
        CheckError::PermissionDenied => ServeError::new(
            "permission-denied",
            "This plugin has not been allowed on the phone at this level. Allow it in Fuyu settings on the computer.",
        ),
        CheckError::RateLimited => ServeError::new("rate-limited", "Too many requests from this phone in a short period."),
    })?;
    Ok(HostMobileAuthorized { allowed: true })
}

#[host_service("mobileSurface.record")]
fn host_record(
    plugin_id: String,
    device: String,
    level: MobileSurfaceLevel,
    method: String,
    outcome: MobileSurfaceAuditOutcome,
    device_id: Option<String>,
) -> Result<HostMobileAuthorized, ServeError> {
    let plugin_id = require_owner(&plugin_id)?;
    if level == MobileSurfaceLevel::Read {
        return Ok(HostMobileAuthorized { allowed: true });
    }
    let call = CallSite {
        plugin_id,
        device: &device,
        device_id: device_id.as_deref(),
        level,
        method: &method,
    };
    store().lock().unwrap_or_else(PoisonError::into_inner).record(&call, outcome, unix_millis());
    Ok(HostMobileAuthorized { allowed: true })
}

#[host_service("mobileSurface.revoke")]
fn host_revoke(plugin_id: String, level: MobileSurfaceLevel) -> Result<HostMobileGrants, ServeError> {
    let plugin_id = require_owner(&plugin_id)?;
    let all = {
        let mut store = store().lock().unwrap_or_else(PoisonError::into_inner);
        if store.allows(plugin_id, level) {
            store
                .set_level(plugin_id, level, false, unix_millis())
                .map_err(|error| ServeError::new("failed", error))?;
        }
        store.list()
    };
    broadcast(&all);
    Ok(HostMobileGrants { grants: all })
}
