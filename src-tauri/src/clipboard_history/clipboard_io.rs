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

#[derive(Clone, Debug, PartialEq, Eq)]
enum PasteFileOutcome {
    Decoded(u32, u32, Vec<u8>),
    NotRegularFile,
    Unreadable,
    Rejected(crate::screenshot::kept::ImportError),
}

fn rgba_dimensions_fit(width: u32, height: u32) -> bool {
    width > 0
        && height > 0
        && u64::from(width).saturating_mul(u64::from(height)).saturating_mul(4) <= crate::screenshot::kept::MAX_RGBA_BYTES
}

fn read_paste_image_file(path: &Path) -> PasteFileOutcome {
    use crate::screenshot::kept::{ImportError, MAX_IMPORT_BYTES};
    use image::{ImageFormat, ImageReader};

    let meta = match std::fs::metadata(path) {
        Ok(meta) => meta,
        Err(_) => return PasteFileOutcome::Unreadable,
    };
    if !meta.is_file() {
        return PasteFileOutcome::NotRegularFile;
    }
    let byte_len = meta.len();
    if byte_len == 0 || byte_len > MAX_IMPORT_BYTES as u64 {
        return PasteFileOutcome::Rejected(ImportError::EmptyOrTooLarge);
    }
    let probe = match std::fs::File::open(path) {
        Ok(file) => match ImageReader::new(std::io::BufReader::new(file)).with_guessed_format() {
            Ok(probe) => probe,
            Err(_) => return PasteFileOutcome::Rejected(ImportError::Corrupt),
        },
        Err(_) => return PasteFileOutcome::Unreadable,
    };
    if !matches!(
        probe.format(),
        Some(ImageFormat::Png | ImageFormat::Jpeg | ImageFormat::WebP | ImageFormat::Gif | ImageFormat::Bmp)
    ) {
        return PasteFileOutcome::Rejected(ImportError::UnsupportedFormat);
    }
    let (width, height) = match probe.into_dimensions() {
        Ok(dims) => dims,
        Err(_) => return PasteFileOutcome::Rejected(ImportError::Corrupt),
    };
    if !rgba_dimensions_fit(width, height) {
        return PasteFileOutcome::Rejected(ImportError::Corrupt);
    }
    let decoded = match std::fs::File::open(path)
        .and_then(|file| ImageReader::new(std::io::BufReader::new(file)).with_guessed_format())
        .map_err(|_| ImportError::Corrupt)
        .and_then(|reader| reader.decode().map_err(|_| ImportError::Corrupt))
    {
        Ok(image) => image.into_rgba8(),
        Err(error) => return PasteFileOutcome::Rejected(error),
    };
    let (decoded_width, decoded_height) = decoded.dimensions();
    if !rgba_dimensions_fit(decoded_width, decoded_height) {
        return PasteFileOutcome::Rejected(ImportError::Corrupt);
    }
    PasteFileOutcome::Decoded(decoded_width, decoded_height, decoded.into_raw())
}

fn decode_clipboard_raw(
    raw: ImageData<'static>,
    name: Option<String>,
) -> Result<Option<(u32, u32, Vec<u8>, Option<String>)>, crate::screenshot::kept::ImportError> {
    use crate::screenshot::kept::ImportError;
    let (Ok(width), Ok(height)) = (u32::try_from(raw.width), u32::try_from(raw.height)) else {
        return Err(ImportError::Corrupt);
    };
    if !rgba_dimensions_fit(width, height) {
        return Err(ImportError::Corrupt);
    }
    Ok(Some((width, height, raw.bytes.into_owned(), name)))
}

