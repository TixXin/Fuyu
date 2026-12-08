pub(crate) mod geometry;
#[cfg(any(windows, target_os = "macos"))]
mod runtime;
#[cfg(test)]
mod tests;
#[cfg(not(any(windows, target_os = "macos")))]
mod unsupported;

use serde::Serialize;
use tauri::{AppHandle, WebviewWindow};

use crate::user_error::UserError;
use geometry::WidgetRect;

#[cfg(any(windows, target_os = "macos"))]
use runtime as imp;
#[cfg(not(any(windows, target_os = "macos")))]
use unsupported as imp;

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DesktopWidgetsStatus {
    pub supported: bool,
    pub open: bool,
    pub visible: bool,
    pub suspended: bool,
    pub monitor_key: Option<String>,
    pub monitor_keys: Vec<String>,
    pub platform: String,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DesktopMonitorInfo {
    pub key: String,
    pub name: String,
    pub width: u32,
    pub height: u32,
    pub scale_factor: f64,
    pub is_primary: bool,
}

#[tauri::command]
pub async fn set_desktop_widgets_enabled(
    app: AppHandle,
    enabled: bool,
    monitor_key: Option<String>,
    monitor_keys: Option<Vec<String>>,
) -> Result<DesktopWidgetsStatus, UserError> {
    imp::set_enabled(app, enabled, monitor_key, monitor_keys)
}

#[tauri::command]
pub async fn get_desktop_widgets_status(app: AppHandle) -> DesktopWidgetsStatus {
    imp::status(&app)
}

#[tauri::command]
pub async fn list_desktop_widget_monitors(app: AppHandle) -> Vec<DesktopMonitorInfo> {
    imp::list_monitors(&app)
}

#[tauri::command]
pub async fn set_desktop_widget_rects(window: WebviewWindow, rects: Vec<WidgetRect>) {
    imp::set_rects(window.label(), rects);
}

#[tauri::command]
pub async fn set_desktop_widgets_interactive(window: WebviewWindow, interactive: bool) {
    imp::set_interactive(window.label(), interactive);
}

#[tauri::command]
pub async fn open_desktop_widget_island_page(app: AppHandle, page: String) {
    imp::open_island_page(&app, page);
}

pub(crate) fn shutdown() {
    imp::shutdown();
}

macro_rules! tauri_commands {
    ($next:ident [$($done:tt)*] $($rest:tt)*) => {
        $next!([$($done)*
            crate::desktop_widgets::set_desktop_widgets_enabled,
            crate::desktop_widgets::get_desktop_widgets_status,
            crate::desktop_widgets::list_desktop_widget_monitors,
            crate::desktop_widgets::set_desktop_widget_rects,
            crate::desktop_widgets::set_desktop_widgets_interactive,
            crate::desktop_widgets::open_desktop_widget_island_page,
        ] $($rest)*)
    };
}
pub(crate) use tauri_commands;
