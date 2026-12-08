#[cfg(windows)]
mod audio;
mod control;
mod delivery;
#[cfg_attr(target_os = "macos", path = "exclusion_macos.rs")]
mod exclusion;
mod format;
mod gif;
mod mixer;
#[cfg_attr(not(windows), allow(dead_code))]
mod pacing;
#[cfg_attr(target_os = "macos", path = "session_macos.rs")]
mod session;
mod state;
#[cfg(any(target_os = "macos", test))]
#[cfg_attr(not(target_os = "macos"), allow(dead_code))]
mod stereo;
#[cfg(test)]
mod tests;
#[cfg(any(target_os = "macos", test))]
#[cfg_attr(not(target_os = "macos"), allow(dead_code))]
mod timeline;
#[cfg_attr(target_os = "macos", path = "trim_macos.rs")]
mod trim;

use std::path::PathBuf;

use tauri::{ipc::Response, AppHandle};

use crate::user_error::UserError;
pub(crate) use control::{apply_to_window, begin, hides_own_windows, is_busy, records_own_windows, stop_in_background, Request};
use delivery::{ExportRequest, ExportResult};
use session::Summary;
use state::State;

#[tauri::command]
pub async fn screen_recording_start(app: AppHandle, request: Request) -> Result<String, UserError> {
    control::start_now(&app, request)
}

#[tauri::command]
pub async fn screen_recording_pause(app: AppHandle, paused: bool) -> Result<(), UserError> {
    control::pause(&app, paused)
}

#[tauri::command]
pub async fn screen_recording_stop(app: AppHandle) -> Result<Option<Summary>, UserError> {
    control::stop(&app)
}

#[tauri::command]
pub fn screen_recording_status() -> State {
    control::state()
}

#[tauri::command]
pub async fn screen_recording_copy_file(path: String) -> Result<(), UserError> {
    tauri::async_runtime::spawn_blocking(move || delivery::copy_file_to_clipboard(PathBuf::from(path).as_path()))
        .await
        .map_err(|error| control::failed(error.to_string()))?
}

#[tauri::command]
pub async fn screen_recording_read_preview(path: String) -> Result<Response, UserError> {
    let bytes = tauri::async_runtime::spawn_blocking(move || delivery::read_preview_bytes(PathBuf::from(path).as_path()))
        .await
        .map_err(|error| control::failed(error.to_string()))??;
    Ok(Response::new(bytes))
}

#[tauri::command]
pub async fn screen_recording_export_mp4(request: ExportRequest) -> Result<ExportResult, UserError> {
    let range = delivery::validate_trim_range(request.start_sec, request.end_sec, request.duration_sec)?;
    tauri::async_runtime::spawn_blocking(move || {
        let source = PathBuf::from(request.source_path);
        let destination = request.destination_path.map(PathBuf::from);
        delivery::export_mp4(&source, range, destination.as_deref())
    })
    .await
    .map_err(|error| control::failed(error.to_string()))?
}

#[tauri::command]
pub async fn screen_recording_export_gif(request: ExportRequest) -> Result<ExportResult, UserError> {
    let range = delivery::validate_trim_range(request.start_sec, request.end_sec, request.duration_sec)?;
    tauri::async_runtime::spawn_blocking(move || {
        let source = PathBuf::from(request.source_path);
        let destination = request.destination_path.map(PathBuf::from);
        delivery::export_gif(&source, range, destination.as_deref())
    })
    .await
    .map_err(|error| control::failed(error.to_string()))?
}

#[tauri::command]
pub async fn screen_recording_discard(path: String) -> Result<usize, UserError> {
    tauri::async_runtime::spawn_blocking(move || delivery::discard_recording(PathBuf::from(path).as_path(), &delivery::cache_dir()))
        .await
        .map_err(|error| control::failed(error.to_string()))?
}

macro_rules! tauri_commands {
    ($next:ident [$($done:tt)*] $($rest:tt)*) => {
        $next!([$($done)*
            crate::recording::screen_recording_start,
            crate::recording::screen_recording_pause,
            crate::recording::screen_recording_stop,
            crate::recording::screen_recording_status,
            crate::recording::screen_recording_copy_file,
            crate::recording::screen_recording_read_preview,
            crate::recording::screen_recording_export_mp4,
            crate::recording::screen_recording_export_gif,
            crate::recording::screen_recording_discard,
        ] $($rest)*)
    };
}
pub(crate) use tauri_commands;
