use serde_json::json;
#[cfg(not(windows))]
use tauri::{LogicalPosition, LogicalSize, Position, Size};
use tauri::{AppHandle, Emitter, Manager, WebviewUrl, WebviewWindow, WebviewWindowBuilder, WindowEvent};

use fuyu_kernel::plugin_kernel::plugin_windows::{DisplaySpace, PhysicalMonitor};
#[cfg(windows)]
use fuyu_kernel::plugin_kernel::plugin_windows::{plan_window_bounds_update, PhysicalBounds};

use crate::island::screen;

use super::plugin_windows::{
    closed_payload, dispatch_window_event, effective_desktop_window_visible,
    hit_test::{self, DisplayWorkArea},
    manager, plan_desktop_layer_sync, plan_layer_change_visibility, should_allow_driver_focus,
    should_allow_driver_show, window_url_with_options, CreateWindow, LayerVisibilityAction,
    WindowDriver, WindowPatch,
};

#[cfg(windows)]
use super::plugin_windows::{plan_reattach_desktop_window, ReattachAction};

const CHROME_UPDATED_EVENT: &str = "plugin-window-chrome-updated";

fn physical_monitors(app: &AppHandle) -> Vec<PhysicalMonitor> {
    let monitors = app.available_monitors().unwrap_or_default();
    let primary = app.primary_monitor().ok().flatten().map(|m| (*m.position(), *m.size()));
    monitors
        .iter()
        .enumerate()
        .map(|(index, monitor)| {
            let raw_pos = *monitor.position();
            let raw_size = *monitor.size();
            let origin = screen::monitor_origin(monitor);
            let size = screen::monitor_size(monitor);
            let work = screen::monitor_work_rect(monitor);
            PhysicalMonitor {
                id: format!("{index}:{}x{}@{},{}", raw_size.width, raw_size.height, raw_pos.x, raw_pos.y),
                monitor_key: format!("{},{}:{}x{}", origin.x, origin.y, size.width, size.height),
                name: monitor.name().cloned(),
                primary: primary == Some((raw_pos, raw_size)),
                bounds: (origin.x, origin.y, size.width as i32, size.height as i32),
                work,
                scale: screen::monitor_scale(monitor).max(1.0),
            }
        })
        .collect()
}

fn display_space(app: &AppHandle) -> DisplaySpace {
    DisplaySpace::from_monitors(&physical_monitors(app))
}

fn display_work_areas(app: &AppHandle) -> Vec<DisplayWorkArea> {
    display_space(app).work_areas()
}

fn logical_cursor(app: &AppHandle) -> Option<(f64, f64)> {
    let (cx, cy) = screen::cursor_position()?;
    #[cfg(target_os = "macos")]
    {
        let _ = app;
        Some((cx, cy))
    }
    #[cfg(not(target_os = "macos"))]
    {
        Some(display_space(app).physical_to_logical(cx, cy))
    }
}

#[cfg(windows)]
fn apply_physical_bounds(window: &WebviewWindow, b: PhysicalBounds) -> Result<(), String> {
    let applied = window.hwnd().is_ok_and(|hwnd| {
        let ok = crate::win32::window::set_bounds(hwnd, b.x, b.y, b.width, b.height);
        if ok && screen::window_position(window).ok().zip(screen::window_size(window).ok()).is_some_and(|(p, s)| (p.x, p.y, s.width, s.height) != (b.x, b.y, b.width, b.height)) {
            let _ = crate::win32::window::set_bounds(hwnd, b.x, b.y, b.width, b.height);
        }
        ok
    });
    if !applied {
        screen::set_window_position(window, tauri::PhysicalPosition::new(b.x, b.y))?;
        screen::set_window_size(window, tauri::PhysicalSize::new(b.width, b.height))?;
    }
    Ok(())
}

