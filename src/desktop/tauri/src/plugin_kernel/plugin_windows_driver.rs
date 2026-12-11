use serde_json::json;
use tauri::{
    AppHandle, LogicalPosition, LogicalSize, Manager, Position, Size, WebviewUrl, WebviewWindow,
    WebviewWindowBuilder, WindowEvent,
};

use super::plugin_windows::{
    closed_payload, dispatch_window_event, manager, window_url, CreateWindow, WindowDriver,
    WindowPatch,
};

#[cfg(windows)]
fn apply_desktop_layer(window: &WebviewWindow, desktop: bool, click_through: bool) -> Result<(), String> {
    let target = window.clone();
    window
        .run_on_main_thread(move || {
            let Ok(hwnd) = target.hwnd() else {
                return;
            };
            let handle = windows::Win32::Foundation::HWND(hwnd.0);
            if desktop {
                let _ = crate::win32::desktop_layer::attach_to_desktop(handle);
                let _ = crate::win32::desktop_layer::set_click_through(handle, click_through);
            } else {
                crate::win32::desktop_layer::detach_from_desktop(handle);
                let _ = target.set_ignore_cursor_events(click_through);
            }
        })
        .map_err(|error| error.to_string())
}

#[cfg(target_os = "macos")]
fn apply_desktop_layer(window: &WebviewWindow, desktop: bool, click_through: bool) -> Result<(), String> {
    let target = window.clone();
    window
        .run_on_main_thread(move || {
            if desktop {
                let _ = crate::macos::desktop_layer::attach_to_desktop(&target);
                let _ = crate::macos::desktop_layer::set_click_through(&target, click_through);
            } else {
                crate::macos::desktop_layer::detach_from_desktop(&target);
                let _ = target.set_ignore_cursor_events(click_through);
            }
        })
        .map_err(|error| error.to_string())
}

#[cfg(not(any(windows, target_os = "macos")))]
fn apply_desktop_layer(_window: &WebviewWindow, _desktop: bool, _click_through: bool) -> Result<(), String> {
    Ok(())
}

#[cfg(windows)]
fn apply_focusable(window: &WebviewWindow, focusable: bool) {
    let target = window.clone();
    let _ = window.run_on_main_thread(move || {
        if let Ok(hwnd) = target.hwnd() {
            crate::win32::window::set_no_activate(windows::Win32::Foundation::HWND(hwnd.0), !focusable);
        }
    });
}

#[cfg(not(windows))]
fn apply_focusable(window: &WebviewWindow, focusable: bool) {
    let _ = window.set_focusable(focusable);
}

#[cfg(windows)]
fn show_window(window: &WebviewWindow, focusable: bool) -> Result<(), String> {
    if focusable {
        return window.show().map_err(|error| error.to_string());
    }
    let target = window.clone();
    window
        .run_on_main_thread(move || {
            if let Ok(hwnd) = target.hwnd() {
                let handle = windows::Win32::Foundation::HWND(hwnd.0);
                crate::win32::window::set_no_activate(handle, true);
                crate::win32::window::show_without_activating(handle);
            }
        })
        .map_err(|error| error.to_string())
}

#[cfg(not(windows))]
fn show_window(window: &WebviewWindow, focusable: bool) -> Result<(), String> {
    let _ = window.set_focusable(focusable);
    window.show().map_err(|error| error.to_string())
}

pub(super) struct TauriWindowDriver {
    pub(super) app: AppHandle,
}

impl TauriWindowDriver {
    fn get(&self, label: &str) -> Result<WebviewWindow, String> {
        self.app
            .get_webview_window(label)
            .ok_or_else(|| format!("plugin window {label} is not open"))
    }
}

impl WindowDriver for TauriWindowDriver {
    fn exists(&self, label: &str) -> bool {
        self.app.get_webview_window(label).is_some()
    }

    fn create(&self, spec: &CreateWindow) -> Result<(), String> {
        let is_desktop = spec.layer == "desktop";
        let url = window_url(&spec.plugin_id, &spec.window_id, &spec.kind, &spec.title);
        let mut builder = WebviewWindowBuilder::new(&self.app, &spec.label, WebviewUrl::App(url.into()))
            .title(&spec.title)
            .decorations(false)
            .transparent(true)
            .shadow(false)
            .always_on_top(!is_desktop && spec.always_on_top)
            .resizable(spec.resizable)
            .visible(spec.visible)
            .skip_taskbar(is_desktop || spec.kind == "widget")
            .focused(!is_desktop && spec.focusable && spec.kind == "overlay" && spec.visible)
            .focusable(!is_desktop && spec.focusable)
            .accept_first_mouse(true)
            .inner_size(spec.width, spec.height);
        if let (Some(x), Some(y)) = (spec.x, spec.y) {
            builder = builder.position(x, y);
        }
        let window = builder.build().map_err(|error| error.to_string())?;
        if is_desktop {
            apply_desktop_layer(&window, true, spec.click_through)?;
        } else {
            apply_focusable(&window, spec.focusable);
            let _ = window.set_ignore_cursor_events(spec.click_through);
        }
        attach_events(&window, spec.plugin_id.clone(), spec.window_id.clone(), spec.label.clone());
        if spec.visible {
            crate::webview_memory::showing(&window);
        } else {
            crate::webview_memory::hidden_auxiliary(&window);
        }
        Ok(())
    }

