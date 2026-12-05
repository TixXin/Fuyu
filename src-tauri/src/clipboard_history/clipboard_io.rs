use arboard::{Clipboard, ImageData};
use image::RgbaImage;
use std::{
    borrow::Cow,
    path::{Path, PathBuf},
    thread,
    time::Duration,
};

use super::store::{hash_bytes, preview_text};

const CLIPBOARD_WRITE_RETRY_ATTEMPTS: usize = 8;

const CLIPBOARD_WRITE_RETRY_DELAY: Duration = Duration::from_millis(35);

pub(super) enum ClipboardCapture {
    Text {
        hash: String,
        text: String,
        preview: String,
        html: Option<String>,
    },
    Files {
        hash: String,
        paths: Vec<String>,
        preview: String,
        pixels: Option<(usize, usize, Vec<u8>)>,
    },
    Image {
        hash: String,
        width: usize,
        height: usize,
        rgba: Vec<u8>,
    },
}

impl ClipboardCapture {
    pub(super) fn hash(&self) -> &str {
        match self {
            Self::Text { hash, .. } | Self::Files { hash, .. } | Self::Image { hash, .. } => hash,
        }
    }
}

#[derive(Clone, Copy)]
pub(super) struct CaptureKinds {
    pub(super) images: bool,
    pub(super) files: bool,
    pub(super) html: bool,
}

pub(super) fn files_preview(paths: &[String]) -> String {
    let first = paths
        .first()
        .and_then(|path| Path::new(path).file_name())
        .map(|name| name.to_string_lossy().into_owned())
        .unwrap_or_default();
    match paths.len() {
        0 | 1 => first,
        count => format!("{first} +{}", count - 1),
    }
}

pub(super) fn read_clipboard_capture(kinds: CaptureKinds) -> Result<Option<ClipboardCapture>, String> {
    let mut clipboard = Clipboard::new().map_err(|error| error.to_string())?;

    if kinds.files {
        if let Ok(paths) = clipboard.get().file_list() {
            let screenshot = kinds.images && matches!(paths.as_slice(), [path] if crate::screenshot::is_screenshot_file(path));
            let paths: Vec<String> = paths.iter().map(|path: &PathBuf| path.display().to_string()).collect();
            if !paths.is_empty() && !screenshot {
                let hash = hash_bytes([b"files:".as_slice(), paths.join("\n").as_bytes()].concat().as_slice());
                let unreadable_image = matches!(paths.as_slice(), [path] if super::file_image::is_image_file(path) && std::fs::File::open(path).is_err());
                let pixels = unreadable_image
                    .then(|| clipboard_image(&mut clipboard))
                    .flatten()
                    .map(|image| (image.width, image.height, image.bytes.into_owned()));
                return Ok(Some(ClipboardCapture::Files { hash, preview: files_preview(&paths), paths, pixels }));
            }
        }
    }

    if let Ok(text) = clipboard.get_text() {
        if !text.trim().is_empty() {
            let hash = hash_bytes([b"text:", text.as_bytes()].concat().as_slice());
            let html = if kinds.html { clipboard.get().html().ok().filter(|html| !html.trim().is_empty()) } else { None };
            return Ok(Some(ClipboardCapture::Text {
                hash,
                preview: preview_text(&text),
                text,
                html,
            }));
        }
    }

    if kinds.images {
        if let Some(image) = clipboard_image(&mut clipboard) {
            let mut hash_input = Vec::with_capacity(16 + image.bytes.len());
            hash_input.extend_from_slice(&image.width.to_le_bytes());
            hash_input.extend_from_slice(&image.height.to_le_bytes());
            hash_input.extend_from_slice(&image.bytes);
            let hash = hash_bytes(&hash_input);

            return Ok(Some(ClipboardCapture::Image {
                hash,
                width: image.width,
                height: image.height,
                rgba: image.bytes.into_owned(),
            }));
        }
    }

    Ok(None)
}

fn clipboard_image(clipboard: &mut Clipboard) -> Option<ImageData<'static>> {
    clipboard.get_image().ok().or_else(super::bitmap::read)
}

