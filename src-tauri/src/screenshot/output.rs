use std::{
    fs,
    path::{Path, PathBuf},
    sync::OnceLock,
    thread,
    time::{Duration, SystemTime},
};

use image::{
    codecs::png::{CompressionType, FilterType, PngEncoder},
    ExtendedColorType, ImageEncoder,
};
use tauri::{AppHandle, Emitter, Manager};

use super::clipboard::put_on_clipboard;
use super::save_format::SaveFormat;
use crate::user_error::UserError;
use super::session::PixelRect;

const FOLDER: &str = "screenshots";
const KEEP_FILES: usize = 100;

pub(super) type Png = std::sync::Arc<Vec<u8>>;

pub(super) struct Picture {
    pub(super) width: u32,
    pub(super) height: u32,
    pub(super) rgba: Vec<u8>,
}

pub(super) fn lay_over(picture: &mut Picture, at: PixelRect, pixels: &[u8]) -> bool {
    let fits = |start: u32, length: u32, limit: u32| start.checked_add(length).is_some_and(|end| end <= limit);
    let Some(canvas_bytes) = (picture.width as usize).checked_mul(picture.height as usize).and_then(|px| px.checked_mul(4)) else {
        return false;
    };
    if picture.rgba.len() < canvas_bytes
        || !super::pixels_fit(pixels.len(), at.width, at.height)
        || !fits(at.x, at.width, picture.width)
        || !fits(at.y, at.height, picture.height)
    {
        return false;
    }
    let (row, patch_row) = (picture.width as usize * 4, at.width as usize * 4);
    for (index, line) in pixels.chunks_exact(patch_row).enumerate() {
        let start = (at.y as usize + index) * row + at.x as usize * 4;
        picture.rgba[start..start + patch_row].copy_from_slice(line);
    }
    true
}

pub(super) fn encode_png(picture: &Picture) -> Result<Vec<u8>, String> {
    let mut png = Vec::with_capacity(picture.rgba.len() / 4);
    PngEncoder::new_with_quality(&mut png, CompressionType::Fast, FilterType::Up)
        .write_image(&picture.rgba, picture.width, picture.height, ExtendedColorType::Rgba8)
        .map_err(|error| format!("Failed to encode the screenshot: {error}"))?;
    Ok(png)
}

#[cfg_attr(not(windows), allow(dead_code))]
pub(super) fn dib(picture: &Picture) -> Vec<u8> {
    const HEADER: u32 = 40;
    let Some(row) = (picture.width as usize).checked_mul(4).filter(|&bytes| bytes > 0) else {
        return Vec::new();
    };
    let Some(expected) = row.checked_mul(picture.height as usize) else {
        return Vec::new();
    };
    if picture.height == 0 || picture.rgba.len() < expected {
        return Vec::new();
    }
    let mut out = Vec::with_capacity(HEADER as usize + picture.rgba.len());
    for field in [HEADER, picture.width, picture.height] {
        out.extend_from_slice(&field.to_le_bytes());
    }
    out.extend_from_slice(&1u16.to_le_bytes());
    out.extend_from_slice(&32u16.to_le_bytes());
    out.extend_from_slice(&0u32.to_le_bytes());
    out.extend_from_slice(&(picture.rgba.len() as u32).to_le_bytes());
    out.extend_from_slice(&[0; 16]);
    for line in picture.rgba.chunks_exact(row).rev() {
        for &[red, green, blue, alpha] in line.as_chunks::<4>().0 {
            out.extend_from_slice(&[blue, green, red, alpha]);
        }
    }
    out
}

pub(super) fn file_name_in(folder: &Path, stem: &str, extension: &str) -> PathBuf {
    let mut path = folder.join(format!("{stem}.{extension}"));
    let mut next = 2;
    while path.exists() {
        path = folder.join(format!("{stem}_{next}.{extension}"));
        next += 1;
    }
    path
}

fn write_file(folder: &Path, stem: &str, bytes: &[u8], extension: &str) -> Result<PathBuf, String> {
    fs::create_dir_all(folder).map_err(|error| format!("Failed to create {}: {error}", folder.display()))?;
    let path = file_name_in(folder, stem, extension);
    fs::write(&path, bytes).map_err(|error| format!("Failed to write {}: {error}", path.display()))?;
    Ok(path)
}

static SCREENSHOTS_DIR: OnceLock<PathBuf> = OnceLock::new();

pub(super) fn screenshots_dir(app: &AppHandle) -> Option<PathBuf> {
    if let Some(dir) = SCREENSHOTS_DIR.get() {
        return Some(dir.clone());
    }
    let dir = crate::home_dir::fuyu_home(app.path()).ok()?.join(FOLDER);
    Some(SCREENSHOTS_DIR.get_or_init(|| dir).clone())
}

pub(crate) fn is_screenshot_file(path: &Path) -> bool {
    SCREENSHOTS_DIR.get().is_some_and(|dir| path.parent() == Some(dir.as_path()))
}

