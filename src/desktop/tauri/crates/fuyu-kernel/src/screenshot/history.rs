use std::{
    collections::HashMap,
    fs,
    path::{Path, PathBuf},
    sync::{
        atomic::{AtomicU32, Ordering},
        Mutex, PoisonError,
    },
    time::{Duration, SystemTime, UNIX_EPOCH},
};

use fuyu_base::private_files;
use serde::Serialize;

use super::history_text::{self, HistoryWord};
use super::picture::{thumbnail, Picture};

pub const DEFAULT_KEEP_DAYS: u32 = 7;
pub const KEEP_DAY_CHOICES: [u32; 5] = [0, 1, 7, 30, 90];

static KEEP_DAYS: AtomicU32 = AtomicU32::new(DEFAULT_KEEP_DAYS);
static THUMBNAILS: Mutex<Option<HashMap<PathBuf, (SystemTime, String)>>> = Mutex::new(None);
const THUMBNAIL_SUFFIX: &str = "thumb.txt";
const THUMBNAIL_PREFIX: &str = "data:image/png;base64,";

#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct HistoryItem {
    pub path: String,
    pub taken_at: i64,
    pub thumbnail: Option<String>,
    pub width: u32,
    pub height: u32,
    pub words: Option<Vec<Vec<HistoryWord>>>,
}

pub fn set_keep_days(days: u32) {
    let days = if KEEP_DAY_CHOICES.contains(&days) { days } else { DEFAULT_KEEP_DAYS };
    KEEP_DAYS.store(days, Ordering::SeqCst);
}

pub fn keep_for() -> Duration {
    Duration::from_secs(u64::from(KEEP_DAYS.load(Ordering::SeqCst)) * 24 * 60 * 60)
}

pub fn keeps_history() -> bool {
    !keep_for().is_zero()
}

pub fn png_files(dir: &Path) -> Vec<(SystemTime, PathBuf)> {
    let Ok(entries) = fs::read_dir(dir) else {
        return Vec::new();
    };
    let mut files: Vec<(SystemTime, PathBuf)> = entries
        .flatten()
        .filter(|entry| entry.path().extension().is_some_and(|extension| extension.eq_ignore_ascii_case("png")))
        .filter_map(|entry| Some((entry.metadata().ok()?.modified().ok()?, entry.path())))
        .collect();
    files.sort_by_key(|(modified, _)| std::cmp::Reverse(*modified));
    files
}

fn millis(time: SystemTime) -> i64 {
    time.duration_since(UNIX_EPOCH).map_or(0, |since| i64::try_from(since.as_millis()).unwrap_or(i64::MAX))
}

pub fn read_picture(path: &Path) -> Result<Picture, String> {
    let image = image::open(path).map_err(|error| format!("Failed to read {}: {error}", path.display()))?.into_rgba8();
    let (width, height) = image.dimensions();
    Ok(Picture { width, height, rgba: image.into_raw() })
}

fn thumbnail_file(png: &Path) -> PathBuf {
    png.with_extension(THUMBNAIL_SUFFIX)
}

fn cache_thumbnail(png: &Path, modified: SystemTime, data: &str) {
    THUMBNAILS.lock().unwrap_or_else(PoisonError::into_inner).get_or_insert_with(HashMap::new).insert(png.to_path_buf(), (modified, data.to_string()));
}

pub fn remember_thumbnail(png: &Path, data: &str) {
    let _ = private_files::write(&thumbnail_file(png), data.as_bytes());
    if let Ok(modified) = fs::metadata(png).and_then(|metadata| metadata.modified()) {
        cache_thumbnail(png, modified, data);
    }
}

pub fn remove_thumbnail(png: &Path) {
    let _ = fs::remove_file(thumbnail_file(png));
}

pub fn thumbnail_orphans(dir: &Path) -> Vec<PathBuf> {
    let Ok(entries) = fs::read_dir(dir) else {
        return Vec::new();
    };
    let ending = format!(".{THUMBNAIL_SUFFIX}");
    entries
        .flatten()
        .map(|entry| entry.path())
        .filter(|path| {
            let name = path.file_name().and_then(|name| name.to_str()).unwrap_or_default();
            name.to_ascii_lowercase().ends_with(&ending) && !path.with_file_name(format!("{}.png", &name[..name.len() - ending.len()])).is_file()
        })
        .collect()
}

fn thumbnail_of(path: &Path, modified: SystemTime) -> Option<String> {
    let cached = THUMBNAILS
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .as_ref()
        .and_then(|cache| cache.get(path).filter(|(when, _)| *when == modified).map(|(_, data)| data.clone()));
    if cached.is_some() {
        return cached;
    }
    let data = match fs::read_to_string(thumbnail_file(path)).ok().filter(|data| data.starts_with(THUMBNAIL_PREFIX)) {
        Some(data) => data,
        None => {
            let data = thumbnail(&read_picture(path).ok()?)?;
            let _ = private_files::write(&thumbnail_file(path), data.as_bytes());
            data
        }
    };
    cache_thumbnail(path, modified, &data);
    Some(data)
}

pub fn list(dir: &Path) -> Vec<HistoryItem> {
    let files = png_files(dir);
    if let Some(cache) = THUMBNAILS.lock().unwrap_or_else(PoisonError::into_inner).as_mut() {
        cache.retain(|path, _| files.iter().any(|(_, file)| file == path));
    }
    files
        .into_iter()
        .map(|(modified, path)| {
            let (width, height) = image::image_dimensions(&path).unwrap_or((0, 0));
            HistoryItem {
                thumbnail: thumbnail_of(&path, modified),
                width,
                height,
                taken_at: millis(modified),
                words: history_text::read(&path),
                path: path.display().to_string(),
            }
        })
        .collect()
}

pub fn history_file(dir: &Path, path: &str) -> Result<PathBuf, String> {
    let path = PathBuf::from(path);
    let inside = path.parent() == Some(dir) && path.extension().is_some_and(|extension| extension.eq_ignore_ascii_case("png"));
    if inside && path.is_file() {
        Ok(path)
    } else {
        Err("This screenshot is no longer in the history.".to_string())
    }
}

pub fn pin_origin(pointer: Option<(i32, i32)>, monitor: (i32, i32, u32, u32), size: (u32, u32)) -> (i32, i32) {
    let (left, top, width, height) = monitor;
    let span = |start: i32, extent: u32, inner: u32, at: Option<i32>| {
        let extent = i64::from(extent);
        let inner = i64::from(inner);
        let centre = at.map_or(i64::from(start) + extent / 2, i64::from);
        let lowest = i64::from(start);
        let highest = (lowest + extent - inner).max(lowest);
        i32::try_from((centre - inner / 2).clamp(lowest, highest)).unwrap_or(start)
    };
    (span(left, width, size.0, pointer.map(|point| point.0)), span(top, height, size.1, pointer.map(|point| point.1)))
}
