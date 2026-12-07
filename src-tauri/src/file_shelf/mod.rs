mod availability;
mod convert;
mod host;
mod store;
#[cfg(test)]
mod tests;
mod thumbnail;
#[cfg(target_os = "macos")]
mod transfer_macos;

use serde::{Deserialize, Serialize};
use std::{
    fs,
    path::{Path, PathBuf},
    sync::{
        atomic::{AtomicU64, Ordering},
        Mutex, MutexGuard, OnceLock, PoisonError,
    },
    time::{SystemTime, UNIX_EPOCH},
};
use tauri::{AppHandle, Emitter, Manager, WebviewWindow};

#[cfg(windows)]
use crate::win32;
use crate::user_error::UserError;
use availability::{Availability, Presence};
use store::*;
use thumbnail::Thumbnails;

#[cfg(test)]
pub(crate) const PLUGIN_ID: &str = "file-shelf";
const CHANGED_EVENT: &str = "file-shelf-changed";
pub(super) const MAX_PATHS: usize = 20;

static FILE_SHELF: OnceLock<FileShelfService> = OnceLock::new();

type Notify = Box<dyn Fn() + Send + Sync>;
type DragFuture = std::pin::Pin<Box<dyn std::future::Future<Output = Result<bool, String>> + Send>>;
type DragRunner = Box<dyn Fn(Vec<String>) -> DragFuture + Send + Sync>;

static NOTIFY_ISLAND: OnceLock<Notify> = OnceLock::new();
static DRAG_PATHS: OnceLock<DragRunner> = OnceLock::new();

static NEXT_ID: AtomicU64 = AtomicU64::new(0);

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub struct FileShelfItem {
    id: String,
    path: String,
    name: String,
    #[serde(default)]
    is_dir: bool,
    #[serde(default)]
    #[cfg_attr(test, ts(type = "number"))]
    size: u64,
    #[serde(default)]
    #[cfg_attr(test, ts(type = "number"))]
    added_at: i64,
    #[serde(default)]
    pinned: bool,
}

#[derive(Debug, Clone, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub struct FileShelfEntry {
    #[serde(flatten)]
    item: FileShelfItem,
    missing: bool,
    unreachable: bool,
}

