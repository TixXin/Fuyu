use serde_json::{json, Value};
use tauri::AppHandle;

use crate::media_control::dev_override::{self as dev_media, DevMediaInput, LAB_SOURCE_APP};

use super::routes::{body_object, ApiCall, ApiError};

pub(super) const EMIT: &str = "devIsland.emit";
pub(super) const ACTION: &str = "devIsland.action";
pub(super) const NOTCH: &str = "devIsland.notch";
pub(super) const EDGE: &str = "devIsland.edge";
pub(super) const MEDIA: &str = "devIsland.media";
pub(super) const DEVICE_USE: &str = "devIsland.deviceUse";
pub(super) const WINDOW: &str = "devIsland.window";

pub(super) fn route(method: &str, segments: &[&str], body: &[u8]) -> Option<Result<ApiCall, ApiError>> {
    let call = |name: &'static str, params: Result<Value, ApiError>| {
        params.map(|params| ApiCall { method: name, params, writes: false })
    };
    match (method, segments) {
        ("POST", ["v1", "dev", "island", "emit"]) => Some(call(EMIT, body_object(body))),
        ("POST", ["v1", "dev", "island", "action"]) => Some(call(ACTION, body_object(body))),
        ("PUT", ["v1", "dev", "island", "notch"]) => Some(call(NOTCH, body_object(body))),
        ("DELETE", ["v1", "dev", "island", "notch"]) => Some(call(NOTCH, Ok(Value::Null))),
        ("PUT", ["v1", "dev", "island", "edge"]) => Some(call(EDGE, body_object(body))),
        ("PUT", ["v1", "dev", "island", "media"]) => Some(call(MEDIA, body_object(body))),
        ("DELETE", ["v1", "dev", "island", "media"]) => Some(call(MEDIA, Ok(Value::Null))),
        ("PUT", ["v1", "dev", "island", "device-use"]) => Some(call(DEVICE_USE, body_object(body))),
        ("DELETE", ["v1", "dev", "island", "device-use"]) => Some(call(DEVICE_USE, Ok(Value::Null))),
        ("PUT", ["v1", "dev", "island", "window"]) => Some(call(WINDOW, body_object(body))),
        (_, ["v1", "dev", "island", "emit" | "action" | "notch" | "edge" | "media" | "device-use" | "window"]) => {
            Some(Err(ApiError::new(405, "Method not allowed for this path.")))
        }
        _ => None,
    }
}

pub(super) fn set_notch(app: &AppHandle, params: &Value) -> Result<Value, ApiError> {
    let size = if params.is_null() {
        None
    } else {
        let read = |key: &str| params.get(key).and_then(Value::as_f64).filter(|value| value.is_finite() && *value > 0.0);
        match (read("width"), read("height")) {
            (Some(width), Some(height)) => Some((width.min(600.0), height.min(80.0))),
            _ => return Err(ApiError::new(400, "Give width and height in points, both above 0.")),
        }
    };
    crate::island::set_dev_notch(app, size).map_err(|error| ApiError::new(503, error))?;
    Ok(json!({ "notch": size.map(|(width, height)| json!({ "width": width, "height": height })) }))
}

pub(super) fn set_window(app: &AppHandle, params: &Value) -> Result<Value, ApiError> {
    let failed = |error: String| ApiError::new(503, error);
    match params.get("enabled") {
        None => {}
        Some(Value::Bool(enabled)) => crate::desktop_forms::switch_island(app, *enabled).map_err(failed)?,
        Some(_) => return Err(ApiError::new(400, "\"enabled\" must be true or false.")),
    }
    match params.get("open") {
        None => {}
        Some(Value::Bool(true)) => {
            crate::island::lifecycle::keep();
            crate::island::lifecycle::open(app).map_err(failed)?;
        }
        Some(Value::Bool(false)) => crate::island::lifecycle::close(app).map_err(failed)?,
        Some(_) => return Err(ApiError::new(400, "\"open\" must be true or false.")),
    }
    Ok(json!({
        "enabled": crate::desktop_forms::island_on(app),
        "trayIcon": crate::tray_visibility::on_screen(app),
        "open": crate::island::entry::is_open(app),
        "expanded": crate::island::is_expanded(),
        "kept": crate::island::lifecycle::kept(),
    }))
}

pub(super) fn set_edge(app: &AppHandle, params: &Value) -> Result<Value, ApiError> {
    let edge = params.get("edge").and_then(Value::as_str).unwrap_or_default();
    crate::island::bottom_edge::dock_to(app, edge).map_err(|error| ApiError::new(400, error))?;
    Ok(json!({ "edge": edge }))
}

fn optional_string(params: &Value, key: &str) -> Result<Option<String>, ApiError> {
    match params.get(key) {
        None | Some(Value::Null) => Ok(None),
        Some(Value::String(value)) => {
            let trimmed = value.trim();
            Ok((!trimmed.is_empty()).then(|| trimmed.to_string()))
        }
        Some(_) => Err(ApiError::new(400, format!("\"{key}\" must be a string."))),
    }
}

fn optional_i64(params: &Value, key: &str, default: i64) -> Result<i64, ApiError> {
    match params.get(key) {
        None | Some(Value::Null) => Ok(default),
        Some(value) => value
            .as_i64()
            .filter(|number| *number >= 0)
            .ok_or_else(|| ApiError::new(400, format!("\"{key}\" must be a non-negative integer."))),
    }
}

