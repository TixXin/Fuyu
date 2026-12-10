pub(crate) mod activities;
mod activity_parse;
mod activity_store;
mod ask;
mod ask_store;
mod background;
mod bridge;
mod clipboard_change;
mod config;
#[cfg(debug_assertions)]
mod dev_island;
#[cfg(debug_assertions)]
mod lab;
mod notify;
mod plugin_tools;
mod routes;
mod server;
pub(crate) mod settings;
mod switches;
#[cfg(test)]
mod activity_tests;
#[cfg(test)]
mod ask_tests;
#[cfg(test)]
mod plugin_tools_tests;
#[cfg(test)]
mod tests;

use std::{
    path::PathBuf,
    sync::{Mutex, MutexGuard, OnceLock, PoisonError},
};
use tauri::{AppHandle, Manager};

pub use bridge::BridgeResponse;
use config::{load_config, save_config, LocalApiConfig, CONFIG_FILE_NAME};

static SERVICE: OnceLock<LocalApiService> = OnceLock::new();

struct LocalApiService {
    app: AppHandle,
    path: PathBuf,
    config: Mutex<LocalApiConfig>,
}

#[derive(Debug, Clone, Copy, Default)]
struct Allowed {
    write: bool,
    notify: bool,
    activities: bool,
}

impl Allowed {
    fn store(self, config: &mut LocalApiConfig) {
        config.allow_write = self.write;
        config.allow_notify = self.notify;
        config.allow_activities = self.activities;
    }
}

struct LocalApiStatus {
    pub url: String,
    pub token: String,
    pub config_path: String,
}

pub fn init(app: &AppHandle) -> Result<(), String> {
    let path = crate::home_dir::fuyu_home(app.path())
        .map_err(|error| format!("Failed to resolve app data directory: {error}"))?
        .join(CONFIG_FILE_NAME);
    if let Ok(app_data) = app.path().app_data_dir() {
        if path.parent() != Some(app_data.as_path()) {
            config::set_mirror(app_data.join(CONFIG_FILE_NAME));
        }
    }
    let (mut config, mut changed) = load_config(&path)?;
    let own_port = crate::dev_lane::port(config.port, config::PREFERRED_PORT);
    if own_port != config.port {
        config.port = own_port;
        changed = true;
    }
    if changed || config::has_mirror() {
        save_config(&path, &config)?;
    }
    #[cfg(debug_assertions)]
    if let Some(home) = path.parent() {
        if let Err(error) = lab::start(app.clone(), home) {
            eprintln!("{error}");
        }
    }
    let _ = SERVICE.set(LocalApiService {
        app: app.clone(),
        path,
        config: Mutex::new(config),
    });
    background::init();
    Ok(())
}

fn service() -> Result<&'static LocalApiService, String> {
    SERVICE
        .get()
        .ok_or_else(|| "The local API is not initialized.".to_string())
}

fn config(service: &LocalApiService) -> MutexGuard<'_, LocalApiConfig> {
    service.config.lock().unwrap_or_else(PoisonError::into_inner)
}

fn current_config() -> LocalApiConfig {
    SERVICE.get().map(|service| config(service).clone()).unwrap_or_default()
}

fn start(allowed: Allowed) -> Result<LocalApiStatus, String> {
    let service = service()?;
    {
        let mut config = config(service);
        let port = server::start(service.app.clone(), config.port)?;
        config.enabled = true;
        allowed.store(&mut config);
        config.port = port;
        save_config(&service.path, &config)?;
    }
    status()
}

fn stop() -> Result<(), String> {
    let service = service()?;
    server::stop();
    crate::agent_status::clear_external_owner(server::LOCAL_API_OWNER);
    notify::clear();
    activities::clear();
    ask::clear();
    let mut config = config(service);
    config.enabled = false;
    save_config(&service.path, &config)
}

fn set_allowed(allowed: Allowed) -> Result<(), String> {
    let service = service()?;
    let mut config = config(service);
    let dropped = config.allow_activities && !allowed.activities;
    allowed.store(&mut config);
    if dropped {
        activities::clear();
    }
    save_config(&service.path, &config)
}

fn reset_token() -> Result<LocalApiStatus, String> {
    let service = service()?;
    {
        let mut config = config(service);
        config.token = config::generate_token()?;
        save_config(&service.path, &config)?;
    }
    status()
}

fn status() -> Result<LocalApiStatus, String> {
    let service = service()?;
    let config = config(service).clone();
    Ok(LocalApiStatus {
        url: format!("http://127.0.0.1:{}/v1", server::running_port().unwrap_or(config.port)),
        token: config.token,
        config_path: service.path.display().to_string(),
    })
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
    if declined {
        ask::decline(id)
    } else {
        ask::dismiss(id)
    }
}

#[tauri::command]
pub async fn get_local_api_plugin_tools() -> Result<serde_json::Value, String> {
    tauri::async_runtime::spawn_blocking(plugin_tools::for_settings).await.map_err(|error| error.to_string())?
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
