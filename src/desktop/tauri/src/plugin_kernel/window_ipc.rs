use tauri::{ipc::Invoke, WebviewWindow, Wry};

use super::plugin_windows::WINDOW_PREFIX;

pub(crate) const PLUGIN_WINDOW_COMMANDS: &[&str] = &[
    "close_plugin_window",
    "copy_message_text",
    "get_builtin_plugins",
    "get_platform_support",
    "get_plugin_host_connection",
    "get_windows_accent_color",
    "open_settings_window",
    "read_custom_font_file",
    "report_frontend_error",
];

pub(crate) fn is_plugin_window(label: &str) -> bool {
    label.starts_with(WINDOW_PREFIX)
}

pub(crate) fn allows(label: &str, command: &str) -> bool {
    !is_plugin_window(label) || PLUGIN_WINDOW_COMMANDS.contains(&command)
}

pub(crate) fn guard<F>(handler: F) -> impl Fn(Invoke<Wry>) -> bool + Send + Sync + 'static
where
    F: Fn(Invoke<Wry>) -> bool + Send + Sync + 'static,
{
    move |invoke: Invoke<Wry>| {
        let webview = invoke.message.webview_ref();
        let command = invoke.message.command();
        if allows(webview.label(), command) && allows(webview.window_ref().label(), command) {
            return handler(invoke);
        }
        let message = format!("Plugin windows cannot call {command}.");
        invoke.resolver.reject(message);
        true
    }
}

#[tauri::command]
pub(crate) async fn close_plugin_window(window: WebviewWindow) -> Result<(), String> {
    if !is_plugin_window(window.label()) {
        return Err(format!("{} is not a plugin window.", window.label()));
    }
    window.close().map_err(|error| error.to_string())
}

#[cfg(test)]
#[path = "window_ipc_tests.rs"]
mod tests;