#[derive(Debug, Clone, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub struct FileShelfSnapshot {
    items: Vec<FileShelfEntry>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct FileShelfTransformResult {
    snapshot: FileShelfSnapshot,
    created_path: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum FileShelfActionStatus {
    Ok,
    Missing,
    Unreachable,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct FileShelfActionResult {
    status: FileShelfActionStatus,
}

#[derive(Debug, Clone, Copy, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ShareAnchor {
    #[cfg_attr(not(target_os = "macos"), allow(dead_code))]
    x: f64,
    #[cfg_attr(not(target_os = "macos"), allow(dead_code))]
    y: f64,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) enum ResolvedPaths {
    Ready(Vec<String>),
    Missing,
    Unreachable,
}

pub(super) fn classify_action_paths(
    candidates: &[String],
    presence: impl Fn(&str) -> Presence,
) -> ResolvedPaths {
    if candidates.is_empty() {
        return ResolvedPaths::Missing;
    }
    let mut ready = Vec::new();
    let mut saw_unreachable = false;
    for path in candidates {
        match presence(path) {
            Presence::Present => ready.push(path.clone()),
            Presence::Unreachable => saw_unreachable = true,
            Presence::Missing => {}
        }
    }
    if !ready.is_empty() {
        ResolvedPaths::Ready(ready)
    } else if saw_unreachable {
        ResolvedPaths::Unreachable
    } else {
        ResolvedPaths::Missing
    }
}

pub(crate) fn keeps_island_open() -> bool {
    #[cfg(target_os = "macos")]
    {
        crate::macos::quick_look::is_visible() || crate::macos::share::is_active()
    }
    #[cfg(windows)]
    {
        win32::share::is_active()
    }
    #[cfg(not(any(target_os = "macos", windows)))]
    {
        false
    }
}

#[derive(Default)]
struct ShelfItems(Option<Vec<FileShelfItem>>);

impl ShelfItems {
    fn get_mut(&mut self, path: &Path) -> &mut Vec<FileShelfItem> {
        self.0.get_or_insert_with(|| load_items(path))
    }
}

struct FileShelfService {
    path: PathBuf,
    items: Mutex<ShelfItems>,
    options: Mutex<FileShelfOptions>,
    availability: Availability,
    thumbnails: Thumbnails,
}

impl FileShelfService {
    fn items(&self) -> MutexGuard<'_, ShelfItems> {
        self.items.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn options(&self) -> FileShelfOptions {
        *self.options.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn update(
        &self,
        change: impl FnOnce(Vec<FileShelfItem>) -> Vec<FileShelfItem>,
    ) -> Result<FileShelfSnapshot, String> {
        let options = self.options();
        let paths: Vec<String> = self
            .items()
            .get_mut(&self.path)
            .iter()
            .map(|item| item.path.clone())
            .collect();
        let known = self.availability.check(&paths);
        let presence = |path: &str| {
            known.get(path).copied().unwrap_or_else(|| {
                if Path::new(path).exists() {
                    Presence::Present
                } else {
                    Presence::Missing
                }
            })
        };
        let mut guard = self.items();
        let items = guard.get_mut(&self.path);
        let next = prune(change(items.clone()), options, current_unix_millis(), presence);
        if next != *items {
            save_items(&self.path, &next)?;
            *items = next.clone();
        }
        drop(guard);
        Ok(snapshot_of(&next, presence))
    }

    fn path_of(&self, id: &str) -> Result<String, String> {
        self.items()
            .get_mut(&self.path)
            .iter()
            .find(|item| item.id == id)
            .map(|item| item.path.clone())
            .ok_or_else(|| "This item is no longer on the shelf.".to_string())
    }

    fn existing_paths(&self, ids: &[String]) -> Result<Vec<String>, String> {
        let candidates: Vec<String> = self
            .items()
            .get_mut(&self.path)
            .iter()
            .filter(|item| ids.contains(&item.id))
            .map(|item| item.path.clone())
            .collect();
        let paths: Vec<String> = candidates
            .into_iter()
            .filter(|path| Path::new(path).exists())
            .collect();
        if paths.is_empty() {
            return Err("These files no longer exist.".to_string());
        }
        Ok(paths)
    }

    fn resolve_paths_for_action(&self, ids: &[String]) -> ResolvedPaths {
        let candidates: Vec<String> = self
            .items()
            .get_mut(&self.path)
            .iter()
            .filter(|item| ids.contains(&item.id))
            .map(|item| item.path.clone())
            .collect();
        if candidates.is_empty() {
            return ResolvedPaths::Missing;
        }
        let known = self.availability.check(&candidates);
        classify_action_paths(&candidates, |path| {
            known.get(path).copied().unwrap_or_else(|| {
                if Path::new(path).exists() {
                    Presence::Present
                } else {
                    Presence::Missing
                }
            })
        })
    }
}

fn snapshot_of(items: &[FileShelfItem], presence: impl Fn(&str) -> Presence) -> FileShelfSnapshot {
    FileShelfSnapshot {
        items: items
            .iter()
            .map(|item| {
                let presence = presence(&item.path);
                FileShelfEntry {
                    missing: presence == Presence::Missing,
                    unreachable: presence == Presence::Unreachable,
                    item: item.clone(),
                }
            })
            .collect(),
    }
}

pub fn init(app: &AppHandle) -> Result<(), String> {
    if FILE_SHELF.get().is_some() {
        return Ok(());
    }
    let path = crate::home_dir::fuyu_home(app.path())
        .map_err(|error| format!("Failed to resolve app data directory: {error}"))?
        .join(FILE_SHELF_FILE_NAME);
    let _ = FILE_SHELF.set(FileShelfService {
        path,
        items: Mutex::new(ShelfItems::default()),
        options: Mutex::new(FileShelfOptions::default()),
        availability: Availability::default(),
        thumbnails: Thumbnails::default(),
    });
    let _ = std::thread::Builder::new().name("file-shelf-load".into()).spawn(|| {
        if let Ok(shelf) = service() {
            let _ = shelf.items().get_mut(&shelf.path);
        }
    });
    let island = app.clone();
    let _ = NOTIFY_ISLAND.set(Box::new(move || {
        let _ = island.emit_to(crate::island::WINDOW_LABEL, CHANGED_EVENT, ());
    }));
    let drag_app = app.clone();
    let _ = DRAG_PATHS.set(Box::new(move |paths: Vec<String>| {
        let app = drag_app.clone();
        Box::pin(async move {
            let window = app
                .get_webview_window(crate::island::WINDOW_LABEL)
                .ok_or_else(|| "The island window is not available.".to_string())?;
            drag_paths_on_window(window, paths).await
        })
    }));
    Ok(())
}

fn notify_island() {
    if let Some(notify) = NOTIFY_ISLAND.get() {
        notify();
    }
}

fn service() -> Result<&'static FileShelfService, String> {
    FILE_SHELF
        .get()
        .ok_or_else(|| "The file shelf is not initialized.".to_string())
}

fn current_unix_millis() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|duration| duration.as_millis() as i64)
        .unwrap_or_default()
}