fn resolve_position(
    app: &AppHandle,
    explicit: Option<(f64, f64)>,
    anchor: Option<&str>,
    display_id: Option<&str>,
    size: (f64, f64),
) -> Option<(f64, f64)> {
    if anchor.is_none() && display_id.is_none() {
        return explicit;
    }
    let displays = display_work_areas(app);
    let cursor = if anchor == Some("cursor") { logical_cursor(app) } else { None };
    hit_test::resolve_window_position(explicit, anchor, display_id, size, cursor, &displays)
}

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
fn apply_native_overlay(
    window: &WebviewWindow,
    non_activating: bool,
    above_fullscreen: bool,
    always_on_top: bool,
    focusable: bool,
) -> Result<(), String> {
    let target = window.clone();
    window
        .run_on_main_thread(move || {
            if let Ok(hwnd) = target.hwnd() {
                let handle = windows::Win32::Foundation::HWND(hwnd.0);
                let _ = target.set_focusable(focusable && !non_activating);
                crate::win32::window::set_no_activate(handle, non_activating || !focusable);
                if above_fullscreen {
                    let _ = crate::win32::z_order::set_topmost(handle, true);
                } else {
                    let _ = target.set_always_on_top(always_on_top);
                }
            }
        })
        .map_err(|error| error.to_string())
}

#[cfg(target_os = "macos")]
fn apply_native_overlay(
    window: &WebviewWindow,
    non_activating: bool,
    above_fullscreen: bool,
    always_on_top: bool,
    focusable: bool,
) -> Result<(), String> {
    let target = window.clone();
    window
        .run_on_main_thread(move || {
            let _ = crate::macos::island_panel::configure_plugin_panel(
                &target,
                non_activating,
                above_fullscreen,
                always_on_top,
                focusable,
            );
            if !non_activating && !above_fullscreen {
                let _ = target.set_focusable(focusable);
                let _ = target.set_always_on_top(always_on_top);
            }
        })
        .map_err(|error| error.to_string())
}

#[cfg(not(any(windows, target_os = "macos")))]
fn apply_native_overlay(
    window: &WebviewWindow,
    _non_activating: bool,
    _above_fullscreen: bool,
    always_on_top: bool,
    focusable: bool,
) -> Result<(), String> {
    let _ = window.set_focusable(focusable);
    let _ = window.set_always_on_top(always_on_top);
    Ok(())
}

#[cfg(target_os = "macos")]
fn apply_opacity(window: &WebviewWindow, opacity: f64) {
    let target = window.clone();
    let _ = window.run_on_main_thread(move || {
        crate::macos::island_panel::set_window_opacity(&target, opacity);
    });
}

#[cfg(not(target_os = "macos"))]
fn apply_opacity(_window: &WebviewWindow, _opacity: f64) {}

#[cfg(windows)]
fn show_window(window: &WebviewWindow, activate: bool) -> Result<(), String> {
    if activate {
        return window.show().map_err(|error| error.to_string());
    }
    let target = window.clone();
    window
        .run_on_main_thread(move || {
            if let Ok(hwnd) = target.hwnd() {
                let handle = windows::Win32::Foundation::HWND(hwnd.0);
                let _ = crate::win32::window::show_keeping_inactive(handle, || target.show());
                crate::win32::window::set_no_activate(handle, true);
                crate::win32::window::show_without_activating(handle);
            }
        })
        .map_err(|error| error.to_string())
}

#[cfg(target_os = "macos")]
fn show_window(window: &WebviewWindow, activate: bool) -> Result<(), String> {
    let target = window.clone();
    window
        .run_on_main_thread(move || {
            if !activate {
                if crate::macos::island_panel::show_panel_without_key(target.app_handle(), target.label()) {
                    return;
                }
            } else if crate::macos::island_panel::make_panel_key(target.app_handle(), target.label()) {
                return;
            }
            let _ = target.set_focusable(activate);
            let _ = target.show();
        })
        .map_err(|error| error.to_string())
}

#[cfg(not(any(windows, target_os = "macos")))]
fn show_window(window: &WebviewWindow, activate: bool) -> Result<(), String> {
    let _ = window.set_focusable(activate);
    window.show().map_err(|error| error.to_string())
}

