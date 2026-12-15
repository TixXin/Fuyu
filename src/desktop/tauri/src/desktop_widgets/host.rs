use std::{
    path::{Path, PathBuf},
    sync::{Mutex, OnceLock, PoisonError},
};

use fuyu_kernel::{
    settings::DESKTOP_WIDGETS_KEY,
    settings_file,
};
use plugin_base::{host_service, ServeError};
use serde::Serialize;
use serde_json::Value;
use tauri::{AppHandle, Emitter, Manager, WebviewWindow};
use tauri_plugin_dialog::{DialogExt, MessageDialogButtons, MessageDialogKind};

use crate::plugin_kernel::{
    builtins,
    desktop_widgets_grants::{
        self as grants, DesktopWidgetsWriteOutcome, GrantStore, HostDesktopWidgetGrantClear,
        HostDesktopWidgetGrantStatus, HostDesktopWidgetsMutateResult, PluginDesktopWidgetGrant,
    },
    system_control_grants::{unix_millis, valid_plugin_id},
};

static APP: OnceLock<AppHandle> = OnceLock::new();
static GRANTS: OnceLock<Mutex<GrantStore>> = OnceLock::new();
static PROMPTING: Mutex<()> = Mutex::new(());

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
    pub supported: bool,
    pub open: bool,
    pub visible: bool,
    pub builtin_enabled: bool,
    pub displays: Vec<HostDesktopDisplayInfo>,
}

pub(super) fn init(app: &AppHandle) {
    let _ = APP.set(app.clone());
    let _ = GRANTS.set(Mutex::new(GrantStore::load(grants_path(Some(app)))));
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

fn grants_store() -> &'static Mutex<GrantStore> {
    GRANTS.get_or_init(|| Mutex::new(GrantStore::load(grants_path(APP.get()))))
}

