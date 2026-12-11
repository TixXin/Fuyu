use std::{
    io::Cursor,
    sync::{
        atomic::{AtomicI64, Ordering},
        Mutex, PoisonError,
    },
    time::Instant,
};

use base64::Engine;
use image::{codecs::jpeg::JpegEncoder, imageops::FilterType, RgbaImage};
use plugin_base::{host_service, ServeError};
use serde::Serialize;

use crate::computer_control::{
    clip_text,
    guards::{self, ComputerErrorCode, RefTable, RefTarget},
    Bounds, NativeAction, NativeError, NativeWindow, SnapshotLimits, DEFAULT_DEPTH, MAX_DEPTH, MAX_NODES,
};
use crate::platform::desktop_ax;

use super::system_control::with_grants;
use super::system_control_grants::{
    unix_millis, valid_plugin_id, GrantStore, RateBucket, SystemControlAuditEntry, SystemControlAuditOutcome,
    SystemControlScope, WriteCheckError,
};

const STOP_COOLDOWN_MS: i64 = 30_000;
const DEFAULT_CAPTURE_WIDTH: u32 = 1280;
const MAX_CAPTURE_WIDTH: u32 = 3840;
const DEFAULT_QUALITY: u8 = 70;
const MAX_VALUE_CHARS: usize = 4000;
const NAME_CHARS: usize = 160;

static REFS: Mutex<RefTable> = Mutex::new(RefTable::new());
static STOPPED_UNTIL: AtomicI64 = AtomicI64::new(0);

