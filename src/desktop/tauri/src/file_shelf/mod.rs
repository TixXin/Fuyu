mod host;
#[cfg(test)]
mod tests;
#[cfg(target_os = "macos")]
mod transfer_macos;

use serde::Deserialize;
use std::{
    path::PathBuf,
    sync::OnceLock,
    time::Duration,
};
use tauri::{AppHandle, Manager, WebviewWindow};

#[cfg(windows)]
use crate::win32;
use crate::user_error::UserError;
pub(crate) use fuyu_kernel::file_shelf::{
    convert, thumbnail, validate_drag_paths, FileShelfActionResult, FileShelfActionStatus, FileShelfOptions,
    FileShelfService, FileShelfSnapshot, FileShelfTransformResult, ResolvedPaths, FILE_SHELF_FILE_NAME, MAX_PATHS,
};

#[cfg(test)]
pub(crate) const PLUGIN_ID: &str = "file-shelf";
const CHANGED_EVENT: &str = "file-shelf-changed";
const READ_AGAIN: Duration = Duration::from_secs(60);

static FILE_SHELF: OnceLock<FileShelfService> = OnceLock::new();

type Notify = Box<dyn Fn() + Send + Sync>;
type DragFuture = std::pin::Pin<Box<dyn std::future::Future<Output = Result<bool, String>> + Send>>;
type DragRunner = Box<dyn Fn(Vec<String>) -> DragFuture + Send + Sync>;

static NOTIFY_ISLAND: OnceLock<Notify> = OnceLock::new();
static DRAG_PATHS: OnceLock<DragRunner> = OnceLock::new();

#[derive(Debug, Clone, Copy, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ShareAnchor {
    #[cfg_attr(not(target_os = "macos"), allow(dead_code))]
    x: f64,
    #[cfg_attr(not(target_os = "macos"), allow(dead_code))]
    y: f64,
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

pub fn init(app: &AppHandle) -> Result<(), String> {
    if FILE_SHELF.get().is_some() {
        return Ok(());
    }
    let path = crate::home_dir::fuyu_home(app.path())
        .map_err(|error| format!("Failed to resolve app data directory: {error}"))?
        .join(FILE_SHELF_FILE_NAME);
    let _ = FILE_SHELF.set(FileShelfService::new(path));
    let _ = std::thread::Builder::new().name("file-shelf-load".into()).spawn(|| {
        let Ok(shelf) = service() else { return };
        let mut late = false;
        while let Err(error) = shelf.preload() {
            eprintln!("the file shelf list was not read: {error}");
            late = true;
            std::thread::sleep(READ_AGAIN);
        }
        if late {
            notify_island();
        }
    });
    let island = app.clone();
    let _ = NOTIFY_ISLAND.set(Box::new(move || {
        let _ = crate::island::entry::tell(&island, CHANGED_EVENT, ());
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

#[tauri::command]
pub async fn get_file_shelf() -> Result<FileShelfSnapshot, UserError> {
    service()?.update(|items| items)
}

#[tauri::command]
pub async fn set_file_shelf_options(
    app: AppHandle,
    options: FileShelfOptions,
) -> Result<FileShelfSnapshot, UserError> {
    init(&app)?;
    let service = service()?;
    service.set_options(options);
    service.update(|items| items)
}

fn add_paths(paths: &[String]) -> Result<FileShelfSnapshot, UserError> {
    service()?.add_paths(paths)
}

#[tauri::command]
pub async fn add_file_shelf_paths(paths: Vec<String>) -> Result<FileShelfSnapshot, UserError> {
    add_paths(&paths)
}

#[tauri::command]
pub async fn remove_file_shelf_items(ids: Vec<String>) -> Result<FileShelfSnapshot, UserError> {
    service()?.update(|mut items| {
        items.retain(|item| !ids.contains(&item.id));
        items
    })
}

#[tauri::command]
pub async fn toggle_file_shelf_pin(id: String) -> Result<FileShelfSnapshot, UserError> {
    service()?.update(|mut items| {
        if let Some(item) = items.iter_mut().find(|item| item.id == id) {
            item.pinned = !item.pinned;
        }
        items
    })
}

#[tauri::command]
pub async fn get_file_shelf_thumbnail(id: String) -> Result<Option<String>, UserError> {
    let path = service()?.path_of(&id)?;
    if !thumbnail::is_previewable(&path) {
        return Ok(None);
    }
    let shelf = service()?;
    tauri::async_runtime::spawn_blocking(move || shelf.thumbnails().preview(&path))
        .await
        .map_err(|error| UserError::from(format!("Failed to preview {error}")))
}

#[tauri::command]
pub async fn clear_file_shelf() -> Result<FileShelfSnapshot, UserError> {
    service()?.update(|_| Vec::new())
}

#[cfg(target_os = "macos")]
#[tauri::command]
pub async fn copy_file_shelf_items(ids: Vec<String>) -> Result<(), UserError> {
    Ok(transfer_macos::copy(&service()?.existing_paths(&ids)?)?)
}

#[cfg(windows)]
#[tauri::command]
pub async fn copy_file_shelf_items(ids: Vec<String>) -> Result<(), UserError> {
    let paths = service()?.existing_paths(&ids)?;
    let _clipboard = clipboard_win::Clipboard::new_attempts(10)
        .map_err(|error| format!("Failed to open the clipboard: {error}"))?;
    clipboard_win::raw::set_file_list_with(&paths, clipboard_win::options::DoClear)
        .map_err(|error| UserError::from(format!("Failed to copy the files: {error}")))
}

#[tauri::command]
pub async fn open_file_shelf_item(id: String) -> Result<(), UserError> {
    let path = service()?.path_of(&id)?;
    tauri_plugin_opener::open_path(&path, None::<&str>)
        .map_err(|error| UserError::from(format!("Failed to open {path}: {error}")))
}

#[tauri::command]
pub async fn reveal_file_shelf_item(id: String) -> Result<(), UserError> {
    let path = service()?.path_of(&id)?;
    tauri_plugin_opener::reveal_item_in_dir(&path)
        .map_err(|error| UserError::from(format!("Failed to show {path} in its folder: {error}")))
}

#[tauri::command]
pub async fn convert_file_shelf_image(
    id: String,
    format: String,
    quality: Option<u8>,
) -> Result<FileShelfTransformResult, UserError> {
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
pub async fn pack_file_shelf_zip(ids: Vec<String>) -> Result<FileShelfTransformResult, UserError> {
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

pub(crate) async fn drag_paths_for_host(paths: Vec<String>) -> Result<bool, String> {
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
) -> Result<FileShelfSnapshot, UserError> {
    let dragged = service()?.existing_items(&ids)?;
    let paths = dragged.iter().map(|item| item.path.clone()).collect();
    let dropped = drag_paths_on_window(window, paths).await?;
    service()?.finish_drag(&dragged, remove_after && dropped)
}

#[cfg(target_os = "macos")]
#[tauri::command]
pub async fn quick_look_file_shelf_item(
    window: WebviewWindow,
    id: String,
) -> Result<FileShelfActionResult, UserError> {
    let paths = match service()?.resolve_paths_for_action(&[id])? {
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
    let paths = match service()?.resolve_paths_for_action(&ids)? {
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
    let paths = match service()?.resolve_paths_for_action(&ids)? {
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