#[cfg(windows)]
fn show_desktop_window(window: &WebviewWindow) -> Result<(), String> {
    let target = window.clone();
    window
        .run_on_main_thread(move || {
            if let Ok(hwnd) = target.hwnd() {
                let handle = windows::Win32::Foundation::HWND(hwnd.0);
                let _ = crate::win32::window::show_keeping_inactive(handle, || target.show());
                let _ = crate::win32::desktop_layer::attach_to_desktop(handle);
                crate::win32::window::show_without_activating(handle);
                let _ = crate::win32::desktop_layer::send_to_bottom(handle);
            }
        })
        .map_err(|error| error.to_string())
}

#[cfg(target_os = "macos")]
fn show_desktop_window(window: &WebviewWindow) -> Result<(), String> {
    show_window(window, false)?;
    let target = window.clone();
    window
        .run_on_main_thread(move || {
            let _ = crate::macos::desktop_layer::send_to_bottom(&target);
        })
        .map_err(|error| error.to_string())
}

#[cfg(not(any(windows, target_os = "macos")))]
fn show_desktop_window(window: &WebviewWindow) -> Result<(), String> {
    show_window(window, false)
}

fn hide_window(window: &WebviewWindow) -> Result<(), String> {
    #[cfg(windows)]
    {
        let target = window.clone();
        window
            .run_on_main_thread(move || {
                if let Ok(hwnd) = target.hwnd() {
                    let handle = windows::Win32::Foundation::HWND(hwnd.0);
                    let _ = crate::win32::window::keeping_extended_style(handle, || target.hide());
                }
            })
            .map_err(|error| error.to_string())?;
    }
    #[cfg(target_os = "macos")]
    {
        let target = window.clone();
        window
            .run_on_main_thread(move || {
                if !crate::macos::island_panel::hide_panel(target.app_handle(), target.label()) {
                    let _ = target.hide();
                }
            })
            .map_err(|error| error.to_string())?;
    }
    #[cfg(not(any(windows, target_os = "macos")))]
    window.hide().map_err(|error| error.to_string())?;
    Ok(())
}

pub(super) fn sync_desktop_layer_enabled(app: &AppHandle, enabled: bool) {
    let windows = manager().list(None);
    let plan = plan_desktop_layer_sync(&windows, enabled);
    for label in plan.hide_labels {
        hit_test::remove_target(&label);
        if let Some(window) = app.get_webview_window(&label) {
            let _ = hide_window(&window);
            crate::webview_memory::hidden_auxiliary(&window);
        }
    }
    for label in plan.show_labels {
        let Some(info) = manager().info_by_label(&label) else {
            continue;
        };
        if info.layer != "desktop" || !info.visible {
            continue;
        }
        if let Some(window) = app.get_webview_window(&label) {
            let _ = apply_desktop_layer(&window, true, info.click_through);
            crate::webview_memory::showing(&window);
            let _ = show_desktop_window(&window);
            if !info.click_through && !info.interactive_rects.is_empty() {
                hit_test::sync_target(app, &label, info.interactive_rects);
            }
        }
    }
    for info in windows {
        if info.layer == "desktop" && info.visible {
            dispatch_window_event(json!({
                "pluginId": info.plugin_id,
                "windowId": info.window_id,
                "label": info.label,
                "type": "suppressed",
                "suppressed": !enabled,
            }));
        }
    }
}

pub(super) fn enforce_desktop_window_hidden(app: &AppHandle, label: &str) {
    hit_test::remove_target(label);
    if let Some(window) = app.get_webview_window(label) {
        let _ = hide_window(&window);
        crate::webview_memory::hidden_auxiliary(&window);
    }
}

pub(super) fn ensure_desktop_window_visible(app: &AppHandle, label: &str) {
    let handle = app.clone();
    let target_label = label.to_owned();
    let _ = app.run_on_main_thread(move || {
        if !crate::desktop_widgets::is_desktop_layer_enabled() {
            return;
        }
        let Some(info) = manager().info_by_label(&target_label) else {
            return;
        };
        if info.layer != "desktop" || !info.visible {
            return;
        }
        let Some(window) = handle.get_webview_window(&target_label) else {
            return;
        };
        if window.is_visible().unwrap_or(false) {
            return;
        }
        let _ = apply_desktop_layer(&window, true, info.click_through);
        crate::webview_memory::showing(&window);
        let _ = show_desktop_window(&window);
        if !info.click_through && !info.interactive_rects.is_empty() {
            hit_test::sync_target(&handle, &target_label, info.interactive_rects);
        }
    });
}

