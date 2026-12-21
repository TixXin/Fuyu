use std::{
    collections::BTreeMap,
    path::PathBuf,
    sync::{mpsc, Mutex, OnceLock, PoisonError},
    thread,
    time::Duration,
};

use plugin_base::{host_service, ServeError};
use serde::Serialize;
use serde_json::json;
use tauri::{AppHandle, WebviewWindow};
use tauri_plugin_dialog::{DialogExt, FilePath};

use crate::plugin_kernel::{
    desktop_widgets_grants::sanitize_plugin_display_name,
    system_control_grants::unix_millis,
};

use super::{
    host::{app_handle, require_plugin_id, resolve_home},
    media::{
        file_path_to_pathbuf, is_valid_grant_id, list_grant_for_plugin_in,
        register_grant_for_plugin_in, remove_grant_for_plugin_in, DesktopMediaGrantInfo,
        DesktopMediaMode, ALLOWED_EXTS,
    },
    prompt_dialog::prompt_parent_window,
};

const MEDIA_PICK_LIMIT: usize = 3;
const MEDIA_PICK_WINDOW_MS: i64 = 10_000;
const MEDIA_PICK_TIMEOUT_MS: i64 = 60_000;
const MEDIA_PICKED_HOST_EVENT: &str = "desktopWidgets.mediaPicked";

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub struct HostMediaPickStarted {
    #[cfg_attr(test, ts(type = "number"))]
    pub request_id: u64,
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct ActiveMediaPick {
    request_id: u64,
    plugin_id: String,
    started_at_ms: i64,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) enum BeginMediaPickOutcome {
    Started { request_id: u64 },
    AlreadyActive,
    RateLimited,
}

#[derive(Debug, Default)]
pub(super) struct MediaPickCoordinator {
    next_request_id: u64,
    active: Option<ActiveMediaPick>,
    history: BTreeMap<String, Vec<i64>>,
}

struct WatchdogHandle {
    request_id: u64,
    cancel: mpsc::Sender<()>,
}

static MEDIA_PICK_COORDINATOR: OnceLock<Mutex<MediaPickCoordinator>> = OnceLock::new();
static MEDIA_PICK_WATCHDOG: OnceLock<Mutex<Option<WatchdogHandle>>> = OnceLock::new();

fn coordinator() -> &'static Mutex<MediaPickCoordinator> {
    MEDIA_PICK_COORDINATOR.get_or_init(|| Mutex::new(MediaPickCoordinator::new()))
}

fn watchdog_slot() -> &'static Mutex<Option<WatchdogHandle>> {
    MEDIA_PICK_WATCHDOG.get_or_init(|| Mutex::new(None))
}

fn cancel_watchdog(request_id: u64) {
    let mut guard = watchdog_slot().lock().unwrap_or_else(PoisonError::into_inner);
    if guard.as_ref().is_some_and(|entry| entry.request_id == request_id) {
        if let Some(entry) = guard.take() {
            let _ = entry.cancel.send(());
        }
    }
}

