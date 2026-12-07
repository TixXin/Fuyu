pub(crate) mod geometry;
#[cfg(not(windows))]
mod unsupported;
#[cfg(windows)]
mod windows;

use serde::Serialize;
use tauri::AppHandle;

use geometry::WidgetRect;
use crate::user_error::UserError;

#[cfg(not(windows))]
use unsupported as imp;
#[cfg(windows)]
use windows as imp;

#[cfg_attr(not(windows), allow(dead_code))]
pub(crate) const WINDOW_LABEL: &str = "desktop-widgets";

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DesktopWidgetsStatus {
    pub supported: bool,
    pub open: bool,
    pub visible: bool,
    pub suspended: bool,
    pub monitor_key: Option<String>,
    pub platform: String,
}

#[derive(Debug, Clone, Serialize)]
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
) -> Result<DesktopWidgetsStatus, UserError> {
    imp::set_enabled(app, enabled, monitor_key)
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
pub async fn set_desktop_widget_rects(rects: Vec<WidgetRect>) {
    imp::set_rects(rects);
}

#[tauri::command]
pub async fn set_desktop_widgets_interactive(interactive: bool) {
    imp::set_interactive(interactive);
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