    fn update(&self, label: &str, patch: &WindowPatch) -> Result<(), String> {
        let window = self.get(label)?;
        if let Some(title) = &patch.title {
            window.set_title(title).map_err(|error| error.to_string())?;
        }
        if let Some((width, height)) = patch.size {
            window
                .set_size(Size::Logical(LogicalSize::new(width, height)))
                .map_err(|error| error.to_string())?;
        }
        if let Some((x, y)) = patch.position {
            window
                .set_position(Position::Logical(LogicalPosition::new(x, y)))
                .map_err(|error| error.to_string())?;
        }
        if let Some(layer) = &patch.layer {
            let desktop = layer == "desktop";
            if desktop {
                let _ = window.set_always_on_top(false);
            }
            apply_desktop_layer(&window, desktop, patch.click_through.unwrap_or(false))?;
        }
        if let Some(always_on_top) = patch.always_on_top {
            if patch.layer.as_deref() != Some("desktop") {
                window.set_always_on_top(always_on_top).map_err(|error| error.to_string())?;
            }
        }
        if let Some(resizable) = patch.resizable {
            window.set_resizable(resizable).map_err(|error| error.to_string())?;
        }
        if let Some(click_through) = patch.click_through {
            window.set_ignore_cursor_events(click_through).map_err(|error| error.to_string())?;
        }
        if let Some(focusable) = patch.focusable {
            if patch.layer.as_deref() != Some("desktop") {
                apply_focusable(&window, focusable);
            }
        }
        Ok(())
    }

    fn show(&self, label: &str, focusable: bool) -> Result<(), String> {
        let window = self.get(label)?;
        crate::webview_memory::showing(&window);
        show_window(&window, focusable)
    }

    fn hide(&self, label: &str) -> Result<(), String> {
        let window = self.get(label)?;
        window.hide().map_err(|error| error.to_string())?;
        crate::webview_memory::hidden_auxiliary(&window);
        Ok(())
    }

    fn focus(&self, label: &str) -> Result<(), String> {
        let window = self.get(label)?;
        crate::webview_memory::showing(&window);
        window.set_focus().map_err(|error| error.to_string())
    }

    fn close(&self, label: &str) {
        crate::webview_memory::forget(label);
        if let Some(window) = self.app.get_webview_window(label) {
            let _ = apply_desktop_layer(&window, false, false);
            let _ = window.destroy();
        }
    }
}

fn attach_events(window: &WebviewWindow, plugin_id: String, window_id: String, label: String) {
    let tracked = window.clone();
    window.on_window_event(move |event| {
        let scale = || {
            tracked
                .scale_factor()
                .ok()
                .filter(|factor| factor.is_finite() && *factor > 0.0)
                .unwrap_or(1.0)
        };
        let payload = match event {
            WindowEvent::Focused(focused) => {
                manager().on_focused(&plugin_id, &window_id, &label, *focused);
                Some(json!({
                    "pluginId": plugin_id,
                    "windowId": window_id,
                    "label": label,
                    "type": "focused",
                    "focused": *focused,
                }))
            }
            WindowEvent::Moved(position) => {
                let factor = scale();
                let (x, y) = (f64::from(position.x) / factor, f64::from(position.y) / factor);
                manager().on_moved(&plugin_id, &window_id, &label, x, y);
                Some(json!({
                    "pluginId": plugin_id,
                    "windowId": window_id,
                    "label": label,
                    "type": "moved",
                    "x": x,
                    "y": y,
                }))
            }
            WindowEvent::Resized(size) => {
                let factor = scale();
                let (width, height) = (f64::from(size.width) / factor, f64::from(size.height) / factor);
                manager().on_resized(&plugin_id, &window_id, &label, width, height);
                Some(json!({
                    "pluginId": plugin_id,
                    "windowId": window_id,
                    "label": label,
                    "type": "resized",
                    "width": width,
                    "height": height,
                }))
            }
            WindowEvent::Destroyed => {
                crate::webview_memory::forget(&label);
                manager()
                    .on_destroyed(&plugin_id, &window_id, &label)
                    .then(|| closed_payload(&plugin_id, &window_id, &label))
            }
            _ => None,
        };
        if let Some(payload) = payload {
            dispatch_window_event(payload);
        }
    });
}
