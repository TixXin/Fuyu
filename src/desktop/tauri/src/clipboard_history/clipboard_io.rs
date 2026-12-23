use arboard::{Clipboard, ImageData};
use fuyu_platform::clipboard_gate::exclusively;
use image::RgbaImage;
use std::{
    borrow::Cow,
    path::{Path, PathBuf},
    thread,
    time::Duration,
};

const CLIPBOARD_IN_USE: &str = "The clipboard is in use.";

pub(crate) use fuyu_kernel::clipboard_history::capture::ClipboardCapture;
use super::store::{hash_bytes, preview_text};

const CLIPBOARD_WRITE_RETRY_ATTEMPTS: usize = 8;

const CLIPBOARD_WRITE_RETRY_DELAY: Duration = Duration::from_millis(35);

#[derive(Clone, Copy)]
pub(super) struct CaptureKinds {
    pub(super) images: bool,
    pub(super) files: bool,
    pub(super) html: bool,
    pub(super) text_limit: usize,
}

pub(super) const UNCAPPED_HTML_TEXT: usize = 4 * 1024 * 1024;

pub(super) fn reads_html(kinds: CaptureKinds, text_bytes: usize) -> bool {
    let most = if kinds.text_limit == 0 { UNCAPPED_HTML_TEXT } else { kinds.text_limit };
    kinds.html && text_bytes <= most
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
    exclusively(|| read_open_capture(kinds)).unwrap_or_else(|| Err(CLIPBOARD_IN_USE.to_string()))
}

fn read_open_capture(kinds: CaptureKinds) -> Result<Option<ClipboardCapture>, String> {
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
            let html = if reads_html(kinds, text.len()) { clipboard.get().html().ok().filter(|html| !html.trim().is_empty()) } else { None };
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
    exclusively(|| clipboard.get_image().ok().or_else(super::bitmap::read)).flatten()
}

#[derive(Clone, Debug, PartialEq, Eq)]
enum PasteFileOutcome {
    Decoded(u32, u32, Vec<u8>),
    NotRegularFile,
    Unreadable,
    Rejected(crate::screenshot::kept::ImportError),
}

fn read_paste_image_file(path: &Path) -> PasteFileOutcome {
    use crate::screenshot::kept::{decode_checked, ImportError, MAX_IMPORT_BYTES};
    let Ok(meta) = std::fs::metadata(path) else { return PasteFileOutcome::Unreadable };
    if !meta.is_file() {
        return PasteFileOutcome::NotRegularFile;
    }
    if meta.len() == 0 || meta.len() > MAX_IMPORT_BYTES as u64 {
        return PasteFileOutcome::Rejected(ImportError::EmptyOrTooLarge);
    }
    if std::fs::File::open(path).is_err() {
        return PasteFileOutcome::Unreadable;
    }
    match decode_checked(|| std::fs::File::open(path).map(std::io::BufReader::new)) {
        Ok((width, height, rgba)) => PasteFileOutcome::Decoded(width, height, rgba),
        Err(error) => PasteFileOutcome::Rejected(error),
    }
}

pub(crate) struct PastedImage {
    pub(crate) width: u32,
    pub(crate) height: u32,
    pub(crate) rgba: Vec<u8>,
    pub(crate) name: Option<String>,
}

fn decode_clipboard_raw(
    raw: ImageData<'static>,
    name: Option<String>,
) -> Result<PastedImage, crate::screenshot::kept::ImportError> {
    let (Ok(width), Ok(height)) = (u32::try_from(raw.width), u32::try_from(raw.height)) else {
        return Err(crate::screenshot::kept::ImportError::Corrupt);
    };
    crate::screenshot::kept::rgba_fits(width, height)
        .then(|| PastedImage { width, height, rgba: raw.bytes.into_owned(), name })
        .ok_or(crate::screenshot::kept::ImportError::Corrupt)
}

