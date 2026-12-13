use std::{
    collections::{BTreeMap, VecDeque},
    io::Cursor,
    sync::{Mutex, PoisonError},
};

use base64::{engine::general_purpose, Engine as _};
use image::{codecs::jpeg::JpegEncoder, imageops::FilterType, DynamicImage, ImageFormat, RgbaImage};
use plugin_base::{host_service, ServeError};
use serde::{Deserialize, Serialize};

use super::system_control::{app, require_plugin_id, with_grants};
use super::system_control_grants::{
    unix_millis, GrantStore, SystemControlAuditEntry, SystemControlAuditOutcome, SystemControlScope,
    RATE_LIMIT_WINDOW_MS,
};

pub(crate) const CAPTURE_RATE_LIMIT_MAX: usize = 10;
pub(crate) const READ_RATE_LIMIT_MAX: usize = 30;
pub(crate) const DEFAULT_MAX_WIDTH: u32 = 1920;
pub(crate) const MIN_MAX_WIDTH: u32 = 64;
pub(crate) const MAX_MAX_WIDTH: u32 = 4096;
pub(crate) const MAX_RECT_SIDE: u32 = 16_384;
pub(crate) const MAX_CAPTURE_BYTES: usize = 10 * 1024 * 1024;
const DEFAULT_JPEG_QUALITY: u8 = 85;