pub(crate) fn read_image_for_paste() -> Result<Option<(u32, u32, Vec<u8>, Option<String>)>, crate::screenshot::kept::ImportError> {
    let Ok(mut clipboard) = Clipboard::new() else {
        return Ok(None);
    };
    if let Ok(paths) = clipboard.get().file_list() {
        if !paths.is_empty() {
            let [single] = paths.as_slice() else {
                return Ok(None);
            };
            let display = single.display().to_string();
            if !super::file_image::is_image_file(&display) {
                return Ok(None);
            }
            let name = single.file_name().map(|item| item.to_string_lossy().into_owned());
            return match read_paste_image_file(single) {
                PasteFileOutcome::Decoded(width, height, rgba) => Ok(Some((width, height, rgba, name))),
                PasteFileOutcome::NotRegularFile => Ok(None),
                PasteFileOutcome::Rejected(error) => Err(error),
                PasteFileOutcome::Unreadable => match clipboard_image(&mut clipboard) {
                    Some(raw) => decode_clipboard_raw(raw, name),
                    None => Ok(None),
                },
            };
        }
    }
    match clipboard_image(&mut clipboard) {
        Some(raw) => decode_clipboard_raw(raw, None),
        None => Ok(None),
    }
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

#[cfg(test)]
mod tests {
    use super::{quoted_path, read_paste_image_file, PasteFileOutcome};
    use crate::screenshot::kept::{ImportError, MAX_IMPORT_BYTES};
    use std::path::Path;

    #[test]
    fn image_paths_are_quoted_and_copy_forms_parse() {
        assert_eq!(quoted_path(Path::new(r"C:\Users\a b\clip.png")), r#""C:\Users\a b\clip.png""#);
        use super::super::CopyAs;
        let forms: Vec<CopyAs> = serde_json::from_str(r#"["original","file","path"]"#).expect("parses");
        assert_eq!(forms, [CopyAs::Original, CopyAs::File, CopyAs::Path]);
    }

    #[test]
    fn paste_image_file_checks_byte_limit_and_dimensions_before_decoding() {
        let dir = std::env::temp_dir().join(format!("fuyu-paste-image-check-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).expect("temp dir");

        assert_eq!(read_paste_image_file(&dir), PasteFileOutcome::NotRegularFile);
        assert_eq!(read_paste_image_file(&dir.join("missing.png")), PasteFileOutcome::Unreadable);

        let empty = dir.join("empty.png");
        std::fs::write(&empty, b"").expect("write empty");
        assert_eq!(read_paste_image_file(&empty), PasteFileOutcome::Rejected(ImportError::EmptyOrTooLarge));

        let valid = dir.join("small.png");
        image::RgbaImage::from_pixel(4, 3, image::Rgba([12, 34, 56, 255])).save(&valid).expect("write valid png");
        match read_paste_image_file(&valid) {
            PasteFileOutcome::Decoded(width, height, rgba) => {
                assert_eq!((width, height), (4, 3));
                assert_eq!(rgba.len(), 4 * 3 * 4);
            }
            other => panic!("expected decoded small png, got {other:?}"),
        }

        let too_large_bytes = dir.join("over_25mb.png");
        std::fs::copy(&valid, &too_large_bytes).expect("copy valid png");
        std::fs::OpenOptions::new()
            .write(true)
            .open(&too_large_bytes)
            .expect("open over_25mb")
            .set_len(MAX_IMPORT_BYTES as u64 + 1)
            .expect("extend over 25mb");
        assert!(super::super::file_image::pixels(&[too_large_bytes.display().to_string()]).is_some());
        assert_eq!(
            read_paste_image_file(&too_large_bytes),
            PasteFileOutcome::Rejected(ImportError::EmptyOrTooLarge)
        );

        let fake_png = dir.join("disguised.png");
        std::fs::write(&fake_png, b"not an image at all").expect("write text");
        assert_eq!(read_paste_image_file(&fake_png), PasteFileOutcome::Rejected(ImportError::UnsupportedFormat));

        let mut header_bomb = Vec::new();
        header_bomb.extend_from_slice(b"\x89PNG\r\n\x1a\n");
        header_bomb.extend_from_slice(&13u32.to_be_bytes());
        header_bomb.extend_from_slice(b"IHDR");
        header_bomb.extend_from_slice(&20_000u32.to_be_bytes());
        header_bomb.extend_from_slice(&20_000u32.to_be_bytes());
        header_bomb.extend_from_slice(&[8, 6, 0, 0, 0]);
        header_bomb.extend_from_slice(&0u32.to_be_bytes());
        let oversized_dims = dir.join("huge_dimensions.png");
        std::fs::write(&oversized_dims, &header_bomb).expect("write png header");
        assert_eq!(read_paste_image_file(&oversized_dims), PasteFileOutcome::Rejected(ImportError::Corrupt));

        let _ = std::fs::remove_dir_all(&dir);
    }
}

