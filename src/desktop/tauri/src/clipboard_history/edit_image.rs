use std::{fs, time::Duration};

use tauri::ipc::{InvokeBody, Request, Response};

use fuyu_kernel::clipboard_history::edit_image::image_hash;
use super::clipboard_io::ClipboardCapture;
use super::edit;
use super::{history, service, ClipboardHistoryImage, ClipboardHistorySnapshot};

const KEEP_AFTER_UNDO_MS: i64 = 2_000;

fn remove_later(image: ClipboardHistoryImage) {
    std::thread::spawn(move || {
        let wait = edit::UNDO_WINDOW_MS + KEEP_AFTER_UNDO_MS;
        std::thread::sleep(Duration::from_millis(u64::try_from(wait).unwrap_or(0)));
        if let Ok(core) = history() {
            core.remove_image_if_unused(&image);
        }
    });
}

fn read_text_later(id: String, path: String) {
    std::thread::spawn(move || {
        let Some(text) = super::service::read_image_text(&path) else { return };
        if let Ok(core) = history() {
            core.set_ocr_text_for_image(&id, &path, text);
        }
    });
}

fn replace(id: &str, width: usize, height: usize, rgba: Vec<u8>) -> Result<ClipboardHistorySnapshot, String> {
    let replaced = history()?.replace_image(id, width, height, rgba)?;
    if let Some(path) = replaced.ocr_path {
        read_text_later(id.to_string(), path);
    }
    if let Some(old) = replaced.old_image {
        remove_later(old);
    }
    Ok(replaced.snapshot)
}

#[tauri::command]
pub async fn save_clipboard_history_image(request: Request<'_>) -> Result<ClipboardHistorySnapshot, String> {
    let InvokeBody::Raw(body) = request.body() else {
        return Err("The image pixels must come as raw bytes.".to_string());
    };
    let header = |name: &str| request.headers().get(name).and_then(|value| value.to_str().ok());
    let number = |name: &str| header(name).and_then(|value| value.parse::<usize>().ok()).filter(|value| *value > 0);
    let (width, height) = number("x-width").zip(number("x-height")).ok_or_else(|| "The image size is missing.".to_string())?;
    if width.checked_mul(height).and_then(|pixels| pixels.checked_mul(4)) != Some(body.len()) {
        return Err("The image pixels do not match its size.".to_string());
    }
    let mode = header("x-mode").unwrap_or_default().to_owned();
    let id = header("x-id").map(str::to_owned);
    let rgba = body.clone();
    tauri::async_runtime::spawn_blocking(move || {
        let service = service()?;
        match mode.as_str() {
            "replace" => replace(id.as_deref().ok_or_else(|| "The entry id is missing.".to_string())?, width, height, rgba),
            "new" => {
                let capture = ClipboardCapture::Image { hash: image_hash(width, height, &rgba), width, height, rgba };
                service.insert_capture(capture, None, false)?;
                service.core.snapshot()
            }
            _ => Err("Unknown image save mode.".to_string()),
        }
    })
    .await
    .map_err(|error| format!("Failed to join clipboard image save task: {error}"))?
}

#[tauri::command]
pub async fn read_clipboard_history_image(id: String) -> Result<Response, String> {
    let path = history()?.read(|state| {
        state.items.iter().find(|item| item.id == id).and_then(|item| item.image.as_ref()).map(|image| image.original_path.clone())
    })?;
    let path = path.ok_or_else(|| "That image is gone.".to_string())?;
    tauri::async_runtime::spawn_blocking(move || {
        fs::read(path).map(Response::new).map_err(|error| format!("Failed to read the clipboard image: {error}"))
    })
    .await
    .map_err(|error| format!("Failed to join clipboard image read task: {error}"))?
}
