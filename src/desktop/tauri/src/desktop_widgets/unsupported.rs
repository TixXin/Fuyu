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
        monitor_keys: Vec::new(),
        platform: std::env::consts::OS.to_string(),
    }
}

pub(crate) fn set_enabled(
    app: AppHandle,
    enabled: bool,
    _monitor_key: Option<String>,
    _monitor_keys: Option<Vec<String>>,
) -> Result<DesktopWidgetsStatus, UserError> {
    if enabled {
        return Err(crate::user_error::unsupported());
    }
    Ok(status(&app))
}

pub(crate) fn list_monitors(_app: &AppHandle) -> Vec<DesktopMonitorInfo> {
    Vec::new()
}

pub(crate) fn set_rects(_label: &str, _rects: Vec<WidgetRect>) {}

pub(crate) fn get_frame(_window: &tauri::WebviewWindow) -> Option<super::geometry::CanvasFramePayload> {
    None
}

pub(crate) fn cursor_target(_app: &AppHandle) -> Option<super::geometry::DesktopCursorTarget> {
    None
}

pub(crate) fn set_frame(
    _window: &tauri::WebviewWindow,
    _frame: super::geometry::CanvasFrame,
) -> Result<Option<super::geometry::CanvasFramePayload>, String> {
    Ok(None)
}

pub(crate) fn set_interactive(_label: &str, _interactive: bool) {}

pub(crate) fn disable(_app: &AppHandle) {}

pub(crate) fn worker_running() -> bool {
    false
}

pub(crate) fn ensure_desktop_layer_watch(_app: &AppHandle) {}

pub(crate) fn notify_desktop_layer_watch() {}

pub(crate) fn shutdown() {}