#[derive(Debug, Clone, PartialEq, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub(crate) struct CapturePermissions {
    pub granted: bool,
    pub os_ready: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub(crate) struct CaptureDisplay {
    pub id: String,
    pub name: Option<String>,
    pub x: i32,
    pub y: i32,
    pub width: u32,
    pub height: u32,
    pub scale_factor: f64,
    pub primary: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub(crate) struct CaptureDisplays {
    pub displays: Vec<CaptureDisplay>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub(crate) struct CaptureTarget {
    pub id: u32,
    pub x: i32,
    pub y: i32,
    pub width: u32,
    pub height: u32,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub(crate) struct CaptureTargets {
    pub targets: Vec<CaptureTarget>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub(crate) struct CaptureRect {
    pub x: i32,
    pub y: i32,
    pub width: u32,
    pub height: u32,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub(crate) struct CaptureImage {
    pub data_url: String,
    #[cfg_attr(test, ts(type = "\"image/png\" | \"image/jpeg\""))]
    pub mime: &'static str,
    pub width: u32,
    pub height: u32,
    #[cfg_attr(test, ts(type = "number"))]
    pub bytes: u64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum CaptureFormat {
    Png,
    Jpeg,
}

#[derive(Debug, Default)]
pub(crate) struct CaptureRates {
    calls: BTreeMap<(String, bool), VecDeque<i64>>,
}

impl CaptureRates {
    pub(crate) const fn new() -> Self {
        Self { calls: BTreeMap::new() }
    }

    pub(crate) fn allow(&mut self, plugin_id: &str, capture: bool, now_ms: i64) -> bool {
        let limit = if capture { CAPTURE_RATE_LIMIT_MAX } else { READ_RATE_LIMIT_MAX };
        let cutoff = now_ms.saturating_sub(RATE_LIMIT_WINDOW_MS);
        let window = self.calls.entry((plugin_id.to_owned(), capture)).or_default();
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

static RATES: Mutex<CaptureRates> = Mutex::new(CaptureRates::new());

fn audit(store: &mut GrantStore, plugin_id: &str, action: &str, target: Option<&str>, now_ms: i64, outcome: SystemControlAuditOutcome) {
    store.record_audit(SystemControlAuditEntry {
        at: now_ms,
        plugin_id: plugin_id.to_owned(),
        scope: SystemControlScope::CaptureScreen,
        action: action.to_owned(),
        outcome,
        target: target.map(str::to_owned),
    });
}

pub(crate) struct CaptureGate<'a> {
    pub plugin_id: &'a str,
    pub restricted: bool,
    pub locked: bool,
    pub is_capture: bool,
    pub action: &'a str,
}

pub(crate) fn check_gate(store: &mut GrantStore, rates: &mut CaptureRates, gate: &CaptureGate<'_>, now_ms: i64) -> Result<(), ServeError> {
    if gate.restricted {
        audit(store, gate.plugin_id, gate.action, None, now_ms, SystemControlAuditOutcome::Denied);
        return Err(ServeError::new("forbidden", "A plugin installed by hand cannot capture the screen; install it from the market or trust it on the plugins page."));
    }
    if !store.has_scope(gate.plugin_id, SystemControlScope::CaptureScreen) {
        audit(store, gate.plugin_id, gate.action, None, now_ms, SystemControlAuditOutcome::Denied);
        return Err(ServeError::new("permission-denied", "User has not granted screen capture (capture:screen) to this plugin in plugin details."));
    }
    if gate.is_capture && gate.locked {
        audit(store, gate.plugin_id, gate.action, None, now_ms, SystemControlAuditOutcome::ScreenLocked);
        return Err(ServeError::new("screen-locked", "Screen capture is unavailable while the screen is locked."));
    }
    if !rates.allow(gate.plugin_id, gate.is_capture, now_ms) {
        audit(store, gate.plugin_id, gate.action, None, now_ms, SystemControlAuditOutcome::RateLimited);
        return Err(ServeError::new("rate-limited", "Too many screen capture requests from this plugin in a short period."));
    }
    Ok(())
}

fn pass_gate(plugin_id: &str, restricted: bool, is_capture: bool, action: &str) -> Result<(), ServeError> {
    let now_ms = unix_millis();
    let gate = CaptureGate {
        plugin_id,
        restricted,
        locked: is_capture && crate::platform::session::is_locked(),
        is_capture,
        action,
    };
    let mut rates = RATES.lock().unwrap_or_else(PoisonError::into_inner);
    with_grants(|store| check_gate(store, &mut rates, &gate, now_ms))
}

fn record(plugin_id: &str, action: &str, target: Option<&str>, outcome: SystemControlAuditOutcome) {
    with_grants(|store| audit(store, plugin_id, action, target, unix_millis(), outcome));
}

fn list_displays() -> Result<Vec<CaptureDisplay>, ServeError> {
    let app = app().ok_or_else(|| ServeError::new("not-ready", "Fuyu is still starting."))?;
    let monitors = app.available_monitors().map_err(|error| ServeError::new("failed", error.to_string()))?;
    let primary = app
        .primary_monitor()
        .ok()
        .flatten()
        .map(|monitor| (crate::island::screen::monitor_origin(&monitor), crate::island::screen::monitor_size(&monitor)));
    Ok(monitors
        .iter()
        .enumerate()
        .map(|(index, monitor)| {
            let origin = crate::island::screen::monitor_origin(monitor);
            let size = crate::island::screen::monitor_size(monitor);
            CaptureDisplay {
                id: format!("{index}:{}x{}@{},{}", size.width, size.height, origin.x, origin.y),
                name: monitor.name().cloned(),
                x: origin.x,
                y: origin.y,
                width: size.width,
                height: size.height,
                scale_factor: monitor.scale_factor(),
                primary: primary == Some((origin, size)),
            }
        })
        .collect())
}

fn parse_format(format: Option<&str>) -> Result<CaptureFormat, ServeError> {
    match format {
        None | Some("png") => Ok(CaptureFormat::Png),
        Some("jpeg") => Ok(CaptureFormat::Jpeg),
        Some(_) => Err(ServeError::bad_params("capture.capture", "format must be \"png\" or \"jpeg\"")),
    }
}

fn parse_max_width(max_width: Option<u32>) -> Result<u32, ServeError> {
    match max_width {
        None => Ok(DEFAULT_MAX_WIDTH),
        Some(width) if (MIN_MAX_WIDTH..=MAX_MAX_WIDTH).contains(&width) => Ok(width),
        Some(_) => Err(ServeError::bad_params("capture.capture", format!("maxWidth must be between {MIN_MAX_WIDTH} and {MAX_MAX_WIDTH}"))),
    }
}

fn parse_quality(quality: Option<u8>) -> Result<u8, ServeError> {
    match quality {
        None => Ok(DEFAULT_JPEG_QUALITY),
        Some(value) if (1..=100).contains(&value) => Ok(value),
        Some(_) => Err(ServeError::bad_params("capture.capture", "quality must be between 1 and 100")),
    }
}

fn validate_rect(rect: CaptureRect) -> Result<CaptureRect, ServeError> {
    if rect.width == 0 || rect.height == 0 || rect.width > MAX_RECT_SIDE || rect.height > MAX_RECT_SIDE {
        return Err(ServeError::bad_params("capture.capture", format!("rect width and height must be 1..={MAX_RECT_SIDE}")));
    }
    Ok(rect)
}

fn encode_rgba(width: u32, height: u32, rgba: Vec<u8>, max_width: u32, format: CaptureFormat, quality: u8) -> Result<CaptureImage, ServeError> {
    let image = RgbaImage::from_raw(width, height, rgba)
        .ok_or_else(|| ServeError::new("failed", "Captured frame buffer dimensions do not match."))?;
    let dynamic = if width > max_width {
        let target_h = ((u64::from(height) * u64::from(max_width)) / u64::from(width.max(1))).max(1) as u32;
        DynamicImage::ImageRgba8(image::imageops::resize(&image, max_width, target_h, FilterType::Triangle))
    } else {
        DynamicImage::ImageRgba8(image)
    };
    let out_w = dynamic.width();
    let out_h = dynamic.height();
    let (mime, bytes) = match format {
        CaptureFormat::Png => {
            let mut cursor = Cursor::new(Vec::new());
            dynamic
                .write_to(&mut cursor, ImageFormat::Png)
                .map_err(|error| ServeError::new("failed", format!("Failed to encode PNG: {error}")))?;
            ("image/png", cursor.into_inner())
        }
        CaptureFormat::Jpeg => {
            let rgb = dynamic.to_rgb8();
            let mut out = Vec::new();
            JpegEncoder::new_with_quality(&mut out, quality)
                .encode_image(&rgb)
                .map_err(|error| ServeError::new("failed", format!("Failed to encode JPEG: {error}")))?;
            ("image/jpeg", out)
        }
    };
    if bytes.len() > MAX_CAPTURE_BYTES {
        return Err(ServeError::new("too-large", format!("Captured image is {} bytes, over the {MAX_CAPTURE_BYTES} byte limit.", bytes.len())));
    }
    let data_url = format!("data:{mime};base64,{}", general_purpose::STANDARD.encode(&bytes));
    Ok(CaptureImage { data_url, mime, width: out_w, height: out_h, bytes: bytes.len() as u64 })
}

#[host_service("capture.permissions")]
fn host_permissions(plugin_id: String, restricted: Option<bool>) -> Result<CapturePermissions, ServeError> {
    let plugin_id = require_plugin_id(&plugin_id)?;
    let granted = !restricted.unwrap_or(false) && with_grants(|store| store.has_scope(plugin_id, SystemControlScope::CaptureScreen));
    Ok(CapturePermissions { granted, os_ready: crate::screenshot::has_capture_permission() })
}

#[host_service("capture.displays")]
fn host_displays(plugin_id: String, restricted: Option<bool>) -> Result<CaptureDisplays, ServeError> {
    let plugin_id = require_plugin_id(&plugin_id)?;
    pass_gate(plugin_id, restricted.unwrap_or(false), false, "displays")?;
    let displays = list_displays()?;
    record(plugin_id, "displays", None, SystemControlAuditOutcome::Succeeded);
    Ok(CaptureDisplays { displays })
}

#[host_service("capture.targets")]
fn host_targets(plugin_id: String, restricted: Option<bool>) -> Result<CaptureTargets, ServeError> {
    let plugin_id = require_plugin_id(&plugin_id)?;
    pass_gate(plugin_id, restricted.unwrap_or(false), false, "targets")?;
    let app = app().ok_or_else(|| ServeError::new("not-ready", "Fuyu is still starting."))?;
    let targets = crate::screenshot::capture_window_targets(app)
        .into_iter()
        .map(|(id, x, y, width, height)| CaptureTarget { id, x, y, width, height })
        .collect();
    record(plugin_id, "targets", None, SystemControlAuditOutcome::Succeeded);
    Ok(CaptureTargets { targets })
}

#[host_service("capture.capture", timeout_ms = 15_000)]
async fn host_capture(
    plugin_id: String,
    restricted: Option<bool>,
    display_id: Option<String>,
    rect: Option<CaptureRect>,
    max_width: Option<u32>,
    format: Option<String>,
    quality: Option<u8>,
) -> Result<CaptureImage, ServeError> {
    let plugin_id = require_plugin_id(&plugin_id)?.to_owned();
    let max_width = parse_max_width(max_width)?;
    let format = parse_format(format.as_deref())?;
    let quality = parse_quality(quality)?;
    let rect = rect.map(validate_rect).transpose()?;
    pass_gate(&plugin_id, restricted.unwrap_or(false), true, "capture")?;
    let displays = list_displays()?;
    let chosen = match display_id.as_deref() {
        Some(id) => displays
            .iter()
            .find(|display| display.id == id)
            .ok_or_else(|| ServeError::new("not-found", format!("No display matches id \"{id}\".")))?,
        None => displays
            .iter()
            .find(|display| display.primary)
            .or_else(|| displays.first())
            .ok_or_else(|| ServeError::new("not-ready", "No display is available."))?,
    };
    let (x, y, width, height) = match rect {
        Some(custom) => (custom.x, custom.y, custom.width, custom.height),
        None => (chosen.x, chosen.y, chosen.width, chosen.height),
    };
    let scale = chosen.scale_factor;
    let target = format!("{width}x{height}@{x},{y}");
    let captured = tauri::async_runtime::spawn_blocking(move || {
        let (frame_w, frame_h, rgba) = crate::screenshot::capture_region_rgba(x, y, width, height, scale)
            .map_err(|error| ServeError::new("failed", error))?;
        encode_rgba(frame_w, frame_h, rgba, max_width, format, quality)
    })
    .await
    .map_err(|error| ServeError::new("failed", format!("Capture task failed: {error}")))?;
    match captured {
        Ok(image) => {
            record(&plugin_id, "capture", Some(&target), SystemControlAuditOutcome::Succeeded);
            Ok(image)
        }
        Err(error) => {
            record(&plugin_id, "capture", Some(&target), SystemControlAuditOutcome::Failed);
            Err(error)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{
        check_gate, encode_rgba, parse_format, parse_max_width, parse_quality, validate_rect,
        CaptureFormat, CaptureGate, CaptureRates, CaptureRect, CAPTURE_RATE_LIMIT_MAX,
    };
    use crate::plugin_kernel::system_control_grants::{GrantStore, SystemControlScope};

    fn store() -> GrantStore {
        GrantStore::load(std::env::temp_dir().join(format!("fuyu-capture-test-{}.json", std::process::id())))
    }

    #[test]
    fn gate_enforces_restricted_grant_lock_and_rate_limit() {
        let mut grants = store();
        let mut rates = CaptureRates::new();
        let gate = |restricted, locked| CaptureGate { plugin_id: "@a/cap", restricted, locked, is_capture: true, action: "capture" };
        assert_eq!(check_gate(&mut grants, &mut rates, &gate(true, false), 1000).err().map(|e| e.code).as_deref(), Some("forbidden"));
        assert_eq!(check_gate(&mut grants, &mut rates, &gate(false, false), 1000).err().map(|e| e.code).as_deref(), Some("permission-denied"));
        let _ = grants.set_scope("@a/cap", SystemControlScope::CaptureScreen, true, 1000);
        assert_eq!(check_gate(&mut grants, &mut rates, &gate(false, true), 1000).err().map(|e| e.code).as_deref(), Some("screen-locked"));
        for step in 0..CAPTURE_RATE_LIMIT_MAX {
            assert!(check_gate(&mut grants, &mut rates, &gate(false, false), 1000 + step as i64).is_ok());
        }
        assert_eq!(check_gate(&mut grants, &mut rates, &gate(false, false), 2000).err().map(|e| e.code).as_deref(), Some("rate-limited"));
        assert!(grants.audit().iter().any(|entry| entry.scope == SystemControlScope::CaptureScreen));
        let _ = grants.clear("@a/cap");
    }

    #[test]
    fn encode_rgba_resizes_and_validates_params() {
        let rgba = vec![200u8; 400 * 200 * 4];
        let png = encode_rgba(400, 200, rgba.clone(), 200, CaptureFormat::Png, 85).expect("png");
        assert_eq!((png.mime, png.width, png.height), ("image/png", 200, 100));
        assert!(png.data_url.starts_with("data:image/png;base64,"));
        let jpeg = encode_rgba(400, 200, rgba, 400, CaptureFormat::Jpeg, 80).expect("jpeg");
        assert_eq!((jpeg.mime, jpeg.width, jpeg.height), ("image/jpeg", 400, 200));
        assert!(jpeg.data_url.starts_with("data:image/jpeg;base64,"));
        assert!(parse_format(Some("gif")).is_err());
        assert!(parse_max_width(Some(10)).is_err());
        assert!(parse_quality(Some(0)).is_err());
        assert!(validate_rect(CaptureRect { x: 0, y: 0, width: 0, height: 10 }).is_err());
    }

    #[test]
    fn capture_host_methods_are_registered() {
        let serve = plugin_base::Serve::registered().unwrap_or_default();
        let names = serve.names();
        for method in ["capture.permissions", "capture.displays", "capture.targets", "capture.capture"] {
            assert!(names.contains(&method), "{method} is not registered");
        }
    }
}
