#[cfg(debug_assertions)]
mod dev_island;
mod host;
#[cfg(debug_assertions)]
mod lab;
pub(crate) mod settings;
#[cfg(all(test, debug_assertions))]
mod tests;

use std::sync::Arc;

use fuyu_kernel::{
    local_api::{activities, ask, bridge, commands, plugin_tools, BridgeResponse, LocalApiSetup, CONFIG_FILE_NAME},
    runtime::DefaultHooks,
};
use tauri::{AppHandle, Manager};

use crate::user_error::UserError;

pub fn init(app: &AppHandle) -> Result<(), String> {
    let home = crate::home_dir::fuyu_home(app.path())
        .map_err(|error| format!("Failed to resolve app data directory: {error}"))?;
    let mirror = app
        .path()
        .app_data_dir()
        .ok()
        .filter(|app_data| *app_data != home)
        .map(|app_data| app_data.join(CONFIG_FILE_NAME));
    fuyu_kernel::local_api::init(LocalApiSetup {
        path: home.join(CONFIG_FILE_NAME),
        mirror,
        version: app.package_info().version.to_string(),
        env: crate::todos::shell_env(Arc::new(DefaultHooks)),
        host: Arc::new(host::ShellHost(app.clone())),
    })?;
    #[cfg(debug_assertions)]
    if let Err(error) = lab::start(app.clone(), &home) {
        eprintln!("{error}");
    }
    Ok(())
}

#[tauri::command]
pub fn answer_local_api_request(id: u64, response: BridgeResponse) {
    bridge::complete(id, response);
}

#[tauri::command]
pub fn get_local_api_activities() -> serde_json::Value {
    activities::island_list()
}

#[tauri::command]
pub fn press_local_api_activity(sender: String, id: String, button: String) -> Result<(), String> {
    activities::press(&sender, &id, &button)
}

#[tauri::command]
pub fn get_local_api_asks() -> serde_json::Value {
    ask::island_list()
}

#[tauri::command]
pub fn answer_local_api_ask(id: u64, option: Option<String>, text: Option<String>) -> Result<(), String> {
    ask::answer(id, option.as_deref(), text.as_deref())
}

#[tauri::command]
pub fn close_local_api_ask(id: u64, declined: bool) -> Result<(), String> {
    commands::close_ask(id, declined)
}

#[tauri::command]
pub async fn get_local_api_plugin_tools() -> Result<serde_json::Value, String> {
    tauri::async_runtime::spawn_blocking(plugin_tools::for_settings).await.map_err(|error| error.to_string())?
}

#[plugin_base::host_service("localApi.forgetPluginTools")]
fn host_forget_plugin_tools(plugin_id: String) -> Result<bool, UserError> {
    plugin_tools::forget_plugin(plugin_id.trim())
}

macro_rules! tauri_commands {
    ($next:ident [$($done:tt)*] $($rest:tt)*) => {
        $next!([$($done)*
            crate::local_api::answer_local_api_request,
            crate::local_api::get_local_api_activities,
            crate::local_api::press_local_api_activity,
            crate::local_api::get_local_api_asks,
            crate::local_api::answer_local_api_ask,
            crate::local_api::close_local_api_ask,
            crate::local_api::get_local_api_plugin_tools,
            crate::local_api::settings::get_local_api_info,
            crate::local_api::settings::reset_local_api_token,
            crate::local_api::settings::copy_local_api_token,
        ] $($rest)*)
    };
}
pub(crate) use tauri_commands;