pub(super) fn allow_media_pick(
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

impl MediaPickCoordinator {
    pub(super) fn new() -> Self {
        Self::default()
    }

    pub(super) fn begin(&mut self, plugin_id: &str, now_ms: i64) -> BeginMediaPickOutcome {
        if let Some(active) = &self.active {
            if now_ms.saturating_sub(active.started_at_ms) < MEDIA_PICK_TIMEOUT_MS {
                return BeginMediaPickOutcome::AlreadyActive;
            }
            self.active = None;
        }
        if !allow_media_pick(&mut self.history, plugin_id, now_ms) {
            return BeginMediaPickOutcome::RateLimited;
        }
        self.next_request_id = self.next_request_id.saturating_add(1);
        let request_id = self.next_request_id;
        self.active = Some(ActiveMediaPick {
            request_id,
            plugin_id: plugin_id.to_owned(),
            started_at_ms: now_ms,
        });
        BeginMediaPickOutcome::Started { request_id }
    }

    pub(super) fn complete(&mut self, request_id: u64) -> Option<String> {
        if self.active.as_ref().is_some_and(|item| item.request_id == request_id) {
            self.active.take().map(|item| item.plugin_id)
        } else {
            None
        }
    }

    pub(super) fn expire(&mut self, request_id: u64) -> Option<String> {
        self.complete(request_id)
    }
}

pub(super) fn media_picker_title(
    locale: &str,
    mode: DesktopMediaMode,
    plugin_id: &str,
    plugin_name: Option<&str>,
) -> String {
    let clean_id = plugin_id.trim();
    let clean_name = plugin_name.map(sanitize_plugin_display_name).unwrap_or_default();
    let label = if !clean_name.is_empty() && clean_name != clean_id {
        format!("{clean_name} ({clean_id})")
    } else {
        clean_id.to_owned()
    };
    if locale.starts_with("zh") {
        match mode {
            DesktopMediaMode::File => format!("选择图片 — 插件 {label}"),
            DesktopMediaMode::Folder => format!("选择图片文件夹 — 插件 {label}"),
        }
    } else {
        match mode {
            DesktopMediaMode::File => format!("Choose Image — Plugin {label}"),
            DesktopMediaMode::Folder => format!("Choose Image Folder — Plugin {label}"),
        }
    }
}

fn spawn_media_pick_watchdog(request_id: u64) {
    let (tx, rx) = mpsc::channel::<()>();
    {
        let mut guard = watchdog_slot().lock().unwrap_or_else(PoisonError::into_inner);
        if let Some(prev) = guard.replace(WatchdogHandle {
            request_id,
            cancel: tx,
        }) {
            let _ = prev.cancel.send(());
        }
    }
    let timeout = Duration::from_millis(MEDIA_PICK_TIMEOUT_MS as u64);
    let _ = thread::Builder::new()
        .name("fuyu-dw-media-watchdog".to_owned())
        .spawn(move || {
            if rx.recv_timeout(timeout).is_ok() {
                return;
            }
            let expired_plugin = coordinator()
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .expire(request_id);
            let Some(plugin_id) = expired_plugin else {
                return;
            };
            cancel_watchdog(request_id);
            crate::plugin_kernel::emit_to_host(
                MEDIA_PICKED_HOST_EVENT,
                json!({
                    "requestId": request_id,
                    "pluginId": plugin_id,
                    "status": "timeout",
                    "error": "Desktop media selection timed out.",
                }),
            );
        });
}

fn handle_media_dialog_result(
    request_id: u64,
    home: PathBuf,
    mode: DesktopMediaMode,
    result: Option<FilePath>,
) {
    cancel_watchdog(request_id);
    let active_plugin = coordinator()
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .complete(request_id);
    let Some(plugin_id) = active_plugin else {
        return;
    };
    let Some(selected) = result.and_then(file_path_to_pathbuf) else {
        crate::plugin_kernel::emit_to_host(
            MEDIA_PICKED_HOST_EVENT,
            json!({
                "requestId": request_id,
                "pluginId": plugin_id,
                "status": "cancelled",
            }),
        );
        return;
    };
    tauri::async_runtime::spawn_blocking(move || {
        match register_grant_for_plugin_in(&home, &plugin_id, mode, &selected) {
            Ok(grant) => {
                crate::plugin_kernel::emit_to_host(
                    MEDIA_PICKED_HOST_EVENT,
                    json!({
                        "requestId": request_id,
                        "pluginId": plugin_id,
                        "status": "ok",
                        "grant": grant,
                    }),
                );
            }
            Err(error) => {
                crate::plugin_kernel::emit_to_host(
                    MEDIA_PICKED_HOST_EVENT,
                    json!({
                        "requestId": request_id,
                        "pluginId": plugin_id,
                        "status": "error",
                        "error": error.to_string(),
                    }),
                );
            }
        }
    });
}

fn dispatch_media_picker(
    app: &AppHandle,
    parent: &WebviewWindow,
    request_id: u64,
    home: PathBuf,
    mode: DesktopMediaMode,
    title: String,
) {
    spawn_media_pick_watchdog(request_id);
    let builder = app.dialog().file().set_title(title).set_parent(parent);
    match mode {
        DesktopMediaMode::File => {
            builder
                .add_filter("Images", &ALLOWED_EXTS)
                .pick_file(move |result| {
                    handle_media_dialog_result(request_id, home, mode, result);
                });
        }
        DesktopMediaMode::Folder => {
            builder.pick_folder(move |result| {
                handle_media_dialog_result(request_id, home, mode, result);
            });
        }
    }
}

#[host_service("desktopWidgets.pickMedia")]
fn host_pick_media(
    plugin_id: String,
    plugin_name: Option<String>,
    mode: DesktopMediaMode,
) -> Result<HostMediaPickStarted, ServeError> {
    let plugin_id = require_plugin_id(&plugin_id)?;
    let Some(app) = app_handle() else {
        return Err(ServeError::new(
            "not-foreground",
            "Media selection requires an active foreground Fuyu window.",
        ));
    };
    let Some(parent) = prompt_parent_window(app) else {
        return Err(ServeError::new(
            "not-foreground",
            "Media selection requires an active foreground Fuyu window.",
        ));
    };
    let home = resolve_home(Some(app)).map_err(|message| ServeError::new("failed", message))?;
    let request_id = {
        let mut coord = coordinator().lock().unwrap_or_else(PoisonError::into_inner);
        match coord.begin(plugin_id, unix_millis()) {
            BeginMediaPickOutcome::Started { request_id } => request_id,
            BeginMediaPickOutcome::AlreadyActive => {
                return Err(ServeError::new(
                    "pending",
                    "Another desktop media picker dialog is already open.",
                ));
            }
            BeginMediaPickOutcome::RateLimited => {
                return Err(ServeError::new(
                    "rate-limited",
                    "Too many desktop media picker requests from this plugin.",
                ));
            }
        }
    };
    let locale = fuyu_kernel::plugin_kernel::main_host::current_locale();
    let title = media_picker_title(&locale, mode, plugin_id, plugin_name.as_deref());
    dispatch_media_picker(app, &parent, request_id, home, mode, title);
    Ok(HostMediaPickStarted { request_id })
}

#[host_service("desktopWidgets.listMedia")]
fn host_list_media(
    grant_id: String,
    plugin_id: String,
    is_foundation: Option<bool>,
) -> Result<DesktopMediaGrantInfo, ServeError> {
    let plugin_id = require_plugin_id(&plugin_id)?;
    if !is_valid_grant_id(&grant_id) {
        return Err(ServeError::new("bad-params", "Invalid desktop media grant id."));
    }
    let home = resolve_home(app_handle()).map_err(|message| ServeError::new("failed", message))?;
    list_grant_for_plugin_in(&home, &grant_id, Some(plugin_id), is_foundation.unwrap_or(false))
        .map_err(|error| ServeError::new("not-found", error.to_string()))
}

#[host_service("desktopWidgets.removeMedia")]
fn host_remove_media(
    grant_id: String,
    plugin_id: String,
    is_foundation: Option<bool>,
) -> Result<bool, ServeError> {
    let plugin_id = require_plugin_id(&plugin_id)?;
    if !is_valid_grant_id(&grant_id) {
        return Err(ServeError::new("bad-params", "Invalid desktop media grant id."));
    }
    let home = resolve_home(app_handle()).map_err(|message| ServeError::new("failed", message))?;
    remove_grant_for_plugin_in(&home, &grant_id, Some(plugin_id), is_foundation.unwrap_or(false))
        .map_err(|error| ServeError::new("failed", error.to_string()))
}
