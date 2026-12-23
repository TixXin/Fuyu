use serde_json::{json, Value};
use tauri::WebviewWindow;

#[cfg_attr(not(any(target_os = "macos", test)), allow(dead_code))]
pub(super) fn pointer_payload(plugin_id: &str, window_id: &str, label: &str, inside: bool) -> Value {
    json!({ "pluginId": plugin_id, "windowId": window_id, "label": label, "type": "pointer", "inside": inside })
}

pub(in crate::plugin_kernel) fn focused_payload(plugin_id: &str, window_id: &str, label: &str, focused: bool) -> Value {
    json!({ "pluginId": plugin_id, "windowId": window_id, "label": label, "type": "focused", "focused": focused })
}

pub(in crate::plugin_kernel) fn repeat_state(window: &WebviewWindow, plugin_id: String, window_id: String, label: String) {
    let target = window.clone();
    let _ = window.run_on_main_thread(move || {
        let Ok(focused) = target.is_focused() else {
            return;
        };
        super::manager().on_focused(&plugin_id, &window_id, &label, focused);
        super::dispatch_window_event(focused_payload(&plugin_id, &window_id, &label, focused));
        #[cfg(target_os = "macos")]
        crate::macos::island_panel::repeat_pointer(&target);
    });
}

#[cfg(target_os = "macos")]
pub(in crate::plugin_kernel) fn watch(window: &WebviewWindow, plugin_id: String, window_id: String, label: String) {
    let target = window.clone();
    let _ = window.run_on_main_thread(move || {
        let name = label.clone();
        let watched = crate::macos::island_panel::watch_pointer(&target, move |inside| {
            super::dispatch_window_event(pointer_payload(&plugin_id, &window_id, &label, inside));
        });
        if let Err(error) = watched {
            log_failure(&target, &name, &error);
        }
    });
}

#[cfg(target_os = "macos")]
fn log_failure(window: &WebviewWindow, label: &str, error: &str) {
    use crate::home_dir::panic_log::{append_capped, now_text};
    use tauri::Manager;
    if let Ok(home) = crate::home_dir::fuyu_home(window.app_handle().path()) {
        let line = format!("{} v{} the pointer over {label} is not reported: {error}\n", now_text(), env!("CARGO_PKG_VERSION"));
        append_capped(&home.join(fuyu_kernel::home_dir::PLUGIN_HOST_LOG), &line);
    }
}

#[cfg(not(target_os = "macos"))]
pub(in crate::plugin_kernel) fn watch(_window: &WebviewWindow, _plugin_id: String, _window_id: String, _label: String) {}

#[cfg(target_os = "macos")]
pub(in crate::plugin_kernel) fn recheck(window: &WebviewWindow) {
    let target = window.clone();
    let _ = window.run_on_main_thread(move || crate::macos::island_panel::recheck_pointer(&target));
}

#[cfg(not(target_os = "macos"))]
pub(in crate::plugin_kernel) fn recheck(_window: &WebviewWindow) {}
