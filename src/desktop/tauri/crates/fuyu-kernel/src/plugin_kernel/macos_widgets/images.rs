use std::{
    collections::{BTreeMap, BTreeSet},
    fs,
    io::Cursor,
    path::Path,
};

use base64::{engine::general_purpose::STANDARD, Engine as _};
use fuyu_base::fs_write::replace_file;
use image::{ImageFormat, ImageReader};
use serde_json::{json, Value};
use sha2::{Digest, Sha256};

use super::MacosWidgetVariants;

pub const MAX_WIDGET_ICON_PX: u32 = 128;
pub const MAX_DATA_IMAGE_B64_BYTES: usize = 1024 * 1024;
pub const MAX_DATA_IMAGE_RAW_BYTES: usize = 768 * 1024;
pub const MAX_SOURCE_IMAGE_DIM: u32 = 1024;
pub const MAX_SOURCE_IMAGE_PIXELS: u64 = 1_048_576;
pub const MAX_IMAGES_PER_CARD: usize = 16;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PrescaledImage {
    pub file_name: String,
    pub png_bytes: Vec<u8>,
}

fn decode_data_image_to_png(data_url: &str) -> Option<PrescaledImage> {
    let lower = data_url.to_ascii_lowercase();
    let prefixes = [
        "data:image/png;base64,",
        "data:image/jpeg;base64,",
        "data:image/jpg;base64,",
        "data:image/gif;base64,",
        "data:image/webp;base64,",
    ];
    let prefix = prefixes.iter().find(|p| lower.starts_with(*p))?;
    let b64 = data_url.get(prefix.len()..)?.trim();
    if b64.is_empty() || b64.len() > MAX_DATA_IMAGE_B64_BYTES {
        return None;
    }
    let raw_bytes = STANDARD.decode(b64).ok()?;
    if raw_bytes.is_empty() || raw_bytes.len() > MAX_DATA_IMAGE_RAW_BYTES {
        return None;
    }
    let reader = ImageReader::new(Cursor::new(&raw_bytes)).with_guessed_format().ok()?;
    let (width, height) = reader.into_dimensions().ok()?;
    if width == 0
        || height == 0
        || width > MAX_SOURCE_IMAGE_DIM
        || height > MAX_SOURCE_IMAGE_DIM
        || (u64::from(width) * u64::from(height)) > MAX_SOURCE_IMAGE_PIXELS
    {
        return None;
    }
    let decoded = ImageReader::new(Cursor::new(&raw_bytes)).with_guessed_format().ok()?.decode().ok()?;
    let scaled = if width > MAX_WIDGET_ICON_PX || height > MAX_WIDGET_ICON_PX {
        decoded.thumbnail(MAX_WIDGET_ICON_PX, MAX_WIDGET_ICON_PX)
    } else {
        decoded
    };
    let mut png_bytes = Vec::new();
    scaled.write_to(&mut Cursor::new(&mut png_bytes), ImageFormat::Png).ok()?;

    let mut hasher = Sha256::new();
    hasher.update(&png_bytes);
    let hex_name = hasher.finalize()[..16].iter().map(|b| format!("{b:02x}")).collect::<String>();
    Some(PrescaledImage {
        file_name: format!("{hex_name}.png"),
        png_bytes,
    })
}

fn transform_value_with_cache(
    value: &mut Value,
    url_cache: &mut BTreeMap<String, Option<String>>,
    images: &mut BTreeMap<String, PrescaledImage>,
    decode_count: &mut usize,
) {
    match value {
        Value::Array(items) => {
            for item in items {
                transform_value_with_cache(item, url_cache, images, decode_count);
            }
        }
        Value::Object(map) => {
            let icon_outcome = map.get("icon").and_then(Value::as_object).and_then(|icon_obj| {
                let url = icon_obj.get("url").and_then(Value::as_str)?;
                let trimmed = url.trim();
                if !trimmed.to_ascii_lowercase().starts_with("data:image/") {
                    return Some(None);
                }
                if let Some(cached) = url_cache.get(trimmed) {
                    return Some(cached.clone());
                }
                if images.len() >= MAX_IMAGES_PER_CARD {
                    url_cache.insert(trimmed.to_string(), None);
                    return Some(None);
                }
                *decode_count += 1;
                let outcome = decode_data_image_to_png(trimmed).map(|img| {
                    let local = format!("images/{}", img.file_name);
                    images.entry(img.file_name.clone()).or_insert(img);
                    local
                });
                url_cache.insert(trimmed.to_string(), outcome.clone());
                Some(outcome)
            });
            if let Some(outcome) = icon_outcome {
                match outcome {
                    Some(local_path) => {
                        map.insert("icon".to_string(), json!({ "localPath": local_path }));
                    }
                    None => {
                        map.remove("icon");
                    }
                }
            }
            for (key, child) in map.iter_mut() {
                if key != "icon" {
                    transform_value_with_cache(child, url_cache, images, decode_count);
                }
            }
        }
        _ => {}
    }
}