fn describe(path: &str, now: i64) -> Option<FileShelfItem> {
    let file_path = Path::new(path);
    if !file_path.is_absolute() {
        return None;
    }
    let metadata = fs::metadata(file_path).ok()?;
    let name = file_path
        .file_name()
        .map(|name| name.to_string_lossy().into_owned())
        .unwrap_or_else(|| path.to_string());
    let id = NEXT_ID.fetch_add(1, Ordering::Relaxed);
    Some(FileShelfItem {
        id: format!("{now:x}-{id:x}"),
        path: path.to_string(),
        name,
        is_dir: metadata.is_dir(),
        size: if metadata.is_dir() { 0 } else { metadata.len() },
        added_at: now,
        pinned: false,
    })
}

#[tauri::command]
pub async fn get_file_shelf() -> Result<FileShelfSnapshot, String> {
    service()?.update(|items| items)
}

#[tauri::command]
pub async fn set_file_shelf_options(
    app: AppHandle,
    options: FileShelfOptions,
) -> Result<FileShelfSnapshot, String> {
    init(&app)?;
    let service = service()?;
    *service.options.lock().unwrap_or_else(PoisonError::into_inner) = options.normalized();
    service.update(|items| items)
}

fn add_paths(paths: &[String]) -> Result<FileShelfSnapshot, String> {
    let now = current_unix_millis();
    let added: Vec<FileShelfItem> = paths.iter().filter_map(|path| describe(path, now)).collect();
    let service = service()?;
    let max_items = service.options().max_items;
    service.update(|items| insert_items(items, added, max_items))
}

#[tauri::command]
pub async fn add_file_shelf_paths(paths: Vec<String>) -> Result<FileShelfSnapshot, String> {
    add_paths(&paths)
}

#[tauri::command]
pub async fn remove_file_shelf_items(ids: Vec<String>) -> Result<FileShelfSnapshot, String> {
    service()?.update(|mut items| {
        items.retain(|item| !ids.contains(&item.id));
        items
    })
}

#[tauri::command]
pub async fn toggle_file_shelf_pin(id: String) -> Result<FileShelfSnapshot, String> {
    service()?.update(|mut items| {
        if let Some(item) = items.iter_mut().find(|item| item.id == id) {
            item.pinned = !item.pinned;
        }
        items
    })
}

#[tauri::command]
pub async fn get_file_shelf_thumbnail(id: String) -> Result<Option<String>, String> {
    let path = service()?.path_of(&id)?;
    if !thumbnail::is_previewable(&path) {
        return Ok(None);
    }
    tauri::async_runtime::spawn_blocking(move || {
        service().map(|service| service.thumbnails.preview(&path))
    })
    .await
    .map_err(|error| format!("Failed to preview {error}"))?
}

