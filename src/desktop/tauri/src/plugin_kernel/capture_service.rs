use std::{
    io::Cursor,
    sync::{Mutex, PoisonError},
};

use base64::{engine::general_purpose, Engine as _};
use fuyu_kernel::plugin_kernel::capture_service::{
    audit, check_gate, parse_format, parse_max_width, parse_quality, validate_rect, CaptureDisplay,
    CaptureDisplays, CaptureFormat, CaptureGate, CaptureImage, CapturePermissions, CaptureRates,
    CaptureRect, CaptureTarget, CaptureTargets, MAX_CAPTURE_BYTES,
};
use image::{codecs::jpeg::JpegEncoder, imageops::FilterType, DynamicImage, ImageFormat, RgbaImage};
use plugin_base::{host_service, ServeError};

use super::system_control::{app, require_plugin_id, with_grants};
use super::system_control_grants::{unix_millis, SystemControlAuditOutcome, SystemControlScope};

static RATES: Mutex<CaptureRates> = Mutex::new(CaptureRates::new());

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
        encode_rgba, parse_format, parse_max_width, parse_quality, validate_rect, CaptureFormat,
        CaptureRect,
    };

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
