use std::{
    collections::VecDeque,
    path::{Path, PathBuf},
    sync::{Mutex, PoisonError},
};

use serde::{Deserialize, Serialize};

use crate::user_error::UserError;

use super::{control::failed, format, trim};

pub(crate) const MIN_TRIM_SECONDS: f64 = 0.2;
pub(crate) const FULL_RANGE_EPSILON: f64 = 0.05;
const MAX_TRACKED_FILES: usize = 32;
const MAX_PREVIEW_BYTES: u64 = 256 * 1024 * 1024;

static TRACKED_FILES: Mutex<VecDeque<PathBuf>> = Mutex::new(VecDeque::new());

#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct TrimRange {
    pub(crate) start_sec: f64,
    pub(crate) end_sec: f64,
    pub(crate) duration_sec: f64,
}

impl TrimRange {
    pub(crate) fn is_full(&self) -> bool {
        self.start_sec <= FULL_RANGE_EPSILON && (self.duration_sec - self.end_sec) <= FULL_RANGE_EPSILON
    }

    pub(crate) fn span(&self) -> f64 {
        (self.end_sec - self.start_sec).max(0.0)
    }
}

#[derive(Clone, Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ExportRequest {
    pub(crate) source_path: String,
    pub(crate) start_sec: f64,
    pub(crate) end_sec: f64,
    pub(crate) duration_sec: f64,
    pub(crate) destination_path: Option<String>,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ExportResult {
    pub(crate) path: String,
    pub(crate) reused_source: bool,
    pub(crate) seconds: f64,
}

fn invalid_range(detail: &str) -> UserError {
    UserError::new("recording.invalidRange", "The selected trim range is invalid.").detail(detail)
}

fn invalid_file(detail: impl std::fmt::Display) -> UserError {
    UserError::new("recording.invalidFile", "The recording file is unavailable or unsupported.").detail(detail)
}

pub(crate) fn validate_trim_range(start_sec: f64, end_sec: f64, duration_sec: f64) -> Result<TrimRange, UserError> {
    if !start_sec.is_finite() || !end_sec.is_finite() || !duration_sec.is_finite() {
        return Err(invalid_range("Non-finite timestamp."));
    }
    if duration_sec <= 0.0 {
        return Err(invalid_range("Duration must be greater than zero."));
    }
    if start_sec < 0.0 || end_sec <= start_sec {
        return Err(invalid_range("Start time must be >= 0 and less than end time."));
    }
    if end_sec > duration_sec + FULL_RANGE_EPSILON {
        return Err(invalid_range("End time exceeds recording duration."));
    }
    let clamped_end = end_sec.min(duration_sec);
    let min_span = MIN_TRIM_SECONDS.min(duration_sec);
    if clamped_end - start_sec + 1e-6 < min_span {
        return Err(invalid_range("Trimmed clip is too short."));
    }
    Ok(TrimRange { start_sec, end_sec: clamped_end, duration_sec })
}

pub(crate) fn cache_dir() -> PathBuf {
    std::env::temp_dir().join("fuyu-recording-cache")
}

fn normalized_key(path: &Path) -> PathBuf {
    std::fs::canonicalize(path).unwrap_or_else(|_| path.to_path_buf())
}

pub(crate) fn track_recording(path: &Path) {
    let key = normalized_key(path);
    let mut tracked = TRACKED_FILES.lock().unwrap_or_else(PoisonError::into_inner);
    if tracked.iter().any(|existing| existing == &key) {
        return;
    }
    if tracked.len() >= MAX_TRACKED_FILES {
        tracked.pop_front();
    }
    tracked.push_back(key);
}

pub(crate) fn is_tracked(path: &Path) -> bool {
    let key = normalized_key(path);
    TRACKED_FILES.lock().unwrap_or_else(PoisonError::into_inner).iter().any(|existing| existing == &key)
}

pub(crate) fn untrack_recording(path: &Path) {
    let key = normalized_key(path);
    TRACKED_FILES.lock().unwrap_or_else(PoisonError::into_inner).retain(|existing| existing != &key);
}

fn is_media_extension(path: &Path) -> bool {
    path.extension()
        .and_then(|ext| ext.to_str())
        .is_some_and(|ext| ext.eq_ignore_ascii_case("mp4") || ext.eq_ignore_ascii_case("gif"))
}

pub(crate) fn validate_media_file(path: &Path) -> Result<PathBuf, UserError> {
    if !is_media_extension(path) {
        return Err(invalid_file("Only MP4 and GIF recording files are supported."));
    }
    let meta = std::fs::metadata(path).map_err(|error| invalid_file(format!("{}: {error}", path.display())))?;
    if !meta.is_file() {
        return Err(invalid_file("Path is not a file."));
    }
    Ok(path.to_path_buf())
}