#[cfg(windows)]
pub(super) fn reattach_desktop_window(app: &AppHandle, label: &str) {
    let Some(info) = manager().info_by_label(label) else {
        return;
    };
    let Some(window) = app.get_webview_window(label) else {
        return;
    };
    let Ok(hwnd) = window.hwnd() else {
        return;
    };
    let handle = windows::Win32::Foundation::HWND(hwnd.0);
    let action = plan_reattach_desktop_window(
        crate::desktop_widgets::is_desktop_layer_enabled(),
        &info.layer,
        info.visible,
        crate::win32::window::is_visible(handle),
        crate::win32::window::is_minimized(handle),
    );
    if action == ReattachAction::Skip {
        return;
    }
    let _ = crate::win32::desktop_layer::attach_to_desktop(handle);
    if action == ReattachAction::ShowAndReattach {
        crate::webview_memory::showing(&window);
        crate::win32::window::show_without_activating(handle);
        if !info.click_through && !info.interactive_rects.is_empty() {
            hit_test::sync_target(app, label, info.interactive_rects);
        }
    }
    let _ = crate::win32::desktop_layer::send_to_bottom(handle);
}

fn emit_chrome(app: &AppHandle, label: &str, frameless: bool, opacity: f64) {
    let _ = app.emit_to(
        label,
        CHROME_UPDATED_EVENT,
        json!({ "frameless": frameless, "opacity": opacity }),
    );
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
        let master_enabled = crate::desktop_widgets::is_desktop_layer_enabled();
        let should_show = effective_desktop_window_visible(&spec.layer, spec.visible, master_enabled);
        let resolved_pos = resolve_position(
            &self.app,
            spec.x.zip(spec.y),
            spec.anchor.as_deref(),
            spec.display_id.as_deref(),
            (spec.width, spec.height),
        );
        let activate = !is_desktop && !spec.non_activating && spec.focusable;
        #[cfg(windows)]
        let defer_show = is_desktop || !activate || spec.above_fullscreen || resolved_pos.is_some();
        #[cfg(not(windows))]
        let defer_show = is_desktop || !activate || spec.above_fullscreen;
        let url = window_url_with_options(
            &spec.plugin_id,
            &spec.window_id,
            &spec.kind,
            &spec.title,
            spec.frameless,
            spec.opacity,
        );
        let builder = WebviewWindowBuilder::new(&self.app, &spec.label, WebviewUrl::App(url.into()))
            .title(&spec.title)
            .decorations(false)
            .transparent(true)
            .shadow(false)
            .always_on_top(!is_desktop && (spec.always_on_top || spec.above_fullscreen))
            .resizable(spec.resizable)
            .visible(if defer_show { false } else { should_show })
            .skip_taskbar(is_desktop || spec.kind == "widget" || spec.non_activating)
            .focused(activate && spec.kind == "overlay" && should_show)
            .focusable(!is_desktop && spec.focusable)
            .accept_first_mouse(true)
            .inner_size(spec.width, spec.height);
        #[cfg(not(windows))]
        let builder = match resolved_pos {
            Some((x, y)) => builder.position(x, y),
            None => builder,
        };
        let window = builder.build().map_err(|error| error.to_string())?;
        #[cfg(windows)]
        if let Some((x, y)) = resolved_pos {
            let bounds = display_space(&self.app).logical_rect_to_physical(x, y, spec.width, spec.height);
            apply_physical_bounds(&window, bounds)?;
        }
        if spec.content_protected {
            let _ = window.set_content_protected(true);
        }
        if (spec.opacity - hit_test::MAX_OPACITY).abs() > 1e-6 {
            apply_opacity(&window, spec.opacity);
        }
        if is_desktop {
            apply_desktop_layer(&window, true, spec.click_through)?;
            #[cfg(target_os = "macos")]
            if !should_show {
                let _ = hide_window(&window);
            }
        } else {
            apply_native_overlay(
                &window,
                spec.non_activating,
                spec.above_fullscreen,
                spec.always_on_top,
                spec.focusable,
            )?;
            let _ = window.set_ignore_cursor_events(spec.click_through || !spec.interactive_rects.is_empty());
        }
        if should_show && !spec.click_through && !spec.interactive_rects.is_empty() {
            hit_test::sync_target(&self.app, &spec.label, spec.interactive_rects.clone());
        }
        if defer_show && should_show {
            if is_desktop {
                show_desktop_window(&window)?;
            } else {
                show_window(&window, activate)?;
            }
        }
        attach_events(&window, spec.plugin_id.clone(), spec.window_id.clone(), spec.label.clone());
        if should_show {
            crate::webview_memory::showing(&window);
        } else {
            crate::webview_memory::hidden_auxiliary(&window);
        }
        Ok(())
    }

    fn update(&self, label: &str, patch: &WindowPatch) -> Result<(), String> {
        let window = self.get(label)?;
        let prev_layer = manager()
            .info_by_label(label)
            .map(|info| info.layer)
            .unwrap_or_else(|| "normal".to_owned());
        let next_layer = patch.layer.as_deref().unwrap_or(prev_layer.as_str());
        let master_enabled = crate::desktop_widgets::is_desktop_layer_enabled();
        let should_be_visible =
            effective_desktop_window_visible(next_layer, patch.effective_visible, master_enabled);
        if let Some(title) = &patch.title {
            window.set_title(title).map_err(|error| error.to_string())?;
        }
        let resolved_pos = if patch.anchor.is_some() || patch.display_id.is_some() {
            let anchor = patch.anchor.as_ref().and_then(|opt| opt.as_deref());
            let display_id = patch.display_id.as_ref().and_then(|opt| opt.as_deref());
            resolve_position(&self.app, patch.position, anchor, display_id, patch.effective_size)
        } else {
            patch.position
        };
        #[cfg(windows)]
        if resolved_pos.is_some() || patch.size.is_some() {
            let (p, s) = (screen::window_position(&window)?, screen::window_size(&window)?);
            let current_phys = PhysicalBounds { x: p.x, y: p.y, width: s.width, height: s.height };
            let scale = screen::window_scale(&window).unwrap_or(1.0);
            if let Some(bounds) = plan_window_bounds_update(&display_space(&self.app), current_phys, scale, resolved_pos, patch.size, patch.effective_size) {
                apply_physical_bounds(&window, bounds)?;
            }
        }
        #[cfg(not(windows))]
        {
            if let Some((width, height)) = patch.size {
                window
                    .set_size(Size::Logical(LogicalSize::new(width, height)))
                    .map_err(|error| error.to_string())?;
            }
            if let Some((x, y)) = resolved_pos {
                window
                    .set_position(Position::Logical(LogicalPosition::new(x, y)))
                    .map_err(|error| error.to_string())?;
            }
        }
        if let Some(protected) = patch.content_protected {
            window.set_content_protected(protected).map_err(|error| error.to_string())?;
        }
        if let Some(opacity) = patch.opacity {
            apply_opacity(&window, opacity);
        }
        if patch.frameless.is_some() || patch.opacity.is_some() {
            emit_chrome(&self.app, label, patch.effective_frameless, patch.effective_opacity);
        }
        if let Some(layer) = &patch.layer {
            let desktop = layer == "desktop";
            if desktop {
                let _ = window.set_always_on_top(false);
            }
            apply_desktop_layer(&window, desktop, patch.effective_click_through)?;
        }
        if next_layer != "desktop"
            && (patch.above_fullscreen.is_some()
                || patch.non_activating.is_some()
                || patch.always_on_top.is_some()
                || patch.focusable.is_some())
        {
            apply_native_overlay(
                &window,
                patch.effective_non_activating,
                patch.effective_above_fullscreen,
                patch.effective_always_on_top,
                patch.effective_focusable,
            )?;
        }
        if let Some(resizable) = patch.resizable {
            window.set_resizable(resizable).map_err(|error| error.to_string())?;
        }
        if patch.layer.is_some() {
            match plan_layer_change_visibility(&prev_layer, next_layer, patch.effective_visible, master_enabled) {
                LayerVisibilityAction::Hide => {
                    hit_test::remove_target(label);
                    hide_window(&window)?;
                    crate::webview_memory::hidden_auxiliary(&window);
                }
                LayerVisibilityAction::Show => {
                    let activate = !patch.effective_non_activating && patch.effective_focusable;
                    show_window(&window, activate)?;
                    crate::webview_memory::showing(&window);
                    if !patch.effective_click_through && !patch.effective_interactive_rects.is_empty() {
                        hit_test::sync_target(&self.app, label, patch.effective_interactive_rects.clone());
                    }
                }
                LayerVisibilityAction::NoChange => {
                    if next_layer == "desktop" && should_be_visible {
                        show_desktop_window(&window)?;
                    }
                }
            }
        }
        if patch.click_through.is_some() || patch.interactive_rects.is_some() {
            if should_be_visible && !patch.effective_click_through && !patch.effective_interactive_rects.is_empty() {
                hit_test::sync_target(&self.app, label, patch.effective_interactive_rects.clone());
            } else {
                hit_test::remove_target(label);
                window
                    .set_ignore_cursor_events(patch.effective_click_through)
                    .map_err(|error| error.to_string())?;
            }
        }
        Ok(())
    }

    fn show(&self, label: &str, activate: bool) -> Result<(), String> {
        let info = manager().info_by_label(label);
        let layer = info.as_ref().map(|item| item.layer.as_str()).unwrap_or("normal");
        if !should_allow_driver_show(layer, crate::desktop_widgets::is_desktop_layer_enabled()) {
            return Ok(());
        }
        let is_desktop = layer == "desktop";
        let window = self.get(label)?;
        crate::webview_memory::showing(&window);
        if let Some(info) = info {
            if !info.click_through && !info.interactive_rects.is_empty() {
                hit_test::sync_target(&self.app, label, info.interactive_rects);
            }
        }
        if is_desktop {
            show_desktop_window(&window)
        } else {
            show_window(&window, activate)
        }
    }

    fn hide(&self, label: &str) -> Result<(), String> {
        hit_test::remove_target(label);
        let window = self.get(label)?;
        hide_window(&window)?;
        crate::webview_memory::hidden_auxiliary(&window);
        Ok(())
    }

    fn focus(&self, label: &str) -> Result<(), String> {
        let layer = manager()
            .info_by_label(label)
            .map(|item| item.layer)
            .unwrap_or_else(|| "normal".to_owned());
        if !should_allow_driver_focus(&layer, crate::desktop_widgets::is_desktop_layer_enabled()) {
            return Ok(());
        }
        let window = self.get(label)?;
        crate::webview_memory::showing(&window);
        #[cfg(target_os = "macos")]
        {
            let target = window.clone();
            window
                .run_on_main_thread(move || {
                    if !crate::macos::island_panel::make_panel_key(target.app_handle(), target.label()) {
                        let _ = target.set_focus();
                    }
                })
                .map_err(|error| error.to_string())
        }
        #[cfg(not(target_os = "macos"))]
        window.set_focus().map_err(|error| error.to_string())
    }

    fn close(&self, label: &str) {
        hit_test::remove_target(label);
        crate::webview_memory::forget(label);
        if let Some(window) = self.app.get_webview_window(label) {
            let _ = apply_desktop_layer(&window, false, false);
            #[cfg(target_os = "macos")]
            {
                let app = self.app.clone();
                let owned_label = label.to_owned();
                let target = window.clone();
                let _ = window.run_on_main_thread(move || {
                    crate::macos::island_panel::forget_panel(&app, &owned_label);
                    let _ = target.destroy();
                });
            }
            #[cfg(not(target_os = "macos"))]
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
                #[cfg(target_os = "macos")]
                let (x, y) = {
                    let factor = scale();
                    (f64::from(position.x) / factor, f64::from(position.y) / factor)
                };
                #[cfg(not(target_os = "macos"))]
                let (x, y) = display_space(tracked.app_handle())
                    .physical_to_logical(f64::from(position.x), f64::from(position.y));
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
                hit_test::remove_target(&label);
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