pub(crate) fn read_image_for_paste() -> Option<(u32, u32, Vec<u8>, Option<String>)> {
    let mut clipboard = Clipboard::new().ok()?;
    if let Ok(paths) = clipboard.get().file_list() {
        if !paths.is_empty() {
            let [single] = paths.as_slice() else {
                return None;
            };
            let display = single.display().to_string();
            if !super::file_image::is_image_file(&display) {
                return None;
            }
            let name = single.file_name().map(|item| item.to_string_lossy().into_owned());
            if let Some(decoded) = super::file_image::pixels(&[display]) {
                let (width, height) = decoded.dimensions();
                return Some((width, height, decoded.into_raw(), name));
            }
            let raw = clipboard_image(&mut clipboard)?;
            return Some((u32::try_from(raw.width).ok()?, u32::try_from(raw.height).ok()?, raw.bytes.into_owned(), name));
        }
    }
    let raw = clipboard_image(&mut clipboard)?;
    Some((u32::try_from(raw.width).ok()?, u32::try_from(raw.height).ok()?, raw.bytes.into_owned(), None))
}

pub(super) fn write_clipboard_text(text: &str) -> Result<(), String> {
    retry_clipboard_write("set clipboard text", || {
        Clipboard::new()
            .map_err(|error| format!("Failed to open clipboard: {error}"))?
            .set_text(text.to_owned())
            .map_err(|error| format!("Failed to set clipboard text: {error}"))
    })
}

pub(super) fn write_clipboard_html(html: &str, text: &str) -> Result<(), String> {
    retry_clipboard_write("set clipboard html", || {
        Clipboard::new()
            .map_err(|error| format!("Failed to open clipboard: {error}"))?
            .set_html(html.to_owned(), Some(text.to_owned()))
            .map_err(|error| format!("Failed to set clipboard html: {error}"))
    })
}

pub(super) fn write_clipboard_files(paths: &[String]) -> Result<(), String> {
    retry_clipboard_write("set clipboard files", || {
        let mut clipboard = Clipboard::new().map_err(|error| format!("Failed to open clipboard: {error}"))?;
        clipboard.clear().map_err(|error| format!("Failed to clear clipboard: {error}"))?;
        clipboard
            .set()
            .file_list(paths)
            .map_err(|error| format!("Failed to set clipboard files: {error}"))
    })
}

pub(super) fn write_clipboard_file(path: &Path) -> Result<(), String> {
    retry_clipboard_write("set clipboard file", || {
        Clipboard::new()
            .map_err(|error| format!("Failed to open clipboard: {error}"))?
            .set()
            .file_list(&[path])
            .map_err(|error| format!("Failed to set clipboard file: {error}"))
    })
}

pub(super) fn quoted_path(path: &Path) -> String {
    format!("\"{}\"", path.display())
}

#[cfg(test)]
#[test]
fn image_paths_are_quoted_and_copy_forms_parse() {
    assert_eq!(quoted_path(Path::new(r"C:\Users\a b\clip.png")), r#""C:\Users\a b\clip.png""#);
    use super::CopyAs;
    let forms: Vec<CopyAs> = serde_json::from_str(r#"["original","file","path"]"#).expect("parses");
    assert_eq!(forms, [CopyAs::Original, CopyAs::File, CopyAs::Path]);
}

pub(super) fn write_clipboard_image(width: usize, height: usize, image: &RgbaImage) -> Result<(), String> {
    retry_clipboard_write("set clipboard image", || {
        Clipboard::new()
            .map_err(|error| format!("Failed to open clipboard: {error}"))?
            .set_image(ImageData {
                width,
                height,
                bytes: Cow::Owned(image.as_raw().clone()),
            })
            .map_err(|error| format!("Failed to set clipboard image: {error}"))
    })
}

fn retry_clipboard_write(
    action: &str,
    mut write: impl FnMut() -> Result<(), String>,
) -> Result<(), String> {
    let mut last_error = None;

    for attempt in 0..CLIPBOARD_WRITE_RETRY_ATTEMPTS {
        match write() {
            Ok(()) => return Ok(()),
            Err(error) => {
                last_error = Some(error);

                if attempt + 1 < CLIPBOARD_WRITE_RETRY_ATTEMPTS {
                    thread::sleep(CLIPBOARD_WRITE_RETRY_DELAY);
                }
            }
        }
    }

    Err(format!(
        "Failed to {action} after {CLIPBOARD_WRITE_RETRY_ATTEMPTS} attempts: {}",
        last_error.unwrap_or_else(|| "unknown error".to_string())
    ))
}