fn optional_unit_f32(params: &Value, key: &str, default: f32) -> Result<f32, ApiError> {
    match params.get(key) {
        None | Some(Value::Null) => Ok(default),
        Some(value) => value
            .as_f64()
            .filter(|number| number.is_finite() && (0.0..=1.0).contains(number))
            .map(|number| number as f32)
            .ok_or_else(|| ApiError::new(400, format!("\"{key}\" must be between 0 and 1."))),
    }
}

pub(super) struct ParsedMedia {
    pub input: DevMediaInput,
    pub lyrics: Option<(String, Option<String>)>,
}

pub(super) fn parse_media(params: &Value) -> Result<ParsedMedia, ApiError> {
    let title = optional_string(params, "title")?
        .ok_or_else(|| ApiError::new(400, "Give a non-empty \"title\" string."))?;
    let playing = match params.get("playing") {
        None | Some(Value::Null) => true,
        Some(Value::Bool(flag)) => *flag,
        Some(_) => return Err(ApiError::new(400, "\"playing\" must be a boolean.")),
    };
    let duration_ms = optional_i64(params, "durationMs", 240_000)?;
    let position_ms = optional_i64(params, "positionMs", 0)?.min(duration_ms);
    let volume = optional_unit_f32(params, "volume", 0.75)?;
    let audio_peak = optional_unit_f32(params, "audioPeak", if playing { 0.48 } else { 0.0 })?;
    let shuffle_active = match params.get("shuffleActive") {
        None | Some(Value::Null) => Some(false),
        Some(Value::Bool(flag)) => Some(*flag),
        Some(_) => return Err(ApiError::new(400, "\"shuffleActive\" must be a boolean.")),
    };
    let repeat_mode = match optional_string(params, "repeatMode")?.as_deref() {
        None | Some("none") => "none",
        Some("track") => "track",
        Some("list") => "list",
        Some(_) => return Err(ApiError::new(400, "\"repeatMode\" must be none, list or track.")),
    };
    let lrc = match params.get("lrc") {
        None | Some(Value::Null) => None,
        Some(Value::String(text)) if !text.trim().is_empty() => Some(text.clone()),
        Some(Value::String(_)) => None,
        Some(_) => return Err(ApiError::new(400, "\"lrc\" must be a string.")),
    };
    let translation = match params.get("translation") {
        None | Some(Value::Null) => None,
        Some(Value::String(text)) if !text.trim().is_empty() => Some(text.clone()),
        Some(Value::String(_)) => None,
        Some(_) => return Err(ApiError::new(400, "\"translation\" must be a string.")),
    };
    let source_app = optional_string(params, "sourceApp")?.unwrap_or_else(|| LAB_SOURCE_APP.to_string());
    let source_label = optional_string(params, "sourceLabel")?.unwrap_or_else(|| "实验台音乐".to_string());
    let input = DevMediaInput {
        title,
        artist: optional_string(params, "artist")?,
        album: optional_string(params, "album")?,
        thumbnail: optional_string(params, "thumbnail")?,
        track_id: optional_string(params, "trackId")?,
        playing,
        position_ms,
        duration_ms,
        volume,
        audio_peak,
        source_app,
        source_label,
        shuffle_active,
        repeat_mode,
    };
    Ok(ParsedMedia { input, lyrics: lrc.map(|text| (text, translation)) })
}

pub(super) fn set_media(app: &AppHandle, params: &Value) -> Result<Value, ApiError> {
    if params.is_null() {
        dev_media::set(None);
        crate::lyrics::set_dev_override(None);
        dev_media::emit_change(app, "track");
        return Ok(json!({ "media": null }));
    }
    let parsed = parse_media(params)?;
    let title = parsed.input.title.clone();
    let playing = parsed.input.playing;
    let has_lyrics = parsed.lyrics.is_some();
    crate::lyrics::set_dev_override(
        parsed.lyrics.map(|(lrc, translation)| (title.clone(), lrc, translation)),
    );
    dev_media::set(Some(parsed.input));
    dev_media::emit_change(app, "track");
    Ok(json!({ "media": { "title": title, "playing": playing, "hasLyrics": has_lyrics } }))
}

fn string_list(params: &Value, key: &str) -> Result<Vec<String>, ApiError> {
    match params.get(key) {
        None | Some(Value::Null) => Ok(Vec::new()),
        Some(Value::Array(items)) => items
            .iter()
            .map(|item| {
                item.as_str()
                    .map(|value| value.trim().to_string())
                    .ok_or_else(|| ApiError::new(400, format!("\"{key}\" must be a list of strings.")))
            })
            .collect(),
        Some(_) => Err(ApiError::new(400, format!("\"{key}\" must be a list of strings."))),
    }
}

pub(super) fn parse_device_use(params: &Value) -> Result<(Vec<String>, Vec<String>), ApiError> {
    let camera = string_list(params, "camera")?;
    let microphone = string_list(params, "microphone")?;
    Ok((camera, microphone))
}

pub(super) fn set_device_use(params: &Value) -> Result<Value, ApiError> {
    if params.is_null() {
        crate::device_use::set_dev_override(None);
        return Ok(json!({ "deviceUse": null }));
    }
    let (camera, microphone) = parse_device_use(params)?;
    crate::device_use::set_dev_override(Some((camera.clone(), microphone.clone())));
    Ok(json!({ "deviceUse": { "camera": camera, "microphone": microphone } }))
}
