use std::{
    fmt, fs,
    io::Cursor,
    path::{Path, PathBuf},
};

use image::{ImageFormat, ImageReader};
use serde::Serialize;
use tauri::AppHandle;

use super::output::Picture;

const FOLDER: &str = "kept";
pub(crate) const MAX_IMPORT_BYTES: usize = 25 * 1024 * 1024;
pub(crate) const MAX_RGBA_BYTES: u64 = 128 * 1024 * 1024;

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ImportedKeptImage {
    pub path: String,
    pub thumbnail: Option<String>,
    pub text: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum ImportError {
    EmptyOrTooLarge,
    UnsupportedFormat,
    Corrupt,
    Save(String),
}

impl fmt::Display for ImportError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::EmptyOrTooLarge => formatter.write_str("The image is empty or over 25 MB."),
            Self::UnsupportedFormat => formatter.write_str("Only PNG, JPEG, WebP, GIF or BMP images are supported."),
            Self::Corrupt => formatter.write_str("Could not read this image; the file may be damaged."),
            Self::Save(detail) => write!(formatter, "Could not save the task image: {detail}"),
        }
    }
}

pub(super) fn folder(history: &Path) -> PathBuf {
    history.join(FOLDER)
}

fn free_name_for_stem(folder: &Path, stem: &str) -> PathBuf {
    let mut path = folder.join(format!("{stem}.png"));
    let mut next = 2;
    while path.exists() {
        path = folder.join(format!("{stem}_{next}.png"));
        next += 1;
    }
    path
}

fn free_name(folder: &Path, source: &Path) -> PathBuf {
    let stem = source.file_stem().and_then(|stem| stem.to_str()).filter(|stem| !stem.is_empty()).unwrap_or("Fuyu");
    free_name_for_stem(folder, stem)
}

fn stem_from_hint(hint: Option<&str>) -> String {
    let candidate = hint
        .filter(|raw| !raw.trim().is_empty())
        .and_then(|raw| Path::new(raw).file_name())
        .and_then(|name| Path::new(name).file_stem())
        .and_then(|stem| stem.to_str())
        .map(super::output::sanitized_name)
        .filter(|clean| !clean.is_empty());
    candidate.unwrap_or_else(|| format!("Todo_{}", chrono::Local::now().format("%Y-%m-%d_%H-%M-%S")))
}

pub(super) fn keep(history: &Path, source: &Path) -> Result<PathBuf, String> {
    let folder = folder(history);
    if source.parent() == Some(folder.as_path()) && source.is_file() {
        return Ok(source.to_path_buf());
    }
    fs::create_dir_all(&folder).map_err(|error| format!("Failed to create {}: {error}", folder.display()))?;
    let target = free_name(&folder, source);
    fs::copy(source, &target).map_err(|error| format!("Failed to keep {}: {error}", source.display()))?;
    Ok(target)
}

pub(super) fn kept_file(history: &Path, path: &str) -> Result<PathBuf, String> {
    let path = PathBuf::from(path);
    let inside = path.parent() == Some(folder(history).as_path()) && path.extension().is_some_and(|extension| extension.eq_ignore_ascii_case("png"));
    if inside && path.is_file() {
        Ok(path)
    } else {
        Err("This picture is gone.".to_string())
    }
}

pub(super) fn remove_kept_file(history: &Path, path: &str) -> Result<bool, String> {
    let raw = path.trim();
    if raw.is_empty() {
        return Err("This picture cannot be removed.".to_string());
    }
    let candidate = PathBuf::from(raw);
    if !candidate.is_absolute()
        || candidate
            .components()
            .any(|part| matches!(part, std::path::Component::ParentDir | std::path::Component::CurDir))
    {
        return Err("This picture cannot be removed.".to_string());
    }
    let kept_dir = folder(history);
    let inside = candidate.parent() == Some(kept_dir.as_path())
        && candidate.extension().is_some_and(|extension| extension.eq_ignore_ascii_case("png"));
    if !inside {
        return Err("This picture cannot be removed.".to_string());
    }
    let meta = match fs::symlink_metadata(&candidate) {
        Ok(meta) => meta,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(false),
        Err(error) => return Err(format!("Failed to inspect {}: {error}", candidate.display())),
    };
    if meta.file_type().is_symlink() || !meta.file_type().is_file() {
        return Err("This picture cannot be removed.".to_string());
    }
    if let (Ok(canon_kept), Ok(canon_parent)) = (kept_dir.canonicalize(), candidate.parent().unwrap_or(&kept_dir).canonicalize()) {
        if canon_parent != canon_kept {
            return Err("This picture cannot be removed.".to_string());
        }
    }
    match fs::remove_file(&candidate) {
        Ok(()) => Ok(true),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(false),
        Err(error) => Err(format!("Failed to remove {}: {error}", candidate.display())),
    }
}

pub(super) fn read_allowed_picture(history: &Path, path: &str) -> Result<(PathBuf, Picture), String> {
    let allowed = super::history::history_file(history, path).or_else(|_| kept_file(history, path))?;
    let picture = super::history::read_picture(&allowed)?;
    Ok((allowed, picture))
}

pub(crate) fn rgba_fits(width: u32, height: u32) -> bool {
    width > 0 && height > 0 && u64::from(width).saturating_mul(u64::from(height)).saturating_mul(4) <= MAX_RGBA_BYTES
}

