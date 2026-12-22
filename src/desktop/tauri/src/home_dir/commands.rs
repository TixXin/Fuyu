use std::path::PathBuf;

use fuyu_kernel::home_dir::{
    data_home::{self, DataHome},
    diagnostics::{self, DiagnosticSummary},
    frontend_log,
};
use tauri::{AppHandle, Manager, WebviewWindow};

use crate::user_error::UserError;

fn internal(error: impl std::fmt::Display) -> UserError {
    UserError::new("internal", "Something went wrong inside the island.").detail(error)
}

fn current(app: &AppHandle) -> Result<PathBuf, UserError> {
    super::fuyu_home(app.path()).map_err(internal)
}

#[tauri::command]
pub fn get_data_home(app: AppHandle) -> Result<DataHome, UserError> {
    Ok(data_home::describe(&current(&app)?))
}

#[tauri::command]
pub async fn set_data_home(app: AppHandle, path: Option<String>) -> Result<String, UserError> {
    crate::dev_lane::refuse_in_preview("move its data").map_err(|message| UserError::new("plain", message))?;
    let from = current(&app)?;
    let target = data_home::target(path.as_deref(), &from, super::source())?;
    let app_data = app.path().app_data_dir().map_err(internal)?;
    let shown = target.display().to_string();
    tauri::async_runtime::spawn_blocking(move || data_home::move_to(&from, &app_data, &target, path.as_deref()))
        .await
        .map_err(internal)??;
    Ok(shown)
}

#[tauri::command]
pub async fn collect_diagnostic_summary(app: AppHandle) -> Result<DiagnosticSummary, UserError> {
    let home = current(&app)?;
    let webview = tauri::webview_version().unwrap_or_else(|_| "unknown".to_string());
    let meta = diagnostics::runtime_meta(env!("CARGO_PKG_VERSION"), webview);
    tauri::async_runtime::spawn_blocking(move || diagnostics::build_diagnostic_summary(&home, &meta)).await.map_err(internal)
}

fn copy_text_native(text: String) -> Result<(), String> {
    #[cfg(target_os = "macos")]
    {
        if crate::macos::pasteboard::write_text(&text) {
            Ok(())
        } else {
            Err("Could not write text to the macOS pasteboard.".to_string())
        }
    }
    #[cfg(not(target_os = "macos"))]
    {
        let mut clipboard = arboard::Clipboard::new()
            .map_err(|error| format!("Could not open the clipboard: {error}"))?;
        clipboard
            .set_text(text)
            .map_err(|error| format!("Could not write the clipboard: {error}"))
    }
}

#[tauri::command]
pub async fn write_diagnostic_clipboard(text: String) -> Result<(), String> {
    if text.is_empty() {
        return Ok(());
    }
    tauri::async_runtime::spawn_blocking(move || copy_text_native(text))
        .await
        .map_err(|error| format!("Could not finish copying text: {error}"))?
}

static ERROR_REPORTS: frontend_log::ReportLimiter = frontend_log::ReportLimiter::new();

fn error_source(label: &str) -> frontend_log::Source<'_> {
    if crate::plugin_kernel::window_ipc::is_plugin_window(label) {
        frontend_log::Source::PluginWindows
    } else {
        frontend_log::Source::Window(label)
    }
}

#[tauri::command]
pub async fn report_frontend_error(window: WebviewWindow, kind: String, message: String, stack: Option<String>) {
    let Ok(home) = super::fuyu_home(window.app_handle().path()) else {
        return;
    };
    if !ERROR_REPORTS.allow(error_source(window.label()), std::time::Instant::now()) {
        return;
    }
    frontend_log::record(&home, env!("CARGO_PKG_VERSION"), window.label(), &kind, &message, stack.as_deref());
}