pub(super) fn prescale_variants_icons(variants: &mut MacosWidgetVariants) -> (Vec<PrescaledImage>, usize) {
    let mut url_cache = BTreeMap::new();
    let mut images = BTreeMap::new();
    let mut decode_count = 0;
    transform_value_with_cache(&mut variants.small, &mut url_cache, &mut images, &mut decode_count);
    transform_value_with_cache(&mut variants.medium, &mut url_cache, &mut images, &mut decode_count);
    transform_value_with_cache(&mut variants.large, &mut url_cache, &mut images, &mut decode_count);
    (images.into_values().collect(), decode_count)
}

pub(super) fn pending_new_image_bytes(shared_dir: &Path, images: &[PrescaledImage]) -> usize {
    let images_dir = shared_dir.join("images");
    images
        .iter()
        .filter(|img| !images_dir.join(&img.file_name).exists())
        .map(|img| img.png_bytes.len())
        .sum()
}

pub(super) fn flush_prescaled_images(shared_dir: &Path, images: &[PrescaledImage]) -> Result<(), String> {
    if images.is_empty() {
        return Ok(());
    }
    let images_dir = shared_dir.join("images");
    fs::create_dir_all(&images_dir).map_err(|e| format!("failed to create widget images dir: {e}"))?;
    for img in images {
        let full_path = images_dir.join(&img.file_name);
        if !full_path.exists() {
            replace_file(&full_path, &img.png_bytes)
                .map_err(|e| format!("failed to write widget icon {}: {e}", img.file_name))?;
        }
    }
    Ok(())
}

fn collect_referenced_image_names(value: &Value, out: &mut BTreeSet<String>) {
    match value {
        Value::Array(items) => {
            for item in items {
                collect_referenced_image_names(item, out);
            }
        }
        Value::Object(map) => {
            if let Some(local_path) = map.get("localPath").and_then(Value::as_str) {
                if let Some(name) = local_path.strip_prefix("images/") {
                    if !name.is_empty() {
                        out.insert(name.to_string());
                    }
                }
            }
            for child in map.values() {
                collect_referenced_image_names(child, out);
            }
        }
        _ => {}
    }
}

pub(super) fn prune_unreferenced_images(shared_dir: &Path) {
    let images_dir = shared_dir.join("images");
    let Ok(image_entries) = fs::read_dir(&images_dir) else {
        return;
    };
    let mut referenced = BTreeSet::new();
    if let Ok(card_entries) = fs::read_dir(shared_dir.join("cards")) {
        for entry in card_entries.filter_map(Result::ok) {
            let path = entry.path();
            if path.extension().and_then(|e| e.to_str()) != Some("json") {
                continue;
            }
            if let Ok(raw) = fs::read_to_string(&path) {
                if let Ok(parsed) = serde_json::from_str::<Value>(&raw) {
                    collect_referenced_image_names(&parsed, &mut referenced);
                }
            }
        }
    }
    for entry in image_entries.filter_map(Result::ok) {
        let path = entry.path();
        if path.extension().and_then(|e| e.to_str()) != Some("png") {
            continue;
        }
        let keep = path
            .file_name()
            .and_then(|n| n.to_str())
            .is_some_and(|name| referenced.contains(name));
        if !keep {
            let _ = fs::remove_file(&path);
        }
    }
}