pub(crate) fn read_image_for_paste() -> Result<Option<PastedImage>, crate::screenshot::kept::ImportError> {
    let Ok(mut clipboard) = Clipboard::new() else { return Ok(None) };
    if let Some(Ok(paths)) = exclusively(|| clipboard.get().file_list()) {
        if !paths.is_empty() {
            let [single] = paths.as_slice() else { return Ok(None) };
            if !super::file_image::is_image_file(&single.display().to_string()) {
                return Ok(None);
            }
            let name = single.file_name().map(|item| item.to_string_lossy().into_owned());
            return match read_paste_image_file(single) {
                PasteFileOutcome::Decoded(width, height, rgba) => Ok(Some(PastedImage { width, height, rgba, name })),
                PasteFileOutcome::NotRegularFile => Ok(None),
                PasteFileOutcome::Rejected(error) => Err(error),
                PasteFileOutcome::Unreadable => clipboard_image(&mut clipboard).map(|raw| decode_clipboard_raw(raw, name)).transpose(),
            };
        }
    }
    clipboard_image(&mut clipboard).map(|raw| decode_clipboard_raw(raw, None)).transpose()
}

pub(super) fn read_clipboard_text() -> Option<String> {
    exclusively(|| Clipboard::new().ok().and_then(|mut board| board.get_text().ok())).flatten()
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

pub(super) fn retry_clipboard_write(
    action: &str,
    write: impl FnMut() -> Result<(), String>,
) -> Result<(), String> {
    exclusively(|| write_until_done(action, write)).unwrap_or_else(|| Err(CLIPBOARD_IN_USE.to_string()))
}

fn write_until_done(action: &str, mut write: impl FnMut() -> Result<(), String>) -> Result<(), String> {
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
    use super::{decode_clipboard_raw, quoted_path, read_paste_image_file, reads_html, CaptureKinds, PasteFileOutcome, UNCAPPED_HTML_TEXT};
    use crate::screenshot::kept::{ImportError, MAX_IMPORT_BYTES};
    use arboard::ImageData;
    use std::{borrow::Cow, path::Path};

    #[test]
    fn html_is_not_asked_for_when_the_text_alone_is_over_the_limit() {
        let kinds = |html: bool, text_limit: usize| CaptureKinds { images: true, files: true, html, text_limit };
        assert!(reads_html(kinds(true, 1024 * 1024), 1024 * 1024));
        assert!(!reads_html(kinds(true, 1024 * 1024), 1024 * 1024 + 1));
        assert!(!reads_html(kinds(false, 1024 * 1024), 10));
        assert!(reads_html(kinds(true, 0), UNCAPPED_HTML_TEXT));
        assert!(!reads_html(kinds(true, 0), UNCAPPED_HTML_TEXT + 1));
    }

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
        assert_eq!(read_paste_image_file(&valid), PasteFileOutcome::Decoded(4, 3, [12u8, 34, 56, 255].repeat(12)));

        let too_large = dir.join("over_25mb.png");
        std::fs::copy(&valid, &too_large).expect("copy valid png");
        std::fs::OpenOptions::new().write(true).open(&too_large).expect("open").set_len(MAX_IMPORT_BYTES as u64 + 1).expect("extend");
        assert!(super::super::file_image::pixels(&[too_large.display().to_string()]).is_some());
        assert_eq!(read_paste_image_file(&too_large), PasteFileOutcome::Rejected(ImportError::EmptyOrTooLarge));

        let fake_png = dir.join("disguised.png");
        std::fs::write(&fake_png, b"not an image at all").expect("write text");
        assert_eq!(read_paste_image_file(&fake_png), PasteFileOutcome::Rejected(ImportError::UnsupportedFormat));

        let header_bomb = [
            b"\x89PNG\r\n\x1a\n\x00\x00\x00\rIHDR".as_slice(),
            &20_000u32.to_be_bytes(),
            &20_000u32.to_be_bytes(),
            &[8, 6, 0, 0, 0, 0, 0, 0, 0],
        ]
        .concat();
        let oversized_dims = dir.join("huge_dimensions.png");
        std::fs::write(&oversized_dims, &header_bomb).expect("write png header");
        assert_eq!(read_paste_image_file(&oversized_dims), PasteFileOutcome::Rejected(ImportError::Corrupt));

        let pasted = decode_clipboard_raw(ImageData { width: 2, height: 2, bytes: Cow::Owned([9u8; 16].to_vec()) }, Some("clip.png".into()))
            .expect("valid raw image");
        assert_eq!((pasted.width, pasted.height, pasted.rgba.len(), pasted.name.as_deref()), (2, 2, 16, Some("clip.png")));
        assert_eq!(
            decode_clipboard_raw(ImageData { width: 20_000, height: 20_000, bytes: Cow::Borrowed(&[]) }, None).err(),
            Some(ImportError::Corrupt)
        );

        let _ = std::fs::remove_dir_all(&dir);
    }
}

