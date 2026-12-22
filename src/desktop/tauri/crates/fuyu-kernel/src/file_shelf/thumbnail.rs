use base64::{engine::general_purpose, Engine as _};
use image::ImageFormat;
use std::{
    collections::HashMap,
    fs,
    io::Cursor,
    path::Path,
    sync::{Mutex, PoisonError},
    time::SystemTime,
};

use super::convert::decode_with_orientation;

const THUMBNAIL_SIDE: u32 = 192;
const MAX_SOURCE_BYTES: u64 = 40 * 1024 * 1024;
const MAX_CACHED: usize = 256;

const IMAGE_EXTENSIONS: [&str; 6] = ["png", "jpg", "jpeg", "gif", "webp", "bmp"];

pub fn is_previewable(path: &str) -> bool {
    Path::new(path)
        .extension()
        .map(|extension| extension.to_string_lossy().to_lowercase())
        .is_some_and(|extension| IMAGE_EXTENSIONS.contains(&extension.as_str()))
}

#[derive(Default)]
pub struct Thumbnails {
    cache: Mutex<HashMap<(String, SystemTime), String>>,
}

impl Thumbnails {
    pub fn preview(&self, path: &str) -> Option<String> {
        if !is_previewable(path) {
            return None;
        }
        let metadata = fs::metadata(path).ok()?;
        if !metadata.is_file() || metadata.len() > MAX_SOURCE_BYTES {
            return None;
        }
        let key = (path.to_lowercase(), metadata.modified().ok()?);
        if let Some(url) = self.lock().get(&key) {
            return Some(url.clone());
        }

        let url = render(path)?;
        let mut cache = self.lock();
        if cache.len() >= MAX_CACHED {
            cache.clear();
        }
        cache.insert(key, url.clone());
        Some(url)
    }

    fn lock(&self) -> std::sync::MutexGuard<'_, HashMap<(String, SystemTime), String>> {
        self.cache.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

fn render(path: &str) -> Option<String> {
    let (image, orientation) = decode_with_orientation(Path::new(path)).ok()?;
    let mut thumbnail = image.thumbnail(THUMBNAIL_SIDE, THUMBNAIL_SIDE);
    drop(image);
    thumbnail.apply_orientation(orientation);
    let mut bytes = Cursor::new(Vec::new());
    thumbnail.write_to(&mut bytes, ImageFormat::Png).ok()?;
    Some(format!(
        "data:image/png;base64,{}",
        general_purpose::STANDARD.encode(bytes.into_inner())
    ))
}
