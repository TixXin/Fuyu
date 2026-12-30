use std::{path::Path, thread, time::Duration};

use clipboard_win::{formats, options::NoClear, raw};

use super::output::{dib, Picture};
use crate::win32;

const CLIPBOARD_BUSY: &str = "Failed to open the clipboard: another program is using it.";
const PASTE_DELAY: Duration = Duration::from_millis(220);

fn strip_nul(text: &str) -> String {
    text.replace('\0', "")
}

pub(super) fn put_on_clipboard(picture: &Picture, png: &[u8], file: Option<&Path>) -> Result<(), String> {
    let dib = dib(picture);
    let _open = win32::clipboard::open_patiently().ok_or(CLIPBOARD_BUSY)?;
    let failed = |error: clipboard_win::ErrorCode| format!("Failed to copy the screenshot: {error}");
    raw::empty().map_err(failed)?;
    raw::set_without_clear(formats::CF_DIB, &dib).map_err(failed)?;
    if let Some(format) = raw::register_format("PNG") {
        raw::set_without_clear(format.get(), png).map_err(failed)?;
    }
    if let Some(path) = file {
        let clean_path = strip_nul(&path.to_string_lossy());
        if !clean_path.is_empty() {
            raw::set_file_list_with(&[clean_path.as_str()], NoClear).map_err(failed)?;
        }
    }
    Ok(())
}

pub(super) fn paste_path(path: &Path, text: Option<&str>) -> Result<(), String> {
    let clean_path = strip_nul(&path.to_string_lossy());
    let fallback = (!clean_path.is_empty()).then(|| format!("\"{clean_path}\""));
    let clean_text = text.map(strip_nul);
    let payload = clean_text
        .as_deref()
        .filter(|value| !value.trim().is_empty())
        .or(fallback.as_deref());
    {
        let _open = win32::clipboard::open_patiently().ok_or(CLIPBOARD_BUSY)?;
        let failed = |error: clipboard_win::ErrorCode| format!("Failed to copy the screenshot: {error}");
        raw::empty().map_err(failed)?;
        if !clean_path.is_empty() {
            raw::set_file_list_with(&[clean_path.as_str()], NoClear).map_err(failed)?;
        }
        if let Some(payload) = payload {
            raw::set_string_with(payload, NoClear).map_err(failed)?;
        }
    }
    thread::sleep(PASTE_DELAY);
    win32::input::send_paste_shortcut();
    Ok(())
}

pub(super) fn copy_text(text: &str) -> Result<(), String> {
    let _open = win32::clipboard::open_patiently().ok_or(CLIPBOARD_BUSY)?;
    raw::set_string(&strip_nul(text)).map_err(|error| format!("Failed to copy the text: {error}"))
}

