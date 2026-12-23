pub(crate) mod geometry;
pub(crate) mod host;
pub(crate) mod media;
mod media_host;
#[cfg(any(windows, target_os = "macos"))]
mod native;
mod prompt_dialog;
pub(crate) mod reattach;
#[cfg(any(windows, target_os = "macos"))]
mod runtime;
#[cfg(test)]
mod tests;
#[cfg(not(any(windows, target_os = "macos")))]
mod unsupported;

use std::{
    sync::{Arc, Mutex, OnceLock},
    time::{Duration, Instant},
};

use serde::Serialize;
use tauri::{AppHandle, WebviewWindow};

use crate::{
    island,
    plugin_kernel::builtins::{self, Background},
    user_error::UserError,
};
use geometry::{CanvasFrame, CanvasFramePayload, DesktopCursorTarget, WidgetRect};
use media::{DesktopMediaGrantInfo, DesktopMediaMode};

#[cfg(any(windows, target_os = "macos"))]
use runtime as imp;
#[cfg(not(any(windows, target_os = "macos")))]
use unsupported as imp;

pub(crate) const PLUGIN_ID: &str = "desktop-widgets";
const WINDOWS_BACKGROUND: &str = "windows";
const OPEN_PAGE_EVENT: &str = "tray-menu-open-page";
const MAX_ISLAND_PAGE_ID_LEN: usize = 128;
static LAST_OPEN_PAGE_AT: OnceLock<Mutex<Option<Instant>>> = OnceLock::new();

pub(crate) fn can_open_island_page_from_window(label: &str) -> bool {
    label == crate::island::WINDOW_LABEL
        || crate::plugin_kernel::desktop_widgets_grants::is_desktop_widgets_window(label)
}

pub(crate) fn is_valid_island_page_id(page: &str) -> bool {
    (1..=MAX_ISLAND_PAGE_ID_LEN).contains(&page.len())
        && !page.starts_with(['.', '/'])
        && !page.contains("..")
        && page
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.' | ':' | '@' | '/'))
}

struct WindowsBackground(AppHandle);

impl Background for WindowsBackground {
    fn start(&self) -> Result<(), String> {
        crate::companion_windows::refresh();
        Ok(())
    }

    fn stop(&self) {
        imp::disable(&self.0);
    }

    fn running(&self) -> bool {
        imp::worker_running()
    }
}

pub(crate) fn init(app: &AppHandle) {
    host::init(app);
    if let Err(error) = builtins::register(PLUGIN_ID, WINDOWS_BACKGROUND, Arc::new(WindowsBackground(app.clone()))) {
        eprintln!("[plugins-v3] {error}");
    }
}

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
    pub work_width: f64,
    pub work_height: f64,
}

#[tauri::command]
pub async fn set_desktop_widgets_enabled(
    app: AppHandle,
    enabled: bool,
    monitor_key: Option<String>,
    monitor_keys: Option<Vec<String>>,
) -> Result<DesktopWidgetsStatus, UserError> {
    if enabled && !builtins::is_feature_enabled(PLUGIN_ID) {
        return Ok(imp::status(&app));
    }
    imp::set_enabled(app, enabled, monitor_key, monitor_keys)
}

pub(crate) fn set_enabled(
    app: AppHandle,
    enabled: bool,
    monitor_key: Option<String>,
    monitor_keys: Option<Vec<String>>,
) -> Result<(), UserError> {
    if enabled && !builtins::is_feature_enabled(PLUGIN_ID) {
        return Ok(());
    }
    imp::set_enabled(app, enabled, monitor_key, monitor_keys).map(drop)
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
pub async fn get_desktop_widget_frame(window: WebviewWindow) -> Option<CanvasFramePayload> {
    imp::get_frame(&window)
}

#[tauri::command]
pub async fn get_desktop_widget_cursor_target(app: AppHandle) -> Option<DesktopCursorTarget> {
    imp::cursor_target(&app)
}

#[tauri::command]
pub async fn set_desktop_widget_frame(
    window: WebviewWindow,
    frame: CanvasFrame,
) -> Result<Option<CanvasFramePayload>, UserError> {
    imp::set_frame(&window, frame).map_err(UserError::from)
}

#[tauri::command]
pub async fn set_desktop_widgets_interactive(window: WebviewWindow, interactive: bool) {
    imp::set_interactive(window.label(), interactive);
}

#[tauri::command]
pub async fn open_desktop_widget_island_page(app: AppHandle, window: WebviewWindow, page: String) {
    if !builtins::is_feature_enabled(PLUGIN_ID)
        || !can_open_island_page_from_window(window.label())
        || !is_valid_island_page_id(&page)
    {
        return;
    }
    let now = Instant::now();
    let allowed = LAST_OPEN_PAGE_AT
        .get_or_init(|| Mutex::new(None))
        .lock()
        .map(|mut guard| {
            if guard.is_some_and(|prev| now.duration_since(prev) < Duration::from_millis(500)) {
                false
            } else {
                *guard = Some(now);
                true
            }
        })
        .unwrap_or(true);
    if !allowed {
        return;
    }
    let _ = island::entry::open(&app, island::entry::Reveal::Show, OPEN_PAGE_EVENT, page);
}

#[tauri::command]
pub async fn pick_desktop_widget_media(
    app: AppHandle,
    window: WebviewWindow,
    mode: DesktopMediaMode,
) -> Result<Option<DesktopMediaGrantInfo>, UserError> {
    media::pick_media(app, window.label(), mode).await
}

#[tauri::command]
pub async fn list_desktop_widget_media(
    window: WebviewWindow,
    grant_id: String,
) -> Result<DesktopMediaGrantInfo, UserError> {
    media::list_media(window.label(), &grant_id)
}

#[tauri::command]
pub async fn remove_desktop_widget_media(
    window: WebviewWindow,
    grant_id: String,
) -> Result<bool, UserError> {
    media::remove_media(window.label(), &grant_id)
}

pub(crate) fn is_desktop_layer_enabled() -> bool {
    let builtin_enabled = builtins::is_feature_enabled(PLUGIN_ID);
    let settings = crate::kernel::settings();
    let raw = settings.text(crate::kernel::DESKTOP_WIDGETS_KEY);
    reattach::desktop_layer_enabled_from_settings(builtin_enabled, raw)
}

pub(crate) fn ensure_desktop_layer_watch(app: &AppHandle) {
    imp::ensure_desktop_layer_watch(app);
}

pub(crate) fn notify_desktop_layer_watch() {
    imp::notify_desktop_layer_watch();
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
            crate::desktop_widgets::get_desktop_widget_frame,
            crate::desktop_widgets::get_desktop_widget_cursor_target,
            crate::desktop_widgets::set_desktop_widget_frame,
            crate::desktop_widgets::set_desktop_widgets_interactive,
            crate::desktop_widgets::open_desktop_widget_island_page,
            crate::desktop_widgets::pick_desktop_widget_media,
            crate::desktop_widgets::list_desktop_widget_media,
            crate::desktop_widgets::remove_desktop_widget_media,
            crate::desktop_widgets::host::load_desktop_widgets_settings,
            crate::desktop_widgets::host::save_desktop_widgets_settings,
            crate::desktop_widgets::host::get_plugin_desktop_widget_grants,
            crate::desktop_widgets::host::set_plugin_desktop_widget_grant,
            crate::desktop_widgets::host::revoke_plugin_desktop_widget_grants,
        ] $($rest)*)
    };
}
pub(crate) use tauri_commands;
