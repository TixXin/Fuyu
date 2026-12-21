use std::collections::BTreeMap;
use std::fs;
use std::io::Cursor;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, OnceLock, PoisonError};
use std::time::UNIX_EPOCH;

use image::imageops::FilterType;
use image::{GenericImageView, ImageFormat};
use ring::hmac;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use tauri::AppHandle;
use tauri_plugin_dialog::{DialogExt, FilePath};

use crate::desktop_widgets::geometry::is_desktop_widgets_label;
use crate::fs_write::replace_file;
use crate::home_dir;
use crate::user_error::UserError;

const GRANTS_FILE: &str = "desktop-widget-media.json";
pub(super) const SECRET_FILE: &str = "desktop-widget-media.key";
const SECRET_LEN: usize = 32;
const BUILTIN_MEDIA_OWNER: &str = "desktop-widgets";
const CACHE_DIR: &str = "desktop-widget-media-cache";
const MAX_FOLDER_IMAGES: usize = 500;
const MAX_IMAGE_BYTES: u64 = 20 * 1024 * 1024;
const MAX_PASSTHROUGH_GIF_BYTES: u64 = 6 * 1024 * 1024;
const MAX_CACHE_DIMENSION: u32 = 1280;
pub(super) const ALLOWED_EXTS: [&str; 6] = ["png", "jpg", "jpeg", "webp", "gif", "bmp"];

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(rename_all = "lowercase")]
pub enum DesktopMediaMode {
    File,
    Folder,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct StoredGrant {
    id: String,
    mode: DesktopMediaMode,
    root_path: String,
    label: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    owner_plugin: Option<String>,
}

#[derive(Debug, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct StoredMediaGrants {
    grants: BTreeMap<String, StoredGrant>,
}

#[derive(Debug, Clone, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub struct DesktopMediaGrantInfo {
    pub grant_id: String,
    pub mode: DesktopMediaMode,
    pub label: String,
    #[cfg_attr(test, ts(type = "number"))]
    pub count: usize,
    pub paths: Vec<String>,
}

static STORE_LOCK: OnceLock<Mutex<()>> = OnceLock::new();

fn lock_store() -> std::sync::MutexGuard<'static, ()> {
    STORE_LOCK
        .get_or_init(|| Mutex::new(()))
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
}

pub(crate) fn authorize_media_window(label: &str) -> Result<(), UserError> {
    if label == "settings" || label == crate::island::WINDOW_LABEL || is_desktop_widgets_label(label) {
        Ok(())
    } else {
        Err(UserError::from("This window cannot access desktop widget media."))
    }
}

pub(crate) fn is_valid_grant_id(value: &str) -> bool {
    value.len() == 16 && value.bytes().all(|byte| matches!(byte, b'0'..=b'9' | b'a'..=b'f'))
}

fn is_allowed_image_ext(path: &Path) -> bool {
    path.extension()
        .and_then(|ext| ext.to_str())
        .map(|ext| ext.to_ascii_lowercase())
        .is_some_and(|ext| ALLOWED_EXTS.contains(&ext.as_str()))
}

fn mime_for_path(path: &Path) -> &'static str {
    match path
        .extension()
        .and_then(|ext| ext.to_str())
        .map(str::to_ascii_lowercase)
        .as_deref()
    {
        Some("png") => "image/png",
        Some("jpg" | "jpeg") => "image/jpeg",
        Some("webp") => "image/webp",
        Some("gif") => "image/gif",
        Some("bmp") => "image/bmp",
        _ => "application/octet-stream",
    }
}

fn is_safe_regular_image(path: &Path) -> bool {
    if !is_allowed_image_ext(path) {
        return false;
    }
    let Ok(meta) = fs::symlink_metadata(path) else {
        return false;
    };
    if meta.file_type().is_symlink() || !meta.is_file() {
        return false;
    }
    meta.len() > 0 && meta.len() <= MAX_IMAGE_BYTES
}

pub(crate) fn collect_grant_files(mode: DesktopMediaMode, root: &Path) -> Vec<PathBuf> {
    match mode {
        DesktopMediaMode::File => {
            if is_safe_regular_image(root) {
                vec![root.to_path_buf()]
            } else {
                Vec::new()
            }
        }
        DesktopMediaMode::Folder => {
            let Ok(meta) = fs::symlink_metadata(root) else {
                return Vec::new();
            };
            if meta.file_type().is_symlink() || !meta.is_dir() {
                return Vec::new();
            }
            let Ok(entries) = fs::read_dir(root) else {
                return Vec::new();
            };
            let mut files: Vec<PathBuf> = entries
                .filter_map(Result::ok)
                .map(|entry| entry.path())
                .filter(|path| is_safe_regular_image(path))
                .collect();
            files.sort();
            files.truncate(MAX_FOLDER_IMAGES);
            files
        }
    }
}