#[cfg(windows)]
fn clipboard_path_string(path: &Path) -> String {
    let canonical = std::fs::canonicalize(path).unwrap_or_else(|_| path.to_path_buf());
    let text = canonical.to_string_lossy().to_string();
    text.strip_prefix(r"\\?\").unwrap_or(&text).to_string()
}

pub(crate) fn copy_file_to_clipboard(path: &Path) -> Result<(), UserError> {
    let valid = validate_media_file(path)?;
    #[cfg(windows)]
    {
        let file = clipboard_path_string(&valid);
        let _clipboard = clipboard_win::Clipboard::new_attempts(10)
            .map_err(|error| failed(format!("Failed to open the clipboard: {error}")))?;
        clipboard_win::raw::set_file_list_with(&[file], clipboard_win::options::DoClear)
            .map_err(|error| failed(format!("Failed to copy the file to the clipboard: {error}")))?;
        Ok(())
    }
    #[cfg(target_os = "macos")]
    {
        let text = valid.to_string_lossy().to_string();
        if crate::macos::pasteboard::write_files(&[text]) {
            Ok(())
        } else {
            Err(failed("Failed to copy the file to the pasteboard."))
        }
    }
    #[cfg(not(any(windows, target_os = "macos")))]
    {
        let _ = valid;
        Err(failed("Copying files to the clipboard is not supported on this platform."))
    }
}

pub(crate) fn read_preview_bytes(path: &Path) -> Result<Vec<u8>, UserError> {
    let valid = validate_media_file(path)?;
    let meta = std::fs::metadata(&valid).map_err(|error| invalid_file(error.to_string()))?;
    if meta.len() > MAX_PREVIEW_BYTES {
        return Err(invalid_file("Recording file exceeds the preview size limit."));
    }
    std::fs::read(&valid).map_err(|error| invalid_file(format!("Could not read preview file: {error}")))
}

fn resolve_destination(source: &Path, destination: Option<&Path>, extension: &str) -> Result<PathBuf, UserError> {
    if let Some(target) = destination {
        if let Some(parent) = target.parent() {
            if !parent.as_os_str().is_empty() {
                std::fs::create_dir_all(parent).map_err(|error| failed(format!("Failed to create {}: {error}", parent.display())))?;
            }
        }
        return Ok(target.to_path_buf());
    }
    let parent = source.parent().ok_or_else(|| invalid_file("Source file has no parent folder."))?;
    std::fs::create_dir_all(parent).map_err(|error| failed(format!("Failed to create {}: {error}", parent.display())))?;
    Ok(format::file_name_in(parent, chrono::Local::now(), extension))
}

pub(crate) fn export_mp4(source: &Path, range: TrimRange, destination: Option<&Path>) -> Result<ExportResult, UserError> {
    let valid = validate_media_file(source)?;
    if !valid.extension().and_then(|ext| ext.to_str()).is_some_and(|ext| ext.eq_ignore_ascii_case("mp4")) {
        return Err(invalid_file("MP4 export requires an MP4 source recording."));
    }
    let target = resolve_destination(&valid, destination, "mp4")?;
    let reused_source = if range.is_full() {
        if normalized_key(&valid) != normalized_key(&target) {
            std::fs::copy(&valid, &target).map_err(|error| failed(format!("Failed to copy recording: {error}")))?;
        }
        true
    } else {
        trim::trim_mp4(&valid, &target, range.start_sec, range.end_sec)?;
        false
    };
    track_recording(&target);
    Ok(ExportResult {
        path: target.display().to_string(),
        reused_source,
        seconds: range.span(),
    })
}

pub(crate) fn export_gif(source: &Path, range: TrimRange, destination: Option<&Path>) -> Result<ExportResult, UserError> {
    let valid = validate_media_file(source)?;
    let target = resolve_destination(&valid, destination, "gif")?;
    let is_gif = valid.extension().and_then(|ext| ext.to_str()).is_some_and(|ext| ext.eq_ignore_ascii_case("gif"));
    let reused_source = if is_gif {
        if normalized_key(&valid) != normalized_key(&target) {
            std::fs::copy(&valid, &target).map_err(|error| failed(format!("Failed to copy GIF: {error}")))?;
        }
        true
    } else {
        trim::export_gif_from_mp4(&valid, &target, range.start_sec, range.end_sec)?;
        false
    };
    track_recording(&target);
    Ok(ExportResult {
        path: target.display().to_string(),
        reused_source,
        seconds: range.span(),
    })
}

pub(crate) fn cleanup_cache_dir(dir: &Path, keep: Option<&Path>) -> usize {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return 0;
    };
    let keep_key = keep.map(normalized_key);
    let mut removed = 0usize;
    for entry in entries.flatten() {
        let path = entry.path();
        if !path.is_file() {
            continue;
        }
        if keep_key.as_ref().is_some_and(|kept| kept == &normalized_key(&path)) {
            continue;
        }
        if std::fs::remove_file(&path).is_ok() {
            untrack_recording(&path);
            removed += 1;
        }
    }
    if std::fs::read_dir(dir).ok().is_some_and(|mut iter| iter.next().is_none()) {
        let _ = std::fs::remove_dir(dir);
    }
    removed
}

fn is_inside_dir(path: &Path, dir: &Path) -> bool {
    let dir_key = normalized_key(dir);
    normalized_key(path).starts_with(&dir_key)
}

pub(crate) fn discard_recording(path: &Path, cache: &Path) -> Result<usize, UserError> {
    let mut removed = 0usize;
    let allowed = is_tracked(path) || is_inside_dir(path, cache);
    if !allowed {
        return Err(invalid_file("Refusing to remove an untracked file outside the recording cache."));
    }
    if path.exists() {
        if !is_media_extension(path) {
            return Err(invalid_file("Only MP4 and GIF recording files can be discarded."));
        }
        std::fs::remove_file(path).map_err(|error| failed(format!("Failed to remove {}: {error}", path.display())))?;
        removed += 1;
    }
    untrack_recording(path);
    removed += cleanup_cache_dir(cache, None);
    Ok(removed)
}
