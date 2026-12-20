use std::{
    sync::{mpsc, Arc, OnceLock},
    thread,
};

use plugin_base::{host_service, ServeError};
use serde_json::Value;
use tauri::{AppHandle, Manager};

use super::plugin_windows_driver::TauriWindowDriver;

#[path = "plugin_windows_hit_test.rs"]
pub(super) mod hit_test;

pub(crate) use fuyu_kernel::plugin_kernel::plugin_windows::{
    encode_query_component, InteractiveRect, PluginWindowInfo, PluginWindowList,
    PluginWindowOpenSpec, WINDOW_PREFIX,
};
pub(super) use fuyu_kernel::plugin_kernel::plugin_windows::{
    closed_payload, window_url_with_options, ControlRequest, CreateWindow, WindowDriver,
    WindowManager, WindowPatch,
};

static MANAGER: OnceLock<WindowManager> = OnceLock::new();
static DRIVER: OnceLock<Arc<dyn WindowDriver>> = OnceLock::new();
static APP: OnceLock<AppHandle> = OnceLock::new();
static EVENT_TX: OnceLock<mpsc::Sender<Value>> = OnceLock::new();

pub(super) fn manager() -> &'static WindowManager {
    MANAGER.get_or_init(WindowManager::new)
}

fn driver() -> Result<&'static dyn WindowDriver, ServeError> {
    DRIVER
        .get()
        .map(Arc::as_ref)
        .ok_or_else(|| ServeError::new("failed", "the plugin window backend is not initialized"))
}

pub(super) fn dispatch_window_event(payload: Value) {
    let sender = EVENT_TX.get_or_init(|| {
        let (tx, rx) = mpsc::channel::<Value>();
        let _ = thread::Builder::new().name("plugin-window-events".into()).spawn(move || {
            for event in rx {
                super::notify_window_event(event);
            }
        });
        tx
    });
    let _ = sender.send(payload);
}

pub(crate) fn init(app: &AppHandle) {
    let _ = APP.set(app.clone());
    let _ = DRIVER.set(Arc::new(TauriWindowDriver { app: app.clone() }));
}

pub(crate) fn sync_desktop_layer_enabled(app: &AppHandle, enabled: bool) {
    super::plugin_windows_driver::sync_desktop_layer_enabled(app, enabled);
}

#[cfg(windows)]
pub(crate) fn desktop_layer_windows() -> Vec<(String, bool, bool)> {
    manager()
        .list(None)
        .into_iter()
        .map(|info| (info.label, info.layer == "desktop", info.visible))
        .collect()
}

#[cfg(windows)]
pub(crate) fn visible_desktop_layer_count() -> usize {
    manager()
        .list(None)
        .into_iter()
        .filter(|info| info.layer == "desktop" && info.visible)
        .count()
}

#[cfg(windows)]
pub(crate) fn reattach_desktop_window(app: &AppHandle, label: &str) {
    super::plugin_windows_driver::reattach_desktop_window(app, label);
}

fn after_window_change(info: &PluginWindowInfo) {
    let Some(app) = APP.get() else {
        return;
    };
    if info.layer == "desktop" && info.visible {
        if crate::desktop_widgets::is_desktop_layer_enabled() {
            crate::desktop_widgets::ensure_desktop_layer_watch(app);
        } else {
            super::plugin_windows_driver::enforce_desktop_window_hidden(app, &info.label);
        }
    } else {
        crate::desktop_widgets::notify_desktop_layer_watch();
    }
}

pub(crate) fn close_all(app: &AppHandle) {
    hit_test::clear_all();
    let tracked = manager().drain_labels();
    for label in tracked {
        #[cfg(target_os = "macos")]
        crate::macos::island_panel::forget_panel(app, &label);
        if let Some(window) = app.get_webview_window(&label) {
            let _ = window.destroy();
        }
    }
    for (label, window) in app.webview_windows() {
        if label.starts_with(WINDOW_PREFIX) {
            #[cfg(target_os = "macos")]
            crate::macos::island_panel::forget_panel(app, &label);
            let _ = window.destroy();
        }
    }
}

pub(crate) fn clear() {
    hit_test::clear_all();
    let tracked = manager().drain_labels();
    if let Some(driver) = DRIVER.get() {
        for label in tracked {
            driver.close(&label);
        }
    }
}

pub(crate) fn close_for_widget_instance(instance_id: Option<&str>) -> usize {
    let Some(driver) = DRIVER.get() else {
        return 0;
    };
    let events = manager().close_for_widget_instance(driver.as_ref(), instance_id);
    let count = events.len();
    for event in events {
        dispatch_window_event(event);
    }
    count
}

#[tauri::command]
pub(crate) fn close_widget_plugin_windows(
    window: tauri::WebviewWindow,
    instance_id: Option<String>,
) -> Result<usize, String> {
    let label = window.label();
    if label != crate::settings_window::WINDOW_LABEL && !label.starts_with("desktop-widgets") {
        return Err("This window is not allowed to close widget-owned plugin windows.".to_owned());
    }
    Ok(close_for_widget_instance(instance_id.as_deref()))
}

#[host_service("pluginKernel.windowOpen")]
pub(crate) fn window_open(spec: PluginWindowOpenSpec) -> Result<PluginWindowInfo, ServeError> {
    let info = manager().open(driver()?, spec)?;
    after_window_change(&info);
    Ok(info)
}

#[host_service("pluginKernel.windowControl")]
#[expect(clippy::too_many_arguments, reason = "IPC parameters for pluginKernel.windowControl")]
pub(crate) fn window_control(
    plugin_id: String,
    window_id: Option<String>,
    action: String,
    title: Option<String>,
    layer: Option<String>,
    width: Option<f64>,
    height: Option<f64>,
    x: Option<f64>,
    y: Option<f64>,
    always_on_top: Option<bool>,
    above_fullscreen: Option<bool>,
    non_activating: Option<bool>,
    frameless: Option<bool>,
    content_protected: Option<bool>,
    opacity: Option<f64>,
    display_id: Option<String>,
    anchor: Option<String>,
    interactive_rects: Option<Vec<InteractiveRect>>,
    resizable: Option<bool>,
    click_through: Option<bool>,
    focusable: Option<bool>,
) -> Result<Option<PluginWindowInfo>, ServeError> {
    let (info, events) = manager().control(
        driver()?,
        ControlRequest {
            plugin_id,
            window_id,
            action,
            title,
            layer,
            width,
            height,
            x,
            y,
            always_on_top,
            above_fullscreen,
            non_activating,
            frameless,
            content_protected,
            opacity,
            display_id,
            anchor,
            interactive_rects,
            resizable,
            click_through,
            focusable,
        },
    )?;
    for event in events {
        dispatch_window_event(event);
    }
    match &info {
        Some(item) => after_window_change(item),
        None => crate::desktop_widgets::notify_desktop_layer_watch(),
    }
    Ok(info)
}

#[host_service("pluginKernel.windowList")]
pub(crate) fn window_list(plugin_id: Option<String>) -> PluginWindowList {
    PluginWindowList {
        windows: manager().list(plugin_id.as_deref()),
    }
}

#[cfg(test)]
#[path = "plugin_windows_tests.rs"]
mod tests;