pub(crate) fn decode_checked<R: std::io::BufRead + std::io::Seek>(
    open: impl Fn() -> std::io::Result<R>,
) -> Result<(u32, u32, Vec<u8>), ImportError> {
    let probe = ImageReader::new(open().map_err(|_| ImportError::Corrupt)?).with_guessed_format().map_err(|_| ImportError::Corrupt)?;
    if !matches!(probe.format(), Some(ImageFormat::Png | ImageFormat::Jpeg | ImageFormat::WebP | ImageFormat::Gif | ImageFormat::Bmp)) {
        return Err(ImportError::UnsupportedFormat);
    }
    let (width, height) = probe.into_dimensions().map_err(|_| ImportError::Corrupt)?;
    if !rgba_fits(width, height) {
        return Err(ImportError::Corrupt);
    }
    let decoded = ImageReader::new(open().map_err(|_| ImportError::Corrupt)?)
        .with_guessed_format()
        .map_err(|_| ImportError::Corrupt)?
        .decode()
        .map_err(|_| ImportError::Corrupt)?
        .into_rgba8();
    let (dw, dh) = decoded.dimensions();
    rgba_fits(dw, dh).then(|| (dw, dh, decoded.into_raw())).ok_or(ImportError::Corrupt)
}

fn save_imported_picture(history: &Path, picture: Picture, name_hint: Option<&str>, run_ocr: bool) -> Result<ImportedKeptImage, ImportError> {
    if !super::pixels_fit(picture.rgba.len(), picture.width, picture.height) || !rgba_fits(picture.width, picture.height) {
        return Err(ImportError::Corrupt);
    }
    let png = super::output::encode_png(&picture).map_err(ImportError::Save)?;
    let folder = folder(history);
    fs::create_dir_all(&folder).map_err(|error| ImportError::Save(error.to_string()))?;
    let target = free_name_for_stem(&folder, &stem_from_hint(name_hint));
    fs::write(&target, png).map_err(|error| ImportError::Save(error.to_string()))?;
    let thumbnail = super::output::thumbnail(&picture);
    let text = if run_ocr {
        crate::platform::ocr::recognize(picture.width, picture.height, &picture.rgba).unwrap_or_default()
    } else {
        String::new()
    };
    Ok(ImportedKeptImage { path: target.display().to_string(), thumbnail, text })
}

pub(super) fn import_bytes(history: &Path, bytes: &[u8], name_hint: Option<&str>, run_ocr: bool) -> Result<ImportedKeptImage, ImportError> {
    if bytes.is_empty() || bytes.len() > MAX_IMPORT_BYTES {
        return Err(ImportError::EmptyOrTooLarge);
    }
    let (width, height, rgba) = decode_checked(|| Ok(Cursor::new(bytes)))?;
    save_imported_picture(history, Picture { width, height, rgba }, name_hint, run_ocr)
}

#[tauri::command]
pub async fn screenshot_import_kept_image(app: AppHandle, request: tauri::ipc::Request<'_>) -> Result<ImportedKeptImage, String> {
    let tauri::ipc::InvokeBody::Raw(body) = request.body() else {
        return Err(ImportError::UnsupportedFormat.to_string());
    };
    let dir = super::history_dir(&app)?;
    let name_hint = request
        .headers()
        .get("x-file-name")
        .and_then(|value| value.to_str().ok())
        .and_then(super::percent_decode);
    let run_ocr = request
        .headers()
        .get("x-ocr")
        .and_then(|value| value.to_str().ok())
        != Some("false");
    let bytes = body.clone();
    tauri::async_runtime::spawn_blocking(move || import_bytes(&dir, &bytes, name_hint.as_deref(), run_ocr).map_err(|error| error.to_string()))
        .await
        .map_err(|error| format!("Failed to import the task image: {error}"))?
}

#[tauri::command]
pub async fn screenshot_paste_kept_image(app: AppHandle, ocr: Option<bool>) -> Result<Option<ImportedKeptImage>, String> {
    let dir = super::history_dir(&app)?;
    let run_ocr = ocr.unwrap_or(true);
    tauri::async_runtime::spawn_blocking(move || {
        let Some(pasted) =
            crate::clipboard_history::clipboard_io::read_image_for_paste().map_err(|error| error.to_string())?
        else {
            return Ok(None);
        };
        save_imported_picture(
            &dir,
            Picture { width: pasted.width, height: pasted.height, rgba: pasted.rgba },
            pasted.name.as_deref(),
            run_ocr,
        )
        .map(Some)
        .map_err(|error| error.to_string())
    })
    .await
    .map_err(|error| format!("Failed to paste the task image: {error}"))?
}

#[tauri::command]
pub async fn screenshot_kept_text(app: AppHandle, path: String) -> Result<String, String> {
    let dir = super::history_dir(&app)?;
    tauri::async_runtime::spawn_blocking(move || {
        let (_, picture) = read_allowed_picture(&dir, &path)?;
        Ok(crate::platform::ocr::recognize(picture.width, picture.height, &picture.rgba).unwrap_or_default())
    })
    .await
    .map_err(|error| format!("Failed to read the screenshot text: {error}"))?
}

#[tauri::command]
pub async fn screenshot_remove_kept_image(app: AppHandle, path: String) -> Result<bool, String> {
    let dir = super::history_dir(&app)?;
    tauri::async_runtime::spawn_blocking(move || remove_kept_file(&dir, &path))
        .await
        .map_err(|error| format!("Failed to remove the task image: {error}"))?
}
