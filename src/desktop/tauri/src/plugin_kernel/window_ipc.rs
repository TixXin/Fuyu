use std::time::Duration;

use serde_json::{json, Value};
use tauri::{ipc::Invoke, WebviewWindow, Wry};

use super::{plugin_windows::WINDOW_PREFIX, HostConnection};

const ISSUE_METHOD: &str = "window.issue";
const ISSUE_TIMEOUT: Duration = Duration::from_secs(3);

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

pub(super) fn bound_connection(
    connection: HostConnection,
    owner: Option<(String, String)>,
    issue: impl FnOnce(Value) -> Result<Value, String>,
) -> HostConnection {
    let bare = HostConnection {
        enabled: connection.enabled,
        port: connection.port,
        generation: connection.generation,
        ..HostConnection::default()
    };
    if connection.token.is_none() {
        return bare;
    }
    let issued = owner
        .ok_or_else(|| "it does not belong to a plugin".to_owned())
        .and_then(|(plugin, window_id)| issue(json!({ "plugin": plugin, "windowId": window_id })));
    match issued {
        Ok(answer) => HostConnection {
            token: answer["token"].as_str().map(str::to_owned).filter(|token| connection.token.as_ref() != Some(token)),
            ..bare
        },
        Err(error) => {
            eprintln!("[plugins-v3] a plugin window got no connection to the plugin host: {error}");
            bare
        }
    }
}

pub(super) async fn own_connection(label: String, connection: HostConnection) -> HostConnection {
    let fallback = HostConnection { enabled: connection.enabled, ..HostConnection::default() };
    tauri::async_runtime::spawn_blocking(move || {
        let owner = super::plugin_windows::manager().info_by_label(&label).map(|info| (info.plugin_id, info.window_id));
        bound_connection(connection, owner, |params| {
            let supervisor = super::supervisor().ok_or_else(|| "the plugin host is not running".to_owned())?;
            supervisor.call(ISSUE_METHOD, params, ISSUE_TIMEOUT).map_err(|error| error.to_string())
        })
    })
    .await
    .unwrap_or(fallback)
}

#[cfg(test)]
#[path = "window_ipc_tests.rs"]
mod tests;