#[tauri::command]
pub async fn clear_file_shelf() -> Result<FileShelfSnapshot, String> {
    service()?.update(|_| Vec::new())
}

#[cfg(target_os = "macos")]
#[tauri::command]
pub async fn copy_file_shelf_items(ids: Vec<String>) -> Result<(), String> {
    transfer_macos::copy(&service()?.existing_paths(&ids)?)
}

#[cfg(windows)]
#[tauri::command]
pub async fn copy_file_shelf_items(ids: Vec<String>) -> Result<(), String> {
    let paths = service()?.existing_paths(&ids)?;
    let _clipboard = clipboard_win::Clipboard::new_attempts(10)
        .map_err(|error| format!("Failed to open the clipboard: {error}"))?;
    clipboard_win::raw::set_file_list_with(&paths, clipboard_win::options::DoClear)
        .map_err(|error| format!("Failed to copy the files: {error}"))
}

#[tauri::command]
pub async fn open_file_shelf_item(id: String) -> Result<(), String> {
    let path = service()?.path_of(&id)?;
    tauri_plugin_opener::open_path(&path, None::<&str>)
        .map_err(|error| format!("Failed to open {path}: {error}"))
}

#[tauri::command]
pub async fn reveal_file_shelf_item(id: String) -> Result<(), String> {
    let path = service()?.path_of(&id)?;
    tauri_plugin_opener::reveal_item_in_dir(&path)
        .map_err(|error| format!("Failed to show {path} in its folder: {error}"))
}

#[tauri::command]
pub async fn convert_file_shelf_image(
    id: String,
    format: String,
    quality: Option<u8>,
) -> Result<FileShelfTransformResult, String> {
    let target = convert::TargetImageFormat::parse(&format)?;
    let source = PathBuf::from(service()?.path_of(&id)?);
    let created = tauri::async_runtime::spawn_blocking(move || {
        convert::convert_image_file(&source, target, quality)
    })
    .await
    .map_err(|error| format!("Failed to convert image: {error}"))??;
    let created_path = created.to_string_lossy().into_owned();
    let snapshot = add_paths(std::slice::from_ref(&created_path))?;
    notify_island();
    Ok(FileShelfTransformResult {
        snapshot,
        created_path,
    })
}

#[tauri::command]
pub async fn pack_file_shelf_zip(ids: Vec<String>) -> Result<FileShelfTransformResult, String> {
    let paths: Vec<PathBuf> = service()?
        .existing_paths(&ids)?
        .into_iter()
        .map(PathBuf::from)
        .collect();
    let created = tauri::async_runtime::spawn_blocking(move || convert::pack_paths_to_zip(&paths))
        .await
        .map_err(|error| format!("Failed to create ZIP archive: {error}"))??;
    let created_path = created.to_string_lossy().into_owned();
    let snapshot = add_paths(std::slice::from_ref(&created_path))?;
    notify_island();
    Ok(FileShelfTransformResult {
        snapshot,
        created_path,
    })
}

pub(super) fn validate_drag_paths(paths: &[String]) -> Result<Vec<String>, String> {
    if !(1..=MAX_PATHS).contains(&paths.len()) {
        return Err(format!("paths must hold 1-{MAX_PATHS} paths"));
    }
    let valid: Vec<String> = paths
        .iter()
        .filter(|path| {
            let p = Path::new(path.as_str());
            p.is_absolute() && p.exists()
        })
        .cloned()
        .collect();
    if valid.is_empty() {
        return Err("These files no longer exist.".to_string());
    }
    Ok(valid)
}

#[cfg(target_os = "macos")]
async fn drag_paths_on_window(window: WebviewWindow, paths: Vec<String>) -> Result<bool, String> {
    transfer_macos::drag(window, paths).await
}