#[derive(Debug, Clone, PartialEq, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
#[cfg_attr(test, ts(rename_all = "camelCase"))]
pub(crate) struct HostComputerWindow {
    #[cfg_attr(test, ts(type = "number"))]
    pub window_id: u64,
    pub pid: u32,
    pub app_name: String,
    pub bundle_or_exe: String,
    pub title: String,
    pub bounds: Bounds,
    pub is_focused: bool,
    pub is_minimized: bool,
    pub restricted: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub(crate) struct HostComputerWindows {
    pub windows: Vec<HostComputerWindow>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
#[cfg_attr(test, ts(rename_all = "camelCase"))]
pub(crate) struct HostComputerNode {
    #[serde(rename = "ref")]
    #[cfg_attr(test, ts(rename = "ref"))]
    pub reference: String,
    pub role: String,
    pub name: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(test, ts(optional))]
    pub value: Option<String>,
    pub bounds: Bounds,
    pub actions: Vec<String>,
    pub enabled: bool,
    pub focused: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
#[cfg_attr(test, ts(rename_all = "camelCase"))]
pub(crate) struct HostComputerSnapshot {
    pub generation_id: String,
    #[cfg_attr(test, ts(type = "number"))]
    pub window_id: u64,
    #[cfg_attr(test, ts(type = "number"))]
    pub taken_at: i64,
    #[cfg_attr(test, ts(type = "number"))]
    pub elapsed_ms: u64,
    pub truncated: bool,
    pub nodes: Vec<HostComputerNode>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
#[cfg_attr(test, ts(rename_all = "camelCase"))]
pub(crate) struct HostComputerActResult {
    pub ok: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(test, ts(optional, type = "\"background\""))]
    pub mode: Option<&'static str>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(test, ts(optional))]
    pub error_code: Option<ComputerErrorCode>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub(crate) struct HostComputerCapture {
    pub mime: &'static str,
    pub width: u32,
    pub height: u32,
    pub base64: String,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
#[cfg_attr(test, ts(rename_all = "camelCase"))]
pub(crate) struct HostComputerStop {
    pub stopped: bool,
    #[cfg_attr(test, ts(type = "number"))]
    pub until: i64,
}

pub(crate) struct ActGate<'a> {
    pub(crate) plugin_id: &'a str,
    pub(crate) restricted_host: bool,
    pub(crate) window: Option<&'a NativeWindow>,
    pub(crate) locked: bool,
    pub(crate) stopped: bool,
    pub(crate) own_pid: u32,
    pub(crate) action: &'a str,
}

fn deny(
    store: &mut GrantStore,
    gate: &ActGate,
    now_ms: i64,
    code: ComputerErrorCode,
    outcome: SystemControlAuditOutcome,
) -> ComputerErrorCode {
    store.record_audit(SystemControlAuditEntry {
        at: now_ms,
        plugin_id: gate.plugin_id.to_owned(),
        scope: SystemControlScope::Computer,
        action: gate.action.to_owned(),
        outcome,
        target: gate.window.map(|window| window.app_name.clone()),
    });
    code
}

pub(crate) fn gate_act(
    store: &mut GrantStore,
    refs: &RefTable,
    gate: &ActGate,
    generation_id: &str,
    reference: &str,
    now_ms: i64,
) -> Result<RefTarget, ComputerErrorCode> {
    if gate.restricted_host {
        return Err(deny(store, gate, now_ms, ComputerErrorCode::NoPermission, SystemControlAuditOutcome::Denied));
    }
    let Some(window) = gate.window else {
        return Err(deny(store, gate, now_ms, ComputerErrorCode::WindowGone, SystemControlAuditOutcome::Failed));
    };
    if guards::is_restricted_app(window, gate.own_pid) {
        return Err(deny(store, gate, now_ms, ComputerErrorCode::RestrictedApp, SystemControlAuditOutcome::RestrictedApp));
    }
    if gate.locked {
        return Err(deny(store, gate, now_ms, ComputerErrorCode::ScreenLocked, SystemControlAuditOutcome::ScreenLocked));
    }
    if gate.stopped {
        return Err(deny(store, gate, now_ms, ComputerErrorCode::NoPermission, SystemControlAuditOutcome::Stopped));
    }
    store
        .check_write_on(
            gate.plugin_id,
            SystemControlScope::Computer,
            gate.action,
            Some(&window.app_name),
            RateBucket::Computer,
            now_ms,
        )
        .map_err(|error| match error {
            WriteCheckError::PermissionDenied => ComputerErrorCode::NoPermission,
            WriteCheckError::RateLimited => ComputerErrorCode::RateLimited,
        })?;
    refs.resolve(gate.plugin_id, generation_id, window.id, reference)
}

pub(crate) fn stopped_at(now_ms: i64) -> bool {
    STOPPED_UNTIL.load(Ordering::SeqCst) > now_ms
}

pub(crate) fn forget_plugin(plugin_id: &str) {
    REFS.lock().unwrap_or_else(PoisonError::into_inner).forget_plugin(plugin_id);
}

fn require_plugin_id(plugin_id: &str) -> Result<&str, ServeError> {
    let trimmed = plugin_id.trim();
    if valid_plugin_id(trimmed) {
        Ok(trimmed)
    } else {
        Err(ServeError::new("forbidden", "A valid plugin id is required."))
    }
}

fn code_error(code: ComputerErrorCode, message: &str) -> ServeError {
    ServeError::new(code.as_str(), message)
}

fn native_code(error: &NativeError) -> ComputerErrorCode {
    match error {
        NativeError::WindowGone => ComputerErrorCode::WindowGone,
        NativeError::NoAccess => ComputerErrorCode::NoPermission,
        NativeError::Stale => ComputerErrorCode::StaleRef,
        NativeError::Unsupported => ComputerErrorCode::Unsupported,
        NativeError::Failed(_) => ComputerErrorCode::Failed,
    }
}

fn native_error(error: NativeError) -> ServeError {
    let code = native_code(&error);
    let message = match error {
        NativeError::NoAccess => "Fuyu has no accessibility or screen recording permission for this.".to_owned(),
        NativeError::Failed(detail) => detail,
        _ => format!("Desktop control failed: {}", code.as_str()),
    };
    code_error(code, &message)
}

fn own_pid() -> u32 {
    std::process::id()
}

fn readable_window(window_id: u64) -> Result<NativeWindow, ServeError> {
    let window = desktop_ax::window(window_id)
        .ok_or_else(|| code_error(ComputerErrorCode::WindowGone, "That window is no longer open."))?;
    if guards::is_restricted_app(&window, own_pid()) {
        return Err(code_error(ComputerErrorCode::RestrictedApp, "This app is protected and cannot be read or controlled."));
    }
    Ok(window)
}

#[host_service("computerControl.listWindows")]
fn host_list_windows() -> Result<HostComputerWindows, ServeError> {
    let own = own_pid();
    let windows = desktop_ax::list_windows()
        .into_iter()
        .map(|window| HostComputerWindow {
            restricted: guards::is_restricted_app(&window, own),
            window_id: window.id,
            pid: window.pid,
            app_name: window.app_name,
            bundle_or_exe: window.bundle_or_exe,
            title: clip_text(&window.title, NAME_CHARS),
            bounds: window.bounds,
            is_focused: window.focused,
            is_minimized: window.minimized,
        })
        .collect();
    Ok(HostComputerWindows { windows })
}

#[host_service("computerControl.snapshot", timeout_ms = 15_000)]
fn host_snapshot(
    plugin_id: String,
    window_id: u64,
    max_depth: Option<u32>,
    interactive_only: Option<bool>,
) -> Result<HostComputerSnapshot, ServeError> {
    let plugin_id = require_plugin_id(&plugin_id)?;
    if crate::platform::session::is_locked() {
        return Err(code_error(ComputerErrorCode::ScreenLocked, "The screen is locked."));
    }
    let window = readable_window(window_id)?;
    let limits = SnapshotLimits {
        max_depth: max_depth.unwrap_or(DEFAULT_DEPTH).clamp(1, MAX_DEPTH),
        max_nodes: MAX_NODES,
        interactive_only: interactive_only.unwrap_or(true),
    };
    let started = Instant::now();
    let nodes = desktop_ax::snapshot(&window, &limits).map_err(native_error)?;
    let elapsed_ms = u64::try_from(started.elapsed().as_millis()).unwrap_or(u64::MAX);
    let truncated = nodes.len() >= limits.max_nodes;
    let generation_id = REFS.lock().unwrap_or_else(PoisonError::into_inner).record(plugin_id, &window, &nodes);
    let nodes = nodes
        .into_iter()
        .enumerate()
        .map(|(index, node)| HostComputerNode {
            reference: guards::ref_name(index),
            role: node.role,
            name: clip_text(&node.name, NAME_CHARS),
            value: node.value.map(|value| clip_text(&value, NAME_CHARS)),
            bounds: node.bounds,
            actions: node.actions,
            enabled: node.enabled,
            focused: node.focused,
        })
        .collect();
    Ok(HostComputerSnapshot { generation_id, window_id: window.id, taken_at: unix_millis(), elapsed_ms, truncated, nodes })
}

fn parse_action(action: &str, value: Option<String>) -> Result<NativeAction, ServeError> {
    match action {
        "press" => Ok(NativeAction::Press),
        "focus" => Ok(NativeAction::Focus),
        "setValue" => {
            let value = value.ok_or_else(|| ServeError::new("bad-params", "setValue needs a value."))?;
            if value.chars().count() > MAX_VALUE_CHARS {
                return Err(ServeError::new("bad-params", "The value is too long."));
            }
            Ok(NativeAction::SetValue(value))
        }
        "pasteText" | "keyCombo" => Err(code_error(ComputerErrorCode::Unsupported, "This action is not available yet.")),
        _ => Err(ServeError::new("bad-params", "Unknown action.")),
    }
}

fn failed(code: ComputerErrorCode) -> HostComputerActResult {
    HostComputerActResult { ok: false, mode: None, error_code: Some(code) }
}

#[host_service("computerControl.act", timeout_ms = 15_000)]
fn host_act(
    plugin_id: String,
    restricted: Option<bool>,
    generation_id: String,
    window_id: u64,
    reference: String,
    action: String,
    value: Option<String>,
) -> Result<HostComputerActResult, ServeError> {
    let plugin_id = require_plugin_id(&plugin_id)?;
    let native_action = parse_action(&action, value)?;
    let window = desktop_ax::window(window_id);
    let now_ms = unix_millis();
    let gate = ActGate {
        plugin_id,
        restricted_host: restricted.unwrap_or(false),
        window: window.as_ref(),
        locked: crate::platform::session::is_locked(),
        stopped: STOPPED_UNTIL.load(Ordering::SeqCst) > now_ms,
        own_pid: own_pid(),
        action: &action,
    };
    let target = {
        let refs = REFS.lock().unwrap_or_else(PoisonError::into_inner);
        with_grants(|store| gate_act(store, &refs, &gate, &generation_id, &reference, now_ms))
    };
    let target = match target {
        Ok(target) => target,
        Err(code) => return Ok(failed(code)),
    };
    let Some(window) = window else {
        return Ok(failed(ComputerErrorCode::WindowGone));
    };
    let outcome = desktop_ax::act(&window, &target, &native_action);
    let audit = match outcome {
        Ok(()) => SystemControlAuditOutcome::Succeeded,
        Err(NativeError::Stale) => SystemControlAuditOutcome::Stale,
        Err(_) => SystemControlAuditOutcome::Failed,
    };
    with_grants(|store| {
        store.record_audit(SystemControlAuditEntry {
            at: unix_millis(),
            plugin_id: plugin_id.to_owned(),
            scope: SystemControlScope::Computer,
            action: action.clone(),
            outcome: audit,
            target: Some(window.app_name.clone()),
        })
    });
    Ok(match outcome {
        Ok(()) => HostComputerActResult { ok: true, mode: Some("background"), error_code: None },
        Err(error) => failed(native_code(&error)),
    })
}

fn encode_jpeg(width: u32, height: u32, rgba: Vec<u8>, max_width: u32, quality: u8) -> Result<(u32, u32, Vec<u8>), ServeError> {
    let image = RgbaImage::from_raw(width, height, rgba)
        .ok_or_else(|| code_error(ComputerErrorCode::Failed, "The window image was malformed."))?;
    let image = if width > max_width {
        let scaled_height = ((u64::from(height) * u64::from(max_width)) / u64::from(width)).max(1) as u32;
        image::imageops::resize(&image, max_width, scaled_height, FilterType::Triangle)
    } else {
        image
    };
    let rgb = image::DynamicImage::ImageRgba8(image).into_rgb8();
    let mut out = Cursor::new(Vec::new());
    JpegEncoder::new_with_quality(&mut out, quality)
        .encode_image(&rgb)
        .map_err(|error| code_error(ComputerErrorCode::Failed, &format!("Could not encode the window image: {error}")))?;
    Ok((rgb.width(), rgb.height(), out.into_inner()))
}

#[host_service("computerControl.captureWindow", timeout_ms = 15_000)]
fn host_capture_window(window_id: u64, max_width: Option<u32>, quality: Option<u8>) -> Result<HostComputerCapture, ServeError> {
    let window = readable_window(window_id)?;
    let (width, height, rgba) = desktop_ax::capture(&window).map_err(native_error)?;
    let max_width = max_width.unwrap_or(DEFAULT_CAPTURE_WIDTH).clamp(64, MAX_CAPTURE_WIDTH);
    let quality = quality.unwrap_or(DEFAULT_QUALITY).clamp(10, 95);
    let (width, height, bytes) = encode_jpeg(width, height, rgba, max_width, quality)?;
    Ok(HostComputerCapture {
        mime: "image/jpeg",
        width,
        height,
        base64: base64::engine::general_purpose::STANDARD.encode(bytes),
    })
}

#[host_service("computerControl.stop")]
fn host_stop(plugin_id: Option<String>, global: bool) -> Result<HostComputerStop, ServeError> {
    let now_ms = unix_millis();
    let who = plugin_id.as_deref().map(str::trim).filter(|id| valid_plugin_id(id)).unwrap_or("fuyu");
    let until = if global {
        let until = now_ms + STOP_COOLDOWN_MS;
        STOPPED_UNTIL.store(until, Ordering::SeqCst);
        REFS.lock().unwrap_or_else(PoisonError::into_inner).forget_all();
        until
    } else {
        forget_plugin(who);
        now_ms
    };
    with_grants(|store| {
        store.record_audit(SystemControlAuditEntry {
            at: now_ms,
            plugin_id: who.to_owned(),
            scope: SystemControlScope::Computer,
            action: "stop".to_owned(),
            outcome: SystemControlAuditOutcome::Succeeded,
            target: None,
        })
    });
    Ok(HostComputerStop { stopped: global, until })
}

#[cfg(test)]
#[path = "computer_control_tests.rs"]
mod tests;