pub(super) fn keep_png(app: &AppHandle, png: &[u8]) -> Result<PathBuf, String> {
    let dir = screenshots_dir(app).ok_or_else(|| "The app data folder is unavailable.".to_string())?;
    let path = write_file(&dir, &super::file_name::stem(None, chrono::Local::now(), None), png, "png")?;
    thread::spawn(move || prune(&dir));
    let (indexed, app) = (path.clone(), app.clone());
    thread::spawn(move || {
        if super::history_text::index(&indexed) {
            let _ = app.emit(super::HISTORY_EVENT, ());
        }
    });
    Ok(path)
}

pub(super) fn prune(dir: &Path) {
    let mut files = super::history::png_files(dir);
    for path in stale(&mut files, SystemTime::now(), super::history::keep_for()) {
        let _ = fs::remove_file(&path);
        super::history_text::remove(&path);
        super::history::remove_thumbnail(&path);
    }
    for path in super::history_text::orphans(dir).into_iter().chain(super::history::thumbnail_orphans(dir)) {
        let _ = fs::remove_file(path);
    }
}

pub(super) fn stale(files: &mut [(SystemTime, PathBuf)], now: SystemTime, keep_for: Duration) -> Vec<PathBuf> {
    files.sort_by_key(|(modified, _)| std::cmp::Reverse(*modified));
    files
        .iter()
        .enumerate()
        .filter(|(index, (modified, _))| *index >= KEEP_FILES || now.duration_since(*modified).is_ok_and(|age| age > keep_for))
        .map(|(_, (_, path))| path.clone())
        .collect()
}

pub(super) fn prune_at_start(app: &AppHandle) {
    if let Some(dir) = screenshots_dir(app) {
        thread::spawn(move || prune(&dir));
    }
}

pub(super) fn copy_file(path: &Path) -> Result<(), String> {
    let picture = super::history::read_picture(path)?;
    let png = fs::read(path).map_err(|error| format!("Failed to read {}: {error}", path.display()))?;
    put_on_clipboard(&picture, &png, Some(path))
}

pub(super) fn thumbnail(picture: &Picture) -> Option<String> {
    use base64::Engine;
    const BOX: (u32, u32) = (192, 108);
    let row = (picture.width as usize).checked_mul(4).filter(|&bytes| bytes > 0)?;
    let expected = row.checked_mul(picture.height as usize)?;
    if picture.height == 0 || picture.rgba.len() < expected {
        return None;
    }
    let scale = (f64::from(BOX.0) / f64::from(picture.width)).min(f64::from(BOX.1) / f64::from(picture.height)).min(1.0);
    let size = (((f64::from(picture.width) * scale).round() as u32).max(1), ((f64::from(picture.height) * scale).round() as u32).max(1));
    let small = image::RgbaImage::from_fn(size.0, size.1, |x, y| {
        let sx = ((f64::from(x) + 0.5) / scale).min(f64::from(picture.width - 1)) as usize;
        let sy = ((f64::from(y) + 0.5) / scale).min(f64::from(picture.height - 1)) as usize;
        let at = sy * row + sx * 4;
        image::Rgba([picture.rgba[at], picture.rgba[at + 1], picture.rgba[at + 2], picture.rgba[at + 3]])
    });
    let png = encode_png(&Picture { width: size.0, height: size.1, rgba: small.into_raw() }).ok()?;
    Some(format!("data:image/png;base64,{}", base64::engine::general_purpose::STANDARD.encode(png)))
}

pub(super) fn save(picture: &Picture, png: &[u8], folder: Option<&str>, default_name: &str, format: SaveFormat, stem: &str) -> Result<PathBuf, UserError> {
    let folder = match folder.map(str::trim).filter(|folder| !folder.is_empty()) {
        Some(folder) => chosen_folder(folder)?,
        None => crate::system::pictures_dir().ok_or_else(|| super::errors::failed("The Pictures folder is unavailable."))?.join(sanitized_name(default_name)),
    };
    let bytes = format.bytes(picture, png).map_err(super::errors::failed)?;
    write_file(&folder, stem, &bytes, format.extension()).map_err(super::errors::failed)
}

const FOLDER_EXAMPLE: &str = if cfg!(windows) { "D:\\Screenshots" } else { "/Users/you/Pictures/Screenshots" };

pub(super) fn chosen_folder(folder: &str) -> Result<PathBuf, UserError> {
    let path = PathBuf::from(folder);
    if path.is_absolute() && !path.components().any(|part| matches!(part, std::path::Component::ParentDir)) {
        Ok(path)
    } else {
        Err(super::errors::save_folder(folder, FOLDER_EXAMPLE))
    }
}

pub(crate) fn sanitized_name(name: &str) -> String {
    let name: String = name.chars().filter(|c| !matches!(c, '<' | '>' | ':' | '"' | '/' | '\\' | '|' | '?' | '*') && !c.is_control()).collect();
    let name = name.trim().trim_end_matches('.').to_string();
    if name.is_empty() { "Fuyu".to_string() } else { name }
}