#[cfg(windows)]
async fn drag_paths_on_window(window: WebviewWindow, paths: Vec<String>) -> Result<bool, String> {
    let (sender, receiver) = std::sync::mpsc::channel();
    let target = window.clone();
    window
        .run_on_main_thread(move || {
            let result = target
                .hwnd()
                .map_err(|error| error.to_string())
                .and_then(|hwnd| win32::ole::drag_files(hwnd, &paths));
            let _ = sender.send(result);
        })
        .map_err(|error| format!("Failed to start the drag: {error}"))?;
    let outcome = tauri::async_runtime::spawn_blocking(move || receiver.recv())
        .await
        .map_err(|error| format!("Failed to finish the drag: {error}"))?
        .map_err(|_| "The drag ended unexpectedly.".to_string())??;
    Ok(outcome != win32::ole::DragOutcome::None)
}

pub(super) async fn drag_paths_for_host(paths: Vec<String>) -> Result<bool, String> {
    let valid = validate_drag_paths(&paths)?;
    let runner = DRAG_PATHS
        .get()
        .ok_or_else(|| "The file shelf is not initialized.".to_string())?;
    runner(valid).await
}

#[tauri::command]
pub async fn start_file_shelf_paths_drag(
    window: WebviewWindow,
    paths: Vec<String>,
) -> Result<bool, String> {
    let valid = validate_drag_paths(&paths)?;
    drag_paths_on_window(window, valid).await
}

#[tauri::command]
pub async fn start_file_shelf_drag(
    window: WebviewWindow,
    ids: Vec<String>,
    remove_after: bool,
) -> Result<FileShelfSnapshot, String> {
    let paths = service()?.existing_paths(&ids)?;
    let dropped = drag_paths_on_window(window, paths).await?;
    service()?.update(|mut items| {
        if remove_after && dropped {
            items.retain(|item| !ids.contains(&item.id));
        }
        items
    })
}

#[cfg(target_os = "macos")]
#[tauri::command]
pub async fn quick_look_file_shelf_item(
    window: WebviewWindow,
    id: String,
) -> Result<FileShelfActionResult, UserError> {
    let paths = match service()?.resolve_paths_for_action(&[id]) {
        ResolvedPaths::Ready(paths) => paths,
        ResolvedPaths::Missing => {
            notify_island();
            return Ok(FileShelfActionResult { status: FileShelfActionStatus::Missing });
        }
        ResolvedPaths::Unreachable => {
            notify_island();
            return Ok(FileShelfActionResult { status: FileShelfActionStatus::Unreachable });
        }
    };
    let Some(path) = paths.into_iter().next() else {
        notify_island();
        return Ok(FileShelfActionResult { status: FileShelfActionStatus::Missing });
    };
    transfer_macos::quick_look_item(window, path)
        .await
        .map_err(|error| UserError::new("fileShelf.quickLookFailed", "Failed to open Quick Look.").detail(error))?;
    Ok(FileShelfActionResult { status: FileShelfActionStatus::Ok })
}

#[cfg(not(target_os = "macos"))]
#[tauri::command]
pub async fn quick_look_file_shelf_item(
    _window: WebviewWindow,
    _id: String,
) -> Result<FileShelfActionResult, UserError> {
    Err(UserError::new("platform.unsupported", "Not available on this platform yet."))
}

#[cfg(target_os = "macos")]
#[tauri::command]
pub async fn share_file_shelf_items(
    window: WebviewWindow,
    ids: Vec<String>,
    anchor: Option<ShareAnchor>,
) -> Result<FileShelfActionResult, UserError> {
    let paths = match service()?.resolve_paths_for_action(&ids) {
        ResolvedPaths::Ready(paths) => paths,
        ResolvedPaths::Missing => {
            notify_island();
            return Ok(FileShelfActionResult { status: FileShelfActionStatus::Missing });
        }
        ResolvedPaths::Unreachable => {
            notify_island();
            return Ok(FileShelfActionResult { status: FileShelfActionStatus::Unreachable });
        }
    };
    let point = anchor.map(|value| (value.x, value.y));
    transfer_macos::share_items(window, paths, point)
        .await
        .map_err(|error| UserError::new("fileShelf.shareFailed", "Failed to open the system share menu.").detail(error))?;
    Ok(FileShelfActionResult { status: FileShelfActionStatus::Ok })
}