fn emit_grants_changed(app: &AppHandle, list: &[PluginDesktopWidgetGrant]) {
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

fn commit_desktop_widgets(
    home: &Path,
    app: Option<&AppHandle>,
    before: Option<String>,
    after: String,
    check_cas: bool,
) -> Result<HostDesktopWidgetsMutateResult, String> {
    let writing = settings_file::lock();
    let switches = settings_file::switches_for_settings();
    let DesktopWidgetsWriteOutcome {
        conflict,
        current,
        previous,
        written,
    } = grants::mutate_desktop_widgets_unlocked(home, switches.as_ref(), before, after, check_cas)?;
    if conflict {
        return Ok(HostDesktopWidgetsMutateResult { conflict: true, current });
    }
    let Some(text) = written else {
        return Ok(HostDesktopWidgetsMutateResult { conflict: false, current });
    };
    let change = crate::kernel::settings_saved(&text);
    drop(writing);
    crate::sync::notify_local_change();
    crate::kernel::announce(change);
    if let (Some(app), Some(value)) = (app, current.as_ref()) {
        crate::settings_file::tell_a_window(
            app,
            &[(DESKTOP_WIDGETS_KEY.to_owned(), previous, Value::String(value.clone()))],
        );
        let _ = app.emit(grants::SETTINGS_CHANGED_WINDOW_EVENT, value);
    }
    Ok(HostDesktopWidgetsMutateResult { conflict: false, current })
}

#[host_service("desktopWidgets.state")]
fn host_state() -> Result<HostDesktopWidgetsState, ServeError> {
    let app = APP.get();
    let home = resolve_home(app).map_err(|message| ServeError::new("failed", message))?;
    let raw = grants::read_desktop_widgets_in(&home).map_err(|message| ServeError::new("failed", message))?;
    let builtin_enabled = builtins::is_enabled(super::PLUGIN_ID);
    if let Some(app) = app {
        let runtime_status = super::imp::status(app);
        Ok(HostDesktopWidgetsState {
            raw,
            supported: runtime_status.supported,
            open: runtime_status.open,
            visible: runtime_status.visible,
            builtin_enabled,
            displays: collect_host_displays(app),
        })
    } else {
        Ok(HostDesktopWidgetsState {
            raw,
            supported: cfg!(any(windows, target_os = "macos")),
            open: false,
            visible: false,
            builtin_enabled,
            displays: Vec::new(),
        })
    }
}

#[host_service("desktopWidgets.mutate")]
fn host_mutate(before: Option<String>, after: String) -> Result<HostDesktopWidgetsMutateResult, ServeError> {
    let app = APP.get();
    let home = resolve_home(app).map_err(|message| ServeError::new("failed", message))?;
    commit_desktop_widgets(&home, app, before, after, true)
        .map_err(|message| ServeError::new("failed", message))
}

#[host_service("desktopWidgets.grantStatus")]
fn host_grant_status(plugin_id: String) -> Result<HostDesktopWidgetGrantStatus, ServeError> {
    let plugin_id = require_plugin_id(&plugin_id)?;
    let granted = grants_store()
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .is_granted(plugin_id);
    Ok(HostDesktopWidgetGrantStatus { granted })
}

#[host_service("desktopWidgets.ensureAddGrant", timeout_ms = 60_000)]
fn host_ensure_add_grant(
    plugin_id: String,
    plugin_name: Option<String>,
    prompt: Option<bool>,
) -> Result<HostDesktopWidgetGrantStatus, ServeError> {
    let plugin_id = require_plugin_id(&plugin_id)?;
    if grants_store()
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .is_granted(plugin_id)
    {
        return Ok(HostDesktopWidgetGrantStatus { granted: true });
    }
    if !prompt.unwrap_or(false) {
        return Ok(HostDesktopWidgetGrantStatus { granted: false });
    }
    let Some(app) = APP.get() else {
        return Ok(HostDesktopWidgetGrantStatus { granted: false });
    };
    let _prompt_guard = PROMPTING.lock().unwrap_or_else(PoisonError::into_inner);
    if grants_store()
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .is_granted(plugin_id)
    {
        return Ok(HostDesktopWidgetGrantStatus { granted: true });
    }
    let locale = fuyu_kernel::plugin_kernel::main_host::current_locale();
    let display = plugin_name
        .as_deref()
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .unwrap_or(plugin_id);
    let (title, body, allow, deny) = grants::confirm_add_text(&locale, display);
    let accepted = app
        .dialog()
        .message(body)
        .title(title)
        .kind(MessageDialogKind::Info)
        .buttons(MessageDialogButtons::OkCancelCustom(allow, deny))
        .blocking_show();
    if !accepted {
        return Ok(HostDesktopWidgetGrantStatus { granted: false });
    }
    let all = {
        let mut store = grants_store().lock().unwrap_or_else(PoisonError::into_inner);
        store
            .set(plugin_id, true, unix_millis())
            .map_err(|error| ServeError::new("failed", error))?;
        store.list()
    };
    emit_grants_changed(app, &all);
    Ok(HostDesktopWidgetGrantStatus { granted: true })
}

#[host_service("desktopWidgets.clearGrant")]
fn host_clear_grant(plugin_id: String) -> Result<HostDesktopWidgetGrantClear, ServeError> {
    let trimmed = plugin_id.trim();
    if trimmed.is_empty() {
        return Ok(HostDesktopWidgetGrantClear { cleared: false });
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
    Ok(HostDesktopWidgetGrantClear { cleared })
}

#[tauri::command]
pub async fn load_desktop_widgets_settings(
    app: AppHandle,
    window: WebviewWindow,
) -> Result<Option<String>, String> {
    grants::authorize_settings_window(window.label())?;
    let home = resolve_home(Some(&app))?;
    tauri::async_runtime::spawn_blocking(move || grants::read_desktop_widgets_in(&home))
        .await
        .map_err(|error| error.to_string())?
}

#[tauri::command]
pub async fn save_desktop_widgets_settings(
    app: AppHandle,
    window: WebviewWindow,
    raw: String,
) -> Result<Option<String>, String> {
    grants::authorize_settings_window(window.label())?;
    let home = resolve_home(Some(&app))?;
    tauri::async_runtime::spawn_blocking(move || {
        commit_desktop_widgets(&home, Some(&app), None, raw, false).map(|result| result.current)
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