fn decode_hex_secret(raw: &str) -> Option<[u8; SECRET_LEN]> {
    let trimmed = raw.trim();
    if trimmed.len() != SECRET_LEN * 2 {
        return None;
    }
    let mut out = [0u8; SECRET_LEN];
    for (idx, slot) in out.iter_mut().enumerate() {
        let pair = trimmed.get(idx * 2..idx * 2 + 2)?;
        *slot = u8::from_str_radix(pair, 16).ok()?;
    }
    Some(out)
}

fn encode_hex(bytes: &[u8]) -> String {
    let mut hex = String::with_capacity(bytes.len() * 2);
    for byte in bytes {
        use std::fmt::Write;
        let _ = write!(hex, "{byte:02x}");
    }
    hex
}

fn load_or_create_secret(home: &Path) -> Result<[u8; SECRET_LEN], UserError> {
    let secret_path = home.join(SECRET_FILE);
    if let Ok(raw) = fs::read_to_string(&secret_path) {
        if let Some(secret) = decode_hex_secret(&raw) {
            return Ok(secret);
        }
    }
    let mut secret = [0u8; SECRET_LEN];
    getrandom::fill(&mut secret)
        .map_err(|error| UserError::from(format!("Could not generate desktop media secret: {error}")))?;
    fs::create_dir_all(home).map_err(|error| UserError::from(error.to_string()))?;
    let encoded = encode_hex(&secret);
    replace_file(&secret_path, encoded.as_bytes()).map_err(|error| UserError::from(error.to_string()))?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let _ = fs::set_permissions(&secret_path, fs::Permissions::from_mode(0o600));
    }
    Ok(secret)
}

fn grant_id_for(
    secret: &[u8; SECRET_LEN],
    owner_plugin: &str,
    mode: DesktopMediaMode,
    canonical: &Path,
) -> String {
    let key = hmac::Key::new(hmac::HMAC_SHA256, secret);
    let mut ctx = hmac::Context::with_key(&key);
    ctx.update(b"v2\0");
    ctx.update(owner_plugin.as_bytes());
    ctx.update(b"\0");
    ctx.update(match mode {
        DesktopMediaMode::File => b"file\0" as &[u8],
        DesktopMediaMode::Folder => b"folder\0" as &[u8],
    });
    ctx.update(canonical.to_string_lossy().as_bytes());
    let tag = ctx.sign();
    encode_hex(&tag.as_ref()[..8])
}

fn grant_visible_to(grant: &StoredGrant, caller_plugin: Option<&str>, allow_all: bool) -> bool {
    if allow_all {
        return true;
    }
    let Some(caller) = caller_plugin.map(str::trim).filter(|id| !id.is_empty()) else {
        return false;
    };
    grant.owner_plugin.as_deref() == Some(caller)
}

fn display_label_for(path: &Path) -> String {
    path.file_name()
        .and_then(|name| name.to_str())
        .map(str::trim)
        .filter(|name| !name.is_empty())
        .map(ToOwned::to_owned)
        .unwrap_or_else(|| path.to_string_lossy().into_owned())
}

fn read_store(home: &Path) -> StoredMediaGrants {
    let path = home.join(GRANTS_FILE);
    let Ok(bytes) = fs::read(path) else {
        return StoredMediaGrants::default();
    };
    serde_json::from_slice(&bytes).unwrap_or_default()
}

fn write_store(home: &Path, store: &StoredMediaGrants) -> Result<(), UserError> {
    fs::create_dir_all(home).map_err(|error| UserError::from(error.to_string()))?;
    let json = serde_json::to_vec_pretty(store).map_err(|error| UserError::from(error.to_string()))?;
    replace_file(&home.join(GRANTS_FILE), &json).map_err(|error| UserError::from(error.to_string()))
}

fn relative_paths_for(grant_id: &str, count: usize) -> Vec<String> {
    (0..count)
        .map(|index| format!("/desktop-media/{grant_id}/{index}"))
        .collect()
}

