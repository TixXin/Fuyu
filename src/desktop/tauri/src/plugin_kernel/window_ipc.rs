use std::{sync::Arc, time::Duration};

use plugin_base::Supervisor;
use serde_json::{json, Value};
use tauri::{ipc::Invoke, WebviewWindow, Wry};

use super::{
    plugin_windows::{InteractiveRect, WINDOW_PREFIX},
    HostConnection,
};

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
    "set_plugin_window_waiting",
];

const MAIN_TOKEN_WINDOWS: &[&str] = &["main", "side-left", "side-right", "settings", "onboarding", "clipboard", "translation"];
const SCREENSHOT_PREFIX: &str = "screenshot-";
const DESKTOP_WINDOW: &str = "desktop";

fn takes_main_token(label: &str) -> bool {
    let screenshot = label
        .strip_prefix(SCREENSHOT_PREFIX)
        .is_some_and(|rest| !rest.is_empty() && rest.bytes().all(|byte| byte.is_ascii_digit()));
    screenshot || MAIN_TOKEN_WINDOWS.contains(&label)
}

fn token_request(label: &str, plugin_window: impl FnOnce(&str) -> Option<(String, String)>) -> Option<Value> {
    if crate::desktop_widgets::geometry::is_desktop_widgets_label(label) {
        return Some(json!({ "window": DESKTOP_WINDOW, "windowId": label }));
    }
    if !is_plugin_window(label) {
        return None;
    }
    plugin_window(label).map(|(plugin, window_id)| json!({ "plugin": plugin, "windowId": window_id }))
}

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

#[tauri::command]
pub(crate) async fn set_plugin_window_waiting(window: WebviewWindow, area: Option<InteractiveRect>) -> Result<(), String> {
    if !is_plugin_window(window.label()) {
        return Err(format!("{} is not a plugin window.", window.label()));
    }
    super::plugin_windows::set_waiting_area(&window, area)
}

fn bound_connection(
    connection: HostConnection,
    request: Option<Value>,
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
    match request.ok_or_else(|| "no plugin runs in it".to_owned()).and_then(issue) {
        Ok(answer) => HostConnection {
            token: answer["token"].as_str().map(str::to_owned).filter(|token| connection.token.as_ref() != Some(token)),
            ..bare
        },
        Err(error) => {
            eprintln!("[plugins-v3] a window got no connection to the plugin host: {error}");
            bare
        }
    }
}

fn issued_for(before: Option<u32>, after: Option<u32>, still_owned: bool, answer: Value) -> Result<Value, String> {
    if before.is_none() || before != after {
        return Err("the plugin host restarted while it issued the token".to_owned());
    }
    if !still_owned {
        return Err("the window no longer belongs to a running plugin".to_owned());
    }
    Ok(answer)
}

pub(super) fn plugin_window(label: &str) -> Option<(String, String)> {
    super::plugin_windows::manager().owner_of(label)
}

pub(super) async fn window_connection(
    label: String,
    connection: HostConnection,
    supervisor: Option<Arc<Supervisor>>,
    plugin_window: impl Fn(&str) -> Option<(String, String)> + Send + 'static,
) -> HostConnection {
    if takes_main_token(&label) {
        let safe_mode = super::tracker().and_then(|tracker| tracker.current());
        return HostConnection { safe_mode, node: super::node_status::current(), ..connection };
    }
    let fallback = HostConnection { enabled: connection.enabled, ..HostConnection::default() };
    tauri::async_runtime::spawn_blocking(move || {
        let ask = || token_request(&label, &plugin_window);
        let generation = connection.generation;
        let request = ask();
        let asked = request.clone();
        bound_connection(connection, request, |params| {
            let supervisor = supervisor.ok_or_else(|| "the plugin host is not running".to_owned())?;
            let answer = supervisor.call(ISSUE_METHOD, params, ISSUE_TIMEOUT).map_err(|error| error.to_string())?;
            issued_for(generation, super::ready_generation(&supervisor), ask() == asked, answer)
        })
    })
    .await
    .unwrap_or(fallback)
}

#[cfg(test)]
#[path = "window_ipc_tests.rs"]
mod tests;
