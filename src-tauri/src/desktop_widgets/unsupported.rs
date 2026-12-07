use tauri::AppHandle;

use super::{geometry::WidgetRect, DesktopMonitorInfo, DesktopWidgetsStatus};
use crate::user_error::UserError;

pub(crate) fn status(_app: &AppHandle) -> DesktopWidgetsStatus {
    DesktopWidgetsStatus {
        supported: false,
        open: false,
        visible: false,
        suspended: false,
        monitor_key: None,
        platform: std::env::consts::OS.to_string(),
    }
}

pub(crate) fn set_enabled(
    app: AppHandle,
    enabled: bool,
    _monitor_key: Option<String>,
) -> Result<DesktopWidgetsStatus, UserError> {
    if enabled {
        return Err(crate::user_error::unsupported());
    }
    Ok(status(&app))
}

pub(crate) fn list_monitors(_app: &AppHandle) -> Vec<DesktopMonitorInfo> {
    Vec::new()
}

pub(crate) fn set_rects(_rects: Vec<WidgetRect>) {}

pub(crate) fn set_interactive(_interactive: bool) {}

pub(crate) fn open_island_page(_app: &AppHandle, _page: String) {}

pub(crate) fn shutdown() {}