pub(crate) fn register_grant_for_plugin_in(
    home: &Path,
    owner_plugin: &str,
    mode: DesktopMediaMode,
    raw_path: &Path,
) -> Result<DesktopMediaGrantInfo, UserError> {
    let owner = owner_plugin.trim();
    if owner.is_empty() {
        return Err(UserError::from("A valid plugin id is required."));
    }
    let canonical = fs::canonicalize(raw_path)
        .map_err(|error| UserError::from(format!("Could not access selected media path: {error}")))?;
    let files = collect_grant_files(mode, &canonical);
    if files.is_empty() {
        return Err(UserError::from(
            "No supported images (PNG, JPG, WebP, GIF, BMP up to 20 MB) were found.",
        ));
    }
    let label = display_label_for(&canonical);
    let _guard = lock_store();
    let secret = load_or_create_secret(home)?;
    let grant_id = grant_id_for(&secret, owner, mode, &canonical);
    let mut store = read_store(home);
    store.grants.insert(
        grant_id.clone(),
        StoredGrant {
            id: grant_id.clone(),
            mode,
            root_path: canonical.to_string_lossy().into_owned(),
            label: label.clone(),
            owner_plugin: Some(owner.to_owned()),
        },
    );
    write_store(home, &store)?;
    let count = files.len();
    Ok(DesktopMediaGrantInfo {
        paths: relative_paths_for(&grant_id, count),
        grant_id,
        mode,
        label,
        count,
    })
}

pub(crate) fn register_grant_in(
    home: &Path,
    mode: DesktopMediaMode,
    raw_path: &Path,
) -> Result<DesktopMediaGrantInfo, UserError> {
    register_grant_for_plugin_in(home, BUILTIN_MEDIA_OWNER, mode, raw_path)
}

pub(crate) fn list_grant_for_plugin_in(
    home: &Path,
    grant_id: &str,
    caller_plugin: Option<&str>,
    allow_all: bool,
) -> Result<DesktopMediaGrantInfo, UserError> {
    if !is_valid_grant_id(grant_id) {
        return Err(UserError::from("Invalid desktop media grant id."));
    }
    let grant = {
        let _guard = lock_store();
        read_store(home)
            .grants
            .remove(grant_id)
            .filter(|entry| grant_visible_to(entry, caller_plugin, allow_all))
    }
    .ok_or_else(|| UserError::from("Desktop media grant not found."))?;
    let files = collect_grant_files(grant.mode, Path::new(&grant.root_path));
    let count = files.len();
    Ok(DesktopMediaGrantInfo {
        paths: relative_paths_for(&grant.id, count),
        grant_id: grant.id,
        mode: grant.mode,
        label: grant.label,
        count,
    })
}

pub(crate) fn list_grant_in(home: &Path, grant_id: &str) -> Result<DesktopMediaGrantInfo, UserError> {
    list_grant_for_plugin_in(home, grant_id, Some(BUILTIN_MEDIA_OWNER), true)
}

pub(crate) fn remove_grant_for_plugin_in(
    home: &Path,
    grant_id: &str,
    caller_plugin: Option<&str>,
    allow_all: bool,
) -> Result<bool, UserError> {
    if !is_valid_grant_id(grant_id) {
        return Ok(false);
    }
    let _guard = lock_store();
    let mut store = read_store(home);
    let can_remove = store
        .grants
        .get(grant_id)
        .is_some_and(|entry| grant_visible_to(entry, caller_plugin, allow_all));
    if !can_remove {
        return Ok(false);
    }
    let removed = store.grants.remove(grant_id).is_some();
    if removed {
        write_store(home, &store)?;
    }
    Ok(removed)
}

pub(crate) fn remove_grant_in(home: &Path, grant_id: &str) -> Result<bool, UserError> {
    remove_grant_for_plugin_in(home, grant_id, Some(BUILTIN_MEDIA_OWNER), true)
}

fn cache_key(path: &Path, len: u64, modified_secs: u64) -> String {
    let mut hasher = Sha256::new();
    hasher.update(path.to_string_lossy().as_bytes());
    hasher.update(b"\0");
    hasher.update(len.to_le_bytes());
    hasher.update(modified_secs.to_le_bytes());
    hasher.update(MAX_CACHE_DIMENSION.to_le_bytes());
    let digest = hasher.finalize();
    encode_hex(&digest[..16])
}