#[cfg(windows)]
#[tauri::command]
pub async fn share_file_shelf_items(
    window: WebviewWindow,
    ids: Vec<String>,
    _anchor: Option<ShareAnchor>,
) -> Result<FileShelfActionResult, UserError> {
    let paths = match service()?.resolve_paths_for_action(&ids) {
        ResolvedPaths::Ready(paths) => paths,
        ResolvedPaths::Missing => {
            notify_island();
            return Ok(FileShelfActionResult { status: FileShelfActionStatus::Missing });
        }
        ResolvedPaths::Unreachable => {
            notify_island();
            return Ok(FileShelfActionResult { status: FileShelfActionStatus::Unreachable });
        }
    };
    let title = win32::share::share_title(&paths);
    let loaded = tauri::async_runtime::spawn_blocking(move || win32::share::load_storage_items(&paths))
        .await
        .map_err(|error| UserError::new("fileShelf.shareFailed", "Failed to open the system share menu.").detail(error))?;
    let items = loaded
        .map_err(|error| UserError::new("fileShelf.shareFailed", "Failed to open the system share menu.").detail(error))?;
    let (sender, receiver) = std::sync::mpsc::channel();
    let target = window.clone();
    window
        .run_on_main_thread(move || {
            let result = target
                .hwnd()
                .map_err(|error| error.to_string())
                .and_then(|hwnd| win32::share::show_share_ui_on_main_thread(hwnd, title, items));
            let _ = sender.send(result);
        })
        .map_err(|error| UserError::new("fileShelf.shareFailed", "Failed to open the system share menu.").detail(error))?;
    let shown = tauri::async_runtime::spawn_blocking(move || receiver.recv())
        .await
        .map_err(|error| UserError::new("fileShelf.shareFailed", "Failed to open the system share menu.").detail(error))?
        .map_err(|_| UserError::new("fileShelf.shareFailed", "Failed to open the system share menu."))?;
    shown.map_err(|error| UserError::new("fileShelf.shareFailed", "Failed to open the system share menu.").detail(error))?;
    Ok(FileShelfActionResult { status: FileShelfActionStatus::Ok })
}

#[cfg(not(any(target_os = "macos", windows)))]
#[tauri::command]
pub async fn share_file_shelf_items(
    _window: WebviewWindow,
    _ids: Vec<String>,
    _anchor: Option<ShareAnchor>,
) -> Result<FileShelfActionResult, UserError> {
    Err(UserError::new("platform.unsupported", "Not available on this platform yet."))
}

macro_rules! tauri_commands {
    ($next:ident [$($done:tt)*] $($rest:tt)*) => {
        $next!([$($done)*
            crate::file_shelf::get_file_shelf,
            crate::file_shelf::set_file_shelf_options,
            crate::file_shelf::add_file_shelf_paths,
            crate::file_shelf::remove_file_shelf_items,
            crate::file_shelf::toggle_file_shelf_pin,
            crate::file_shelf::get_file_shelf_thumbnail,
            crate::file_shelf::clear_file_shelf,
            crate::file_shelf::copy_file_shelf_items,
            crate::file_shelf::open_file_shelf_item,
            crate::file_shelf::reveal_file_shelf_item,
            crate::file_shelf::convert_file_shelf_image,
            crate::file_shelf::pack_file_shelf_zip,
            crate::file_shelf::start_file_shelf_drag,
            crate::file_shelf::start_file_shelf_paths_drag,
            crate::file_shelf::quick_look_file_shelf_item,
            crate::file_shelf::share_file_shelf_items,
        ] $($rest)*)
    };
}
pub(crate) use tauri_commands;
