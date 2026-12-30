use std::{path::Path, thread, time::Duration};

use super::output::Picture;
use crate::macos::{input, pasteboard};

const PASTE_DELAY: Duration = Duration::from_millis(220);

fn strip_nul(text: &str) -> String {
    text.replace('\0', "")
}

pub(super) fn put_on_clipboard(_picture: &Picture, png: &[u8], file: Option<&Path>) -> Result<(), String> {
    let file = file
        .map(|path| strip_nul(&path.to_string_lossy()))
        .filter(|path| !path.is_empty());
    if pasteboard::write_image(png, file.as_deref()) {
        Ok(())
    } else {
        Err("Failed to copy the screenshot.".to_string())
    }
}

pub(super) fn paste_path(path: &Path, text: Option<&str>) -> Result<(), String> {
    let clean_path = strip_nul(&path.to_string_lossy());
    if clean_path.is_empty() {
        return Err("Failed to copy the screenshot.".to_string());
    }
    let quoted = format!("\"{clean_path}\"");
    let clean_text = text.map(strip_nul);
    let payload = clean_text
        .as_deref()
        .filter(|value| !value.trim().is_empty())
        .unwrap_or(&quoted);
    if !pasteboard::write_file_with_text(&clean_path, payload) {
        return Err("Failed to copy the screenshot.".to_string());
    }
    thread::sleep(PASTE_DELAY);
    input::send_paste_shortcut();
    Ok(())
}

pub(super) fn copy_text(text: &str) -> Result<(), String> {
    if pasteboard::write_text(&strip_nul(text)) {
        Ok(())
    } else {
        Err("Failed to copy the text.".to_string())
    }
}