pub(crate) fn load_downsampled_image(home: &Path, path: &Path) -> Option<(&'static str, Vec<u8>)> {
    if !is_safe_regular_image(path) {
        return None;
    }
    let meta = fs::metadata(path).ok()?;
    let ext = path
        .extension()
        .and_then(|value| value.to_str())
        .map(str::to_ascii_lowercase)
        .unwrap_or_default();
    if ext == "gif" && meta.len() <= MAX_PASSTHROUGH_GIF_BYTES {
        let bytes = fs::read(path).ok()?;
        return Some(("image/gif", bytes));
    }
    let modified_secs = meta
        .modified()
        .ok()
        .and_then(|time| time.duration_since(UNIX_EPOCH).ok())
        .map(|duration| duration.as_secs())
        .unwrap_or(0);
    let key = cache_key(path, meta.len(), modified_secs);
    let cache_dir = home.join(CACHE_DIR);
    let cached_png = cache_dir.join(format!("{key}.png"));
    if let Ok(bytes) = fs::read(&cached_png) {
        return Some(("image/png", bytes));
    }
    let cached_jpg = cache_dir.join(format!("{key}.jpg"));
    if let Ok(bytes) = fs::read(&cached_jpg) {
        return Some(("image/jpeg", bytes));
    }

    let raw = fs::read(path).ok()?;
    let decoded = image::load_from_memory(&raw).ok()?;
    let (width, height) = decoded.dimensions();
    if width <= MAX_CACHE_DIMENSION && height <= MAX_CACHE_DIMENSION && ext != "bmp" {
        return Some((mime_for_path(path), raw));
    }
    let resized = if width > MAX_CACHE_DIMENSION || height > MAX_CACHE_DIMENSION {
        decoded.resize(MAX_CACHE_DIMENSION, MAX_CACHE_DIMENSION, FilterType::Triangle)
    } else {
        decoded
    };
    let has_alpha = resized.color().has_alpha();
    let mut encoded = Vec::new();
    let (mime, cache_file) = if has_alpha {
        resized.write_to(&mut Cursor::new(&mut encoded), ImageFormat::Png).ok()?;
        ("image/png", cached_png)
    } else {
        let rgb = resized.to_rgb8();
        let mut writer = Cursor::new(&mut encoded);
        let mut encoder = image::codecs::jpeg::JpegEncoder::new_with_quality(&mut writer, 88);
        encoder.encode_image(&rgb).ok()?;
        ("image/jpeg", cached_jpg)
    };
    if fs::create_dir_all(&cache_dir).is_ok() {
        let _ = replace_file(&cache_file, &encoded);
    }
    Some((mime, encoded))
}

pub(crate) fn read_media_asset_in(home: &Path, grant_id: &str, index: usize) -> Option<(&'static str, Vec<u8>)> {
    if !is_valid_grant_id(grant_id) || index >= MAX_FOLDER_IMAGES {
        return None;
    }
    let grant = {
        let _guard = lock_store();
        read_store(home).grants.remove(grant_id)
    }?;
    let files = collect_grant_files(grant.mode, Path::new(&grant.root_path));
    let target = files.get(index)?;
    load_downsampled_image(home, target)
}

pub(crate) fn read_media_asset(grant_id: &str, index: usize) -> Option<(&'static str, Vec<u8>)> {
    let home = home_dir::current()?;
    read_media_asset_in(home, grant_id, index)
}

pub(super) fn file_path_to_pathbuf(value: FilePath) -> Option<PathBuf> {
    match value {
        FilePath::Path(path) => Some(path),
        FilePath::Url(url) => url.to_file_path().ok(),
    }
}

fn prompt_media_selection(app: &AppHandle, mode: DesktopMediaMode) -> Option<PathBuf> {
    let (tx, rx) = std::sync::mpsc::channel::<Option<FilePath>>();
    match mode {
        DesktopMediaMode::File => {
            app.dialog()
                .file()
                .add_filter("Images", &ALLOWED_EXTS)
                .pick_file(move |result| {
                    let _ = tx.send(result);
                });
        }
        DesktopMediaMode::Folder => {
            app.dialog().file().pick_folder(move |result| {
                let _ = tx.send(result);
            });
        }
    }
    rx.recv().ok().flatten().and_then(file_path_to_pathbuf)
}

pub(crate) async fn pick_media(
    app: AppHandle,
    window_label: &str,
    mode: DesktopMediaMode,
) -> Result<Option<DesktopMediaGrantInfo>, UserError> {
    authorize_media_window(window_label)?;
    let home = home_dir::current()
        .ok_or_else(|| UserError::from("Fuyu data directory is not initialized."))?;
    let picked = tauri::async_runtime::spawn_blocking(move || prompt_media_selection(&app, mode))
        .await
        .map_err(|error| UserError::from(error.to_string()))?;

    let Some(selected) = picked else {
        return Ok(None);
    };
    let registered = register_grant_in(home, mode, &selected)?;
    Ok(Some(registered))
}

pub(crate) fn list_media(window_label: &str, grant_id: &str) -> Result<DesktopMediaGrantInfo, UserError> {
    authorize_media_window(window_label)?;
    let home = home_dir::current()
        .ok_or_else(|| UserError::from("Fuyu data directory is not initialized."))?;
    list_grant_in(home, grant_id)
}

pub(crate) fn remove_media(window_label: &str, grant_id: &str) -> Result<bool, UserError> {
    authorize_media_window(window_label)?;
    let home = home_dir::current()
        .ok_or_else(|| UserError::from("Fuyu data directory is not initialized."))?;
    remove_grant_in(home, grant_id)
}

#[cfg(test)]
#[path = "media_tests.rs"]
mod tests;
