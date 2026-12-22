pub mod activities;
mod activity_parse;
mod activity_store;
pub mod ask;
mod ask_store;
mod background;
pub mod bridge;
mod clipboard_change;
pub mod commands;
pub mod config;
#[cfg(debug_assertions)]
pub mod dev_island;
mod host;
mod info;
mod notify;
pub mod plugin_tools;
pub mod routes;
mod server;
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
    sync::{Arc, Mutex, MutexGuard, OnceLock, PoisonError},
};

use plugin_base::Supervisor;
use serde_json::{Map, Value};

use crate::{clipboard_history::history::HistoryCore, locale::Locale, runtime::KernelEnv};
pub use bridge::BridgeResponse;
use config::{load_config, save_config, LocalApiConfig};
pub use config::CONFIG_FILE_NAME;
pub use host::LocalApiHost;
pub use info::LocalApiInfo;
use routes::ApiError;

static SERVICE: OnceLock<LocalApiService> = OnceLock::new();

pub struct LocalApiSetup {
    pub path: PathBuf,
    pub mirror: Option<PathBuf>,
    pub version: String,
    pub env: KernelEnv,
    pub host: Arc<dyn LocalApiHost>,
}

struct LocalApiService {
    env: KernelEnv,
    host: Arc<dyn LocalApiHost>,
    version: String,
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

pub fn init(setup: LocalApiSetup) -> Result<(), String> {
    let LocalApiSetup { path, mirror, version, env, host } = setup;
    if let Some(mirror) = mirror {
        config::set_mirror(mirror);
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
    let service = SERVICE.get_or_init(|| LocalApiService {
        env,
        host,
        version,
        path,
        config: Mutex::new(config),
    });
    background::init(&service.env.builtins);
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

fn plugin_host() -> Option<Arc<Supervisor>> {
    SERVICE.get()?.host.plugin_host()
}

fn plugin_config(id: &str) -> Map<String, Value> {
    SERVICE.get().map(|service| service.env.builtins.config(id)).unwrap_or_default()
}

fn locale() -> Locale {
    SERVICE.get().map(|service| service.env.settings.locale()).unwrap_or_default()
}

fn clipboard() -> Result<&'static HistoryCore, ApiError> {
    service().and_then(|service| service.host.clipboard()).map_err(|error| ApiError::new(503, error))
}

fn copy_clipboard_item(id: &str) -> Result<(), String> {
    service()?.host.copy_clipboard_item(id)
}

fn start(allowed: Allowed) -> Result<LocalApiStatus, String> {
    let service = service()?;
    {
        let mut config = config(service);
        let port = server::start(config.port)?;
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
    save_config(&service.path, &config).map(drop)
}

fn set_allowed(allowed: Allowed) -> Result<(), String> {
    let service = service()?;
    let mut config = config(service);
    let dropped = config.allow_activities && !allowed.activities;
    allowed.store(&mut config);
    if dropped {
        activities::clear();
    }
    save_config(&service.path, &config).map(drop)
}

pub fn reset_token() -> Result<LocalApiInfo, String> {
    let service = service()?;
    let outdated_copy = {
        let mut config = config(service);
        let renewed = LocalApiConfig { token: config::generate_token()?, ..config.clone() };
        let outdated_copy = save_config(&service.path, &renewed)?;
        *config = renewed;
        outdated_copy
    };
    Ok(info()?.with_outdated_copy(outdated_copy))
}

pub fn info() -> Result<LocalApiInfo, String> {
    status().map(info::of)
}

pub fn token_to_copy() -> Result<String, String> {
    let token = status()?.token;
    if token.is_empty() {
        return Err("The local API has no access token yet.".into());
    }
    Ok(token)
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
