#[cfg(windows)]
mod imp {
    use tauri::{AppHandle, Manager, WebviewWindow};

    use super::super::reattach::{select_reattach_targets, CanvasPatrolState, PluginDesktopPatrolState};

    pub(crate) fn attach_canvas(window: &WebviewWindow) -> Result<(), String> {
        if let Ok(hwnd) = window.hwnd() {
            let _ = crate::win32::desktop_layer::attach_to_desktop(hwnd);
            let _ = crate::win32::desktop_layer::set_click_through(hwnd, true);
            crate::win32::window::show_without_activating(hwnd);
            let _ = crate::win32::desktop_layer::send_to_bottom(hwnd);
        }
        Ok(())
    }

    pub(crate) fn keep_canvas_bottom(window: &WebviewWindow) {
        if let Ok(hwnd) = window.hwnd() {
            let _ = crate::win32::desktop_layer::attach_to_desktop(hwnd);
            if !crate::win32::window::is_visible(hwnd) || crate::win32::window::is_minimized(hwnd) {
                crate::win32::window::show_without_activating(hwnd);
            }
            let _ = crate::win32::desktop_layer::send_to_bottom(hwnd);
        }
    }

    pub(crate) fn detach_canvas(window: &WebviewWindow) {
        if let Ok(hwnd) = window.hwnd() {
            crate::win32::desktop_layer::detach_from_desktop(hwnd);
        }
    }

    pub(crate) fn set_canvas_click_through(window: &WebviewWindow, through: bool) -> bool {
        window
            .hwnd()
            .is_ok_and(|hwnd| crate::win32::desktop_layer::set_click_through(hwnd, through))
    }

    pub(crate) fn canvas_click_through_is(window: &WebviewWindow, through: bool, _cached: bool) -> bool {
        window
            .hwnd()
            .is_ok_and(|hwnd| crate::win32::desktop_layer::is_click_through(hwnd) == through)
    }

    pub(crate) fn is_canvas_occluded(window: &WebviewWindow, own_pid: u32, work: (i32, i32, i32, i32)) -> bool {
        window
            .hwnd()
            .is_ok_and(|hwnd| crate::win32::desktop_layer::is_work_area_occluded(hwnd, own_pid, work))
    }

    pub(crate) fn run_on_window(app: &AppHandle, label: &str, task: impl FnOnce(WebviewWindow) + Send + 'static) {
        let handle = app.clone();
        let label = label.to_string();
        let _ = app.run_on_main_thread(move || {
            if let Some(win) = handle.get_webview_window(&label) {
                task(win);
            }
        });
    }

    pub(crate) fn schedule_resume_canvas(app: &AppHandle, label: &str) {
        run_on_window(app, label, |win| {
            let _ = crate::win32::desktop_layer::resume_window_webview(&win);
        });
    }

    pub(crate) fn schedule_suspend_canvas(app: &AppHandle, label: &str) {
        run_on_window(app, label, |win| {
            let _ = crate::win32::desktop_layer::suspend_window_webview(&win);
        });
    }

    pub(crate) fn run_patrol(handle: &AppHandle, desktop_layer_enabled: bool, canvas_states: &[CanvasPatrolState]) {
        let plugin_states: Vec<PluginDesktopPatrolState> =
            crate::plugin_kernel::plugin_windows::desktop_layer_windows()
                .into_iter()
                .filter_map(|(label, layer_is_desktop, logical_visible)| {
                    let window = handle.get_webview_window(&label)?;
                    let hwnd = window.hwnd().ok()?;
                    let (native_visible, minimized, owner_matches) =
                        crate::win32::desktop_layer::probe_desktop_layer_state(hwnd)?;
                    Some(PluginDesktopPatrolState {
                        label,
                        layer_is_desktop,
                        logical_visible,
                        native_visible,
                        minimized,
                        owner_matches,
                    })
                })
                .collect();
        let actions = select_reattach_targets(desktop_layer_enabled, canvas_states, &plugin_states);
        for label in actions.canvas_reattach {
            run_on_window(handle, &label, |win| keep_canvas_bottom(&win));
        }
        for label in actions.plugin_reattach {
            let app = handle.clone();
            let _ = handle.run_on_main_thread(move || {
                crate::plugin_kernel::plugin_windows::reattach_desktop_window(&app, &label);
            });
        }
    }
}

#[cfg(target_os = "macos")]
mod imp {
    use tauri::{AppHandle, WebviewWindow};

    pub(crate) fn attach_canvas(window: &WebviewWindow) -> Result<(), String> {
        crate::macos::desktop_layer::attach_to_desktop(window)
    }

    pub(crate) fn keep_canvas_bottom(window: &WebviewWindow) {
        let _ = crate::macos::desktop_layer::send_to_bottom(window);
    }

    pub(crate) fn detach_canvas(window: &WebviewWindow) {
        crate::macos::desktop_layer::detach_from_desktop(window);
    }

    pub(crate) fn set_canvas_click_through(window: &WebviewWindow, through: bool) -> bool {
        crate::macos::desktop_layer::set_click_through(window, through)
    }

    pub(crate) fn canvas_click_through_is(_window: &WebviewWindow, through: bool, cached: bool) -> bool {
        cached == through
    }

    pub(crate) fn is_canvas_occluded(_window: &WebviewWindow, own_pid: u32, work: (i32, i32, i32, i32)) -> bool {
        crate::macos::desktop_layer::is_work_area_occluded(own_pid, work)
    }

    pub(crate) fn schedule_resume_canvas(_app: &AppHandle, _label: &str) {}
}

pub(crate) use imp::*;
