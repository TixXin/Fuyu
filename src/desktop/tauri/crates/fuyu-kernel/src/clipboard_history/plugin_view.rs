use base64::{engine::general_purpose, Engine as _};
use image::codecs::jpeg::JpegEncoder;
use plugin_base::ServeError;
use serde::Serialize;
use serde_json::{json, Value};

use super::{
    history::{ClipboardHistorySnapshot, HistoryCore},
    ClipboardHistoryImage, ClipboardHistoryItem, ClipboardHistoryItemKind,
};

pub const DEFAULT_LIMIT: usize = 20;
pub const MAX_LIMIT: usize = 50;
const MAX_TEXT_CHARS: usize = 4000;
const MAX_HTML_CHARS: usize = 16_000;
const MAX_NOTE_CHARS: usize = 1000;
const MAX_RICH_FILES: usize = 100;
pub const MAX_IMAGE_BYTES: u64 = 20 * 1024 * 1024;
const THUMB_JPEG_QUALITY: u8 = 60;

#[derive(Debug, Clone, PartialEq, Serialize)]
#[cfg_attr(feature = "ts-rs", derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub struct ClipboardImageInfo {
    width: u32,
    height: u32,
    #[cfg_attr(feature = "ts-rs", ts(type = "number"))]
    bytes: u64,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[cfg_attr(feature = "ts-rs", derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub struct ClipboardImage {
    id: String,
    #[cfg_attr(feature = "ts-rs", ts(type = "\"thumb\" | \"original\""))]
    size: &'static str,
    #[cfg_attr(feature = "ts-rs", ts(type = "\"image/png\" | \"image/jpeg\""))]
    mime: &'static str,
    width: u32,
    height: u32,
    #[cfg_attr(feature = "ts-rs", ts(type = "number"))]
    bytes: u64,
    data: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ImageSize {
    Thumb,
    Original,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[cfg_attr(feature = "ts-rs", derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub struct ClipboardText {
    id: String,
    text: String,
    truncated: bool,
    #[cfg_attr(feature = "ts-rs", ts(type = "number"))]
    copied_at: i64,
    favorite: bool,
    masked: bool,
    #[cfg_attr(feature = "ts-rs", ts(type = "\"text\" | \"image\" | \"files\" | \"html\""))]
    kind: &'static str,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts-rs", ts(optional))]
    image: Option<ClipboardImageInfo>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts-rs", ts(optional))]
    files: Option<Vec<String>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts-rs", ts(optional))]
    html: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts-rs", ts(optional))]
    note: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts-rs", ts(optional))]
    source_app: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts-rs", ts(optional))]
    pinned: Option<bool>,
}

fn readable_snapshot(history: &HistoryCore) -> Result<ClipboardHistorySnapshot, (u16, String)> {
    let snapshot = history.snapshot().map_err(|error| (500, error))?;
    if !snapshot.settings.local_api_read {
        return Err((403, "Reading the clipboard history is off in Fuyu settings (Clipboard, Local API).".into()));
    }
    if !snapshot.settings.enabled {
        return Err((409, "Clipboard history is switched off.".into()));
    }
    Ok(snapshot)
}

const MAX_SUMMARY_CHARS: usize = 200;

pub fn local_api_entry_summary(history: &HistoryCore, id: &str) -> Result<String, (u16, String)> {
    let snapshot = readable_snapshot(history)?;
    let item = snapshot.items.iter().find(|item| item.id == id).ok_or_else(|| (404, "That clipboard entry is gone.".to_string()))?;
    Ok(item.preview.chars().take(MAX_SUMMARY_CHARS).collect())
}

pub fn local_api_change(history: &HistoryCore, id: &str, action: &str, copy: impl FnOnce(&str) -> Result<(), String>) -> Result<(), (u16, String)> {
    let snapshot = readable_snapshot(history)?;
    let item = snapshot.items.iter().find(|item| item.id == id).ok_or_else(|| (404, "That clipboard entry is gone.".to_string()))?;
    let done = match action {
        "copy" => copy(id),
        "pin" | "unpin" if item.favorite == (action == "pin") => return Ok(()),
        "pin" | "unpin" => history.toggle_favorite(id).map(|_| ()),
        "delete" => history.delete_items(&[id.to_string()]).map(|_| ()),
        other => return Err((400, format!("Unknown action \"{other}\". Use copy, pin, unpin or delete."))),
    };
    done.map_err(|error| (500, error))
}

pub fn local_api_history(history: &HistoryCore, params: &Value) -> Result<Value, (u16, String)> {
    let snapshot = readable_snapshot(history)?;
    let limit = params.get("limit").and_then(Value::as_u64).and_then(|limit| usize::try_from(limit).ok()).filter(|&limit| limit > 0).unwrap_or(DEFAULT_LIMIT).min(MAX_LIMIT);
    Ok(json!({ "items": text_items(&snapshot.items, limit, true, false) }))
}

fn truncate_chars(value: &str, max_chars: usize) -> (String, bool) {
    if value.chars().count() > max_chars {
        (value.chars().take(max_chars).collect(), true)
    } else {
        (value.to_string(), false)
    }
}

const PRIVATE_PLACEHOLDER: &str = "••••••••";

fn hidden(item: &ClipboardHistoryItem, hide_masked: bool) -> bool {
    hide_masked && (item.masked || item.private)
}

fn attach_rich(mut entry: ClipboardText, item: &ClipboardHistoryItem, hide_masked: bool) -> ClipboardText {
    let secret = hidden(item, hide_masked);
    if !secret {
        if let Some(html) = item.html.as_deref().filter(|value| !value.is_empty()) {
            let (clipped, _) = truncate_chars(html, MAX_HTML_CHARS);
            entry.html = Some(clipped);
        }
        if !item.note.is_empty() {
            let (clipped, _) = truncate_chars(&item.note, MAX_NOTE_CHARS);
            entry.note = Some(clipped);
        }
    }
    entry.source_app = item.source.as_ref().map(|source| source.name.clone()).filter(|name| !name.is_empty());
    entry.pinned = Some(item.favorite || item.pin_order.is_some());
    entry
}

fn format_text_item(item: &ClipboardHistoryItem, hide_masked: bool, include_rich: bool) -> ClipboardText {
    let text = if hide_masked && item.masked {
        item.preview.as_str()
    } else if hidden(item, hide_masked) {
        PRIVATE_PLACEHOLDER
    } else {
        item.text.as_deref().unwrap_or_default()
    };
    let (clipped, truncated) = truncate_chars(text, MAX_TEXT_CHARS);
    let pure_html = include_rich && !hidden(item, hide_masked) && clipped.is_empty() && item.html.as_deref().is_some_and(|value| !value.is_empty());
    let entry = ClipboardText {
        id: item.id.clone(),
        text: clipped,
        truncated,
        copied_at: item.copied_at,
        favorite: item.favorite,
        masked: item.masked || hidden(item, hide_masked),
        kind: if pure_html { "html" } else { "text" },
        image: None,
        files: None,
        html: None,
        note: None,
        source_app: None,
        pinned: None,
    };
    if include_rich {
        attach_rich(entry, item, hide_masked)
    } else {
        entry
    }
}

fn format_image_item(item: &ClipboardHistoryItem, image: &ClipboardHistoryImage, hide_masked: bool, include_rich: bool) -> ClipboardText {
    let entry = ClipboardText {
        id: item.id.clone(),
        text: String::new(),
        truncated: false,
        copied_at: item.copied_at,
        favorite: item.favorite,
        masked: item.masked || hidden(item, hide_masked),
        kind: "image",
        image: Some(ClipboardImageInfo { width: u32::try_from(image.width).unwrap_or(u32::MAX), height: u32::try_from(image.height).unwrap_or(u32::MAX), bytes: image.byte_size }),
        files: None,
        html: None,
        note: None,
        source_app: None,
        pinned: None,
    };
    if include_rich {
        attach_rich(entry, item, hide_masked)
    } else {
        entry
    }
}

fn format_files_item(item: &ClipboardHistoryItem, hide_masked: bool) -> ClipboardText {
    let secret = hidden(item, hide_masked);
    let shown = if secret && !item.masked { PRIVATE_PLACEHOLDER } else { item.preview.as_str() };
    let (preview, truncated) = truncate_chars(shown, MAX_TEXT_CHARS);
    let files = if secret {
        None
    } else {
        item.files.as_ref().map(|paths| paths.iter().take(MAX_RICH_FILES).cloned().collect())
    };
    let entry = ClipboardText {
        id: item.id.clone(),
        text: preview,
        truncated,
        copied_at: item.copied_at,
        favorite: item.favorite,
        masked: item.masked || secret,
        kind: "files",
        image: None,
        files,
        html: None,
        note: None,
        source_app: None,
        pinned: None,
    };
    attach_rich(entry, item, hide_masked)
}

fn listed(item: &ClipboardHistoryItem, images: bool, include_rich: bool) -> bool {
    match item.kind {
        ClipboardHistoryItemKind::Text => item.text.is_some() || (include_rich && item.html.as_deref().is_some_and(|value| !value.is_empty())),
        ClipboardHistoryItemKind::Image => images && item.image.is_some(),
        ClipboardHistoryItemKind::Files => include_rich && item.files.as_ref().is_some_and(|files| !files.is_empty()),
    }
}

pub fn text_items(items: &[ClipboardHistoryItem], limit: usize, hide_masked: bool, images: bool) -> Vec<ClipboardText> {
    text_items_with_rich(items, limit, hide_masked, images, false)
}

pub fn text_items_with_rich(items: &[ClipboardHistoryItem], limit: usize, hide_masked: bool, images: bool, include_rich: bool) -> Vec<ClipboardText> {
    let mut texts: Vec<&ClipboardHistoryItem> = items.iter().filter(|item| listed(item, images, include_rich)).collect();
    texts.sort_by_key(|item| std::cmp::Reverse(item.copied_at));
    texts
        .into_iter()
        .take(limit)
        .map(|item| match (&item.kind, &item.image) {
            (ClipboardHistoryItemKind::Image, Some(image)) => format_image_item(item, image, hide_masked, include_rich),
            (ClipboardHistoryItemKind::Files, _) => format_files_item(item, hide_masked),
            _ => format_text_item(item, hide_masked, include_rich),
        })
        .collect()
}

pub fn size_of(size: Option<&str>) -> Result<ImageSize, ServeError> {
    match size {
        None | Some("thumb") => Ok(ImageSize::Thumb),
        Some("original") => Ok(ImageSize::Original),
        Some(_) => Err(ServeError::bad_params("clipboard.image", "size must be \"thumb\" or \"original\"")),
    }
}

pub fn max_bytes_of(max_bytes: Option<u64>) -> Result<u64, ServeError> {
    match max_bytes {
        None => Ok(MAX_IMAGE_BYTES),
        Some(value) if (1024..=MAX_IMAGE_BYTES).contains(&value) => Ok(value),
        Some(_) => Err(ServeError::bad_params("clipboard.image", format!("maxBytes must be a whole number from 1024 to {MAX_IMAGE_BYTES}"))),
    }
}

fn too_large(bytes: u64, max_bytes: u64) -> ServeError {
    ServeError::new("too-large", format!("The image is {bytes} bytes, over the {max_bytes} byte limit."))
}

fn thumb_bytes(image: &ClipboardHistoryImage) -> Option<Vec<u8>> {
    if !image.thumbnail_path.is_empty() {
        if let Ok(bytes) = std::fs::read(&image.thumbnail_path) {
            return Some(bytes);
        }
    }
    let inline = image.thumbnail_data_url.as_deref()?.strip_prefix("data:image/png;base64,")?;
    general_purpose::STANDARD.decode(inline).ok()
}

fn as_jpeg(png: &[u8]) -> Option<(Vec<u8>, u32, u32)> {
    let rgb = image::load_from_memory(png).ok()?.to_rgb8();
    let mut out = Vec::new();
    JpegEncoder::new_with_quality(&mut out, THUMB_JPEG_QUALITY).encode_image(&rgb).ok()?;
    Some((out, rgb.width(), rgb.height()))
}

fn png_size(png: &[u8]) -> (u32, u32) {
    image::load_from_memory(png).map(|decoded| (decoded.width(), decoded.height())).unwrap_or((0, 0))
}

pub fn image_of(items: &[ClipboardHistoryItem], id: &str, size: ImageSize, max_bytes: u64) -> Result<ClipboardImage, ServeError> {
    let gone = || ServeError::new("not-found", "That clipboard image is gone.");
    let item = items.iter().find(|item| item.id == id && item.kind == ClipboardHistoryItemKind::Image).ok_or_else(gone)?;
    if item.masked || item.private {
        return Err(ServeError::new("masked", "That clipboard entry is marked sensitive."));
    }
    let image = item.image.as_ref().ok_or_else(gone)?;
    let (mime, width, height, bytes) = match size {
        ImageSize::Original => {
            let on_disk = std::fs::metadata(&image.original_path).map(|meta| meta.len()).map_err(|_| gone())?;
            if on_disk > max_bytes {
                return Err(too_large(on_disk, max_bytes));
            }
            let bytes = std::fs::read(&image.original_path).map_err(|_| gone())?;
            ("image/png", u32::try_from(image.width).unwrap_or(u32::MAX), u32::try_from(image.height).unwrap_or(u32::MAX), bytes)
        }
        ImageSize::Thumb => {
            let png = thumb_bytes(image).ok_or_else(gone)?;
            if png.len() as u64 <= max_bytes {
                let (width, height) = png_size(&png);
                ("image/png", width, height, png)
            } else {
                let (jpeg, width, height) = as_jpeg(&png).ok_or_else(gone)?;
                if jpeg.len() as u64 > max_bytes {
                    return Err(too_large(jpeg.len() as u64, max_bytes));
                }
                ("image/jpeg", width, height, jpeg)
            }
        }
    };
    Ok(ClipboardImage {
        id: item.id.clone(),
        size: if size == ImageSize::Thumb { "thumb" } else { "original" },
        mime,
        width,
        height,
        bytes: bytes.len() as u64,
        data: general_purpose::STANDARD.encode(&bytes),
    })
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::{image_of, max_bytes_of, size_of, text_items, text_items_with_rich, ClipboardHistoryItem, ImageSize, MAX_HTML_CHARS, MAX_TEXT_CHARS};

    fn item(id: &str, kind: &str, copied_at: i64, text: Option<String>) -> ClipboardHistoryItem {
        serde_json::from_value(json!({
            "id": id, "kind": kind, "hash": id, "createdAt": 0, "copiedAt": copied_at,
            "preview": "p", "text": text, "image": null
        }))
        .expect("item")
    }

    #[test]
    fn plugins_get_newest_text_items_without_images() {
        let items = vec![
            item("old", "text", 1, Some("old".into())),
            item("img", "image", 9, None),
            item("new", "text", 5, Some("x".repeat(MAX_TEXT_CHARS + 10))),
        ];
        let seen = text_items(&items, 10, false, false);
        assert_eq!(seen.iter().map(|item| item.id.as_str()).collect::<Vec<_>>(), vec!["new", "old"]);
        assert!(seen[0].truncated);
        assert_eq!(seen[0].text.chars().count(), MAX_TEXT_CHARS);
        assert!(!seen[1].truncated);
        assert_eq!(text_items(&items, 1, false, false).len(), 1);
    }

    #[test]
    fn masked_items_keep_their_flag_and_hide_the_text() {
        let mut secret = item("pw", "text", 3, Some("hunter2".into()));
        secret.masked = true;
        let seen = text_items(&[secret, item("plain", "text", 2, Some("hi".into()))], 10, true, false);
        assert!(seen[0].masked);
        assert_eq!(seen[0].text, "p");
        assert!(!seen[1].masked);
    }

    #[test]
    fn private_items_are_hidden_like_masked_ones_when_plugins_read_them() {
        let mut private = item("pm", "text", 3, Some("482913".into()));
        private.private = true;
        private.html = Some("<b>482913</b>".into());
        private.note = "bank".into();
        let seen = text_items_with_rich(&[private.clone()], 10, true, false, true);
        assert!(seen[0].masked);
        assert!(!seen[0].text.contains("4829"));
        assert!(seen[0].html.is_none());
        assert!(seen[0].note.is_none());
        let own = text_items(&[private], 10, false, false);
        assert_eq!(own[0].text, "482913");
    }

    fn picture(dir: &std::path::Path, side: u32) -> ClipboardHistoryItem {
        let pixels = image::RgbaImage::from_fn(side, side, |x, y| image::Rgba([(x * 7 % 256) as u8, (y * 13 % 256) as u8, ((x ^ y) % 256) as u8, 255]));
        let original = dir.join("original.png");
        let thumb = dir.join("thumb.png");
        pixels.save(&original).expect("original");
        super::super::store::make_thumbnail(&pixels).save(&thumb).expect("thumb");
        let size = std::fs::metadata(&original).expect("meta").len();
        serde_json::from_value(json!({
            "id": "img", "kind": "image", "hash": "h", "createdAt": 0, "copiedAt": 4, "preview": "Image", "text": null,
            "image": { "width": side, "height": side, "byteSize": size, "originalPath": original.to_string_lossy(), "thumbnailPath": thumb.to_string_lossy() }
        }))
        .expect("image item")
    }

    #[test]
    fn images_are_listed_only_when_asked_and_fetched_within_the_byte_limit() {
        let dir = std::env::temp_dir().join(format!("fuyu-clip-image-{}", std::process::id()));
        std::fs::create_dir_all(&dir).expect("dir");
        let items = vec![picture(&dir, 400), item("t", "text", 2, Some("hi".into()))];
        assert_eq!(text_items(&items, 10, true, false).len(), 1);
        let listed = serde_json::to_value(text_items(&items, 10, true, true)).expect("json");
        assert_eq!(listed[0]["kind"], "image");
        assert_eq!(listed[0]["image"]["width"], 400);
        assert_eq!(listed[1]["kind"], "text");
        assert!(listed[1].get("image").is_none());

        let thumb = image_of(&items, "img", ImageSize::Thumb, 1 << 20).expect("thumb");
        assert_eq!((thumb.mime, thumb.width), ("image/png", 128));
        let small = image_of(&items, "img", ImageSize::Thumb, 1024).map(|image| image.mime).map_err(|error| error.code);
        assert!(matches!(small.as_ref().map(|mime| *mime).map_err(String::as_str), Ok("image/jpeg") | Err("too-large")));
        let original = image_of(&items, "img", ImageSize::Original, 1 << 24).expect("original");
        assert_eq!(original.bytes, items[0].image.as_ref().expect("image").byte_size);
        assert_eq!(image_of(&items, "img", ImageSize::Original, 1024).err().map(|error| error.code).as_deref(), Some("too-large"));
        assert_eq!(image_of(&items, "t", ImageSize::Thumb, 1 << 20).err().map(|error| error.code).as_deref(), Some("not-found"));
        let mut hidden = items.clone();
        hidden[0].masked = true;
        assert_eq!(image_of(&hidden, "img", ImageSize::Thumb, 1 << 20).err().map(|error| error.code).as_deref(), Some("masked"));
        assert_eq!(size_of(Some("huge")).err().map(|error| error.code).as_deref(), Some("bad-params"));
        assert!(max_bytes_of(Some(10)).is_err());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn rich_history_exposes_files_html_and_metadata_without_leaking_masked_entries() {
        let rich_text: ClipboardHistoryItem = serde_json::from_value(json!({
            "id": "r1", "kind": "text", "hash": "h1", "createdAt": 0, "copiedAt": 20, "preview": "p",
            "text": "hello", "html": "<b>".to_string() + &"a".repeat(MAX_HTML_CHARS + 50),
            "note": "work", "favorite": true, "image": null, "source": { "path": "/a", "name": "Notes" }
        }))
        .expect("rich text");
        let files_item: ClipboardHistoryItem = serde_json::from_value(json!({
            "id": "f1", "kind": "files", "hash": "h2", "createdAt": 0, "copiedAt": 30, "preview": "a.txt",
            "files": ["/tmp/a.txt"], "image": null
        }))
        .expect("files");
        let masked_rich: ClipboardHistoryItem = serde_json::from_value(json!({
            "id": "m1", "kind": "text", "hash": "h3", "createdAt": 0, "copiedAt": 10, "preview": "****",
            "text": "secret", "html": "<p>secret</p>", "note": "secret-note", "masked": true, "image": null
        }))
        .expect("masked");
        let items = vec![rich_text, files_item, masked_rich];
        assert_eq!(text_items(&items, 10, true, false).len(), 2);
        let rich = serde_json::to_value(text_items_with_rich(&items, 10, true, false, true)).expect("json");
        assert_eq!(rich[0]["kind"], "files");
        assert_eq!(rich[0]["files"], json!(["/tmp/a.txt"]));
        assert_eq!(rich[1]["note"], "work");
        assert_eq!(rich[1]["sourceApp"], "Notes");
        assert_eq!(rich[1]["pinned"], true);
        assert_eq!(rich[1]["html"].as_str().unwrap().chars().count(), MAX_HTML_CHARS);
        assert_eq!(rich[2]["masked"], true);
        assert!(rich[2].get("html").is_none());
        assert!(rich[2].get("note").is_none());
    }
}
