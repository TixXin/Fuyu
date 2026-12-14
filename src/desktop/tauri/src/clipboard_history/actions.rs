use std::sync::atomic::{AtomicU64, Ordering};
use tauri::AppHandle;

use super::clipboard_io::ClipboardCapture;
use super::secrets::looks_like_secret;
use super::store::{hash_bytes, preview_text};
use super::{capture_pause, current_unix_millis, history, link_preview, popup, service, ClipboardHistorySnapshot, SecretHandling};

static PAUSE_TIMER_GEN: AtomicU64 = AtomicU64::new(0);

#[tauri::command]
pub async fn paste_clipboard_text(app: AppHandle, text: String, enter: Option<bool>) -> Result<(), String> {
    if text.is_empty() {
        return Err("Nothing to paste.".into());
    }
    let enter = enter.unwrap_or(false);
    tauri::async_runtime::spawn_blocking(move || popup::paste_text(&app, &text, enter))
        .await
        .map_err(|error| format!("Failed to join clipboard paste task: {error}"))?
}

#[tauri::command]
pub fn add_clipboard_history_text(text: String) -> Result<ClipboardHistorySnapshot, String> {
    if text.trim().is_empty() {
        return Err("Nothing to save.".into());
    }
    let service = service()?;
    let masked = looks_like_secret(&text) && service.core.snapshot()?.settings.secrets == SecretHandling::Mask;
    let capture = ClipboardCapture::Text {
        hash: hash_bytes([b"text:", text.as_bytes()].concat().as_slice()),
        preview: preview_text(&text),
        text,
        html: None,
    };
    service.insert_capture(capture, None, masked)?;
    service.core.snapshot()
}

pub(crate) fn add_from_device(text: String, device: &str) -> Result<(), String> {
    let service = service()?;
    if !service.core.snapshot()?.settings.enabled || looks_like_secret(&text) {
        return Ok(());
    }
    let capture = ClipboardCapture::Text {
        hash: hash_bytes([b"text:", text.as_bytes()].concat().as_slice()),
        preview: preview_text(&text),
        text,
        html: None,
    };
    service.insert_capture(capture, Some(super::privacy::lan_device_source(device)), false)
}

#[tauri::command]
pub fn pause_clipboard_capture(minutes: Option<u32>) -> Result<ClipboardHistorySnapshot, String> {
    let minutes = minutes.map(|minutes| minutes.clamp(1, 24 * 60));
    let generation = PAUSE_TIMER_GEN.fetch_add(1, Ordering::SeqCst) + 1;
    capture_pause::pause(minutes, current_unix_millis());
    if let Some(minutes) = minutes {
        std::thread::spawn(move || {
            std::thread::sleep(std::time::Duration::from_secs(u64::from(minutes) * 60 + 1));
            if PAUSE_TIMER_GEN.load(Ordering::SeqCst) == generation && !capture_pause::paused() {
                let _ = changed();
            }
        });
    }
    changed()
}

#[tauri::command]
pub fn resume_clipboard_capture() -> Result<ClipboardHistorySnapshot, String> {
    PAUSE_TIMER_GEN.fetch_add(1, Ordering::SeqCst);
    capture_pause::resume();
    changed()
}

#[tauri::command]
pub fn ignore_next_clipboard_copy() -> Result<ClipboardHistorySnapshot, String> {
    capture_pause::ignore_next();
    changed()
}

pub(crate) fn toggle_capture_pause() {
    PAUSE_TIMER_GEN.fetch_add(1, Ordering::SeqCst);
    if capture_pause::paused() {
        capture_pause::resume();
    } else {
        capture_pause::pause(None, current_unix_millis());
    }
    let _ = changed();
}

fn changed() -> Result<ClipboardHistorySnapshot, String> {
    let core = history()?;
    core.emit_changed();
    core.snapshot()
}

#[tauri::command]
pub fn convert_chinese_text(text: String, to: String) -> Result<String, String> {
    let converted = match to.as_str() {
        "simplified" => super::system::to_simplified(&text),
        "traditional" => super::system::to_traditional(&text),
        _ => return Err(format!("Unknown script \"{to}\".")),
    };
    converted.ok_or_else(|| "Windows could not convert the text.".to_string())
}

#[tauri::command]
pub async fn read_clipboard_image_qr(id: String) -> Result<Option<String>, String> {
    let path = history()?.image_path_for(&id)?;
    tauri::async_runtime::spawn_blocking(move || read_qr(&path))
        .await
        .map_err(|error| format!("Failed to join the QR task: {error}"))?
}

#[tauri::command]
pub async fn read_clipboard_image_ocr(id: String) -> Result<String, String> {
    let path = history()?.image_path_for(&id)?;
    let text = tauri::async_runtime::spawn_blocking(move || {
        Ok::<String, String>(super::service::read_image_text(&path).unwrap_or_default())
    })
    .await
    .map_err(|error| format!("Failed to join the OCR task: {error}"))??;
    if !text.trim().is_empty() {
        history()?.set_ocr_text(&id, text.clone());
    }
    Ok(text)
}

#[tauri::command]
pub async fn read_clipboard_image_words(id: String) -> Result<Vec<Vec<crate::platform::ocr::OcrWord>>, String> {
    let path = history()?.image_path_for(&id)?;
    let lines = tauri::async_runtime::spawn_blocking(move || super::service::read_image_words(&path))
        .await
        .map_err(|error| format!("Failed to join the OCR task: {error}"))??;
    let laid = crate::screenshot::ocr_layout::lay_out(&lines);
    if !laid.trim().is_empty() {
        if let Ok(core) = history() {
            core.set_ocr_text(&id, laid);
        }
    }
    Ok(lines)
}

fn read_qr(path: &str) -> Result<Option<String>, String> {
    const MAX_SIDE: u32 = 1600;
    let image = image::open(path).map_err(|error| format!("Failed to load the image: {error}"))?;
    let image = if image.width() > MAX_SIDE || image.height() > MAX_SIDE {
        image.resize(MAX_SIDE, MAX_SIDE, image::imageops::FilterType::Triangle)
    } else {
        image
    };
    let grey = image.to_luma8();
    let mut prepared = rqrr::PreparedImage::prepare_from_greyscale(grey.width() as usize, grey.height() as usize, |x, y| {
        grey.get_pixel(x as u32, y as u32).0[0]
    });
    Ok(prepared.detect_grids().into_iter().find_map(|grid| grid.decode().ok().map(|(_, content)| content)))
}

#[tauri::command]
pub async fn get_clipboard_link_preview(url: String) -> Result<link_preview::LinkPreview, String> {
    if !history()?.snapshot()?.settings.link_preview {
        return Err("Link previews are off.".into());
    }
    link_preview::fetch(&url).await
}
