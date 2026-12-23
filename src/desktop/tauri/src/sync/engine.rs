use std::{
    path::{Path, PathBuf},
    sync::{Arc, OnceLock},
    time::Duration,
};
use serde_json::Value;
use tauri::{AppHandle, Emitter};

use fuyu_kernel::{
    events::{EventSink, Target},
    sync::{
        engine::{SyncService, SyncServiceConfig},
        lan::{host::Host, runtime::Wake},
        platform::SyncPlatform,
    },
};

use crate::{
    plugin_kernel::{
        builtins::{self, Background},
        secrets::SystemVault,
    },
    user_error::UserError,
};

use super::{
    categories::{
        clip_favorites::ClipFavorites, links::Links, plugin_secrets::PluginSecrets, settings,
        snippets::Snippets, todos::Todos, Category,
    },
    config::{self, SyncCategory, SyncConfig, WebdavConfig},
    crypto::{self, DataKey},
    status::SyncStatus,
    webdav,
};

pub(crate) const PLUGIN_ID: &str = "sync";
const WORKER_BACKGROUND: &str = "worker";

static SERVICE: OnceLock<Arc<SyncService>> = OnceLock::new();

struct SyncBackground(Arc<SyncService>);

impl Background for SyncBackground {
    fn start(&self) -> Result<(), String> {
        self.0.enable_worker();
        Ok(())
    }

    fn stop(&self) {
        self.0.disable_worker();
    }

    fn running(&self) -> bool {
        self.0.worker_running()
    }
}

struct AppSyncEvents(AppHandle);

impl EventSink for AppSyncEvents {
    fn send(&self, _target: Target, name: &str, payload: Value) {
        let _ = self.0.emit(name, payload);
    }
}

struct ShellSyncPlatform {
    app: AppHandle,
}

impl SyncPlatform for ShellSyncPlatform {
    fn build_categories(
        &self,
        home: &Path,
        data_home: &Path,
        device_id: &str,
        config: &SyncConfig,
    ) -> Vec<Box<dyn Category>> {
        let state_dir = home.join(super::base::DIR_NAME);
        let groups = &config.optional_groups;
        let app = self.app.clone();
        vec![
            Box::new(Todos::new(Box::new(crate::todos::service_for_sync), device_id)),
            Box::new(Snippets::new(Box::new(crate::clipboard_history::history_for_sync), device_id)),
            Box::new(Links::new(Box::new(move || crate::clipboard_history::links_for_sync(&app)), device_id)),
            Box::new(settings::Settings::new(
                self.app.clone(),
                settings::Part::Settings,
                device_id,
                groups,
            )),
            Box::new(settings::Settings::new(
                self.app.clone(),
                settings::Part::Presets,
                device_id,
                groups,
            )),
            Box::new(ClipFavorites::new(Box::new(crate::clipboard_history::history_for_sync), device_id)),
            Box::new(PluginSecrets::new(data_home, &state_dir, Box::new(SystemVault))),
        ]
    }

    fn create_backup(&self, data_home: &Path, app_version: &str) -> Result<(), String> {
        crate::system::update_backup::create_before_sync(data_home, app_version)
    }

    fn wait_until_decided(&self, timeout: Duration) {
        crate::todos::wait_until_decided(timeout);
    }

    fn connect_webdav(
        &self,
        url: &str,
        username: &str,
        password: &str,
    ) -> Result<webdav::WebdavBackend, UserError> {
        webdav::connect(url, username, password)
    }

    fn read_webdav_password(&self) -> Result<Option<String>, UserError> {
        webdav::secret::read_password()
    }

    fn save_webdav_password(&self, secret: &str) -> Result<(), UserError> {
        webdav::secret::save_password(secret)
    }

    fn delete_webdav_password(&self) -> Result<(), UserError> {
        webdav::secret::delete_password()
    }

    fn has_webdav_password(&self) -> bool {
        webdav::secret::has_password()
    }

    fn read_data_key(&self) -> Result<Option<DataKey>, UserError> {
        crypto::keychain::read_data_key()
    }

    fn save_data_key(&self, key: &DataKey) -> Result<(), UserError> {
        crypto::keychain::save_data_key(key)
    }

    fn delete_data_key(&self) -> Result<(), UserError> {
        crypto::keychain::delete_data_key()
    }

    fn has_data_key(&self) -> bool {
        crypto::keychain::has_data_key()
    }

    fn copy_recovery_key(&self, key: &DataKey) -> Result<(), UserError> {
        crypto::keychain::copy_recovery_key(key)
    }

    fn save_recovery_key_file(&self, key: &DataKey) -> Result<String, UserError> {
        crypto::keychain::save_recovery_key_file(key)
    }

    fn start_lan(
        &self,
        home: &Path,
        device_id: &str,
        name: &str,
        wake: Wake,
    ) -> Result<Arc<Host>, UserError> {
        super::lan::runtime::start(home, device_id, name, wake)
    }

    fn stop_lan(&self) {
        super::lan::runtime::stop();
    }
}

pub(crate) fn start(app: &AppHandle, home: PathBuf, data_home: PathBuf) {
    if SERVICE.get().is_some() {
        return;
    }
    let config = SyncServiceConfig {
        home,
        data_home,
        app_version: app.package_info().version.to_string(),
        device_id: None,
    };
    let service = SyncService::new(
        config,
        Arc::new(AppSyncEvents(app.clone())),
        Arc::new(ShellSyncPlatform { app: app.clone() }),
    );
    if SERVICE.set(Arc::clone(&service)).is_err() {
        return;
    }
    if let Err(error) = builtins::register(PLUGIN_ID, WORKER_BACKGROUND, Arc::new(SyncBackground(service))) {
        eprintln!("[plugins-v3] {error}");
    }
}

pub(super) fn instance() -> Result<&'static Arc<SyncService>, UserError> {
    SERVICE
        .get()
        .ok_or_else(|| UserError::new("sync.notStarted", "Sync is not started."))
}

pub(crate) fn notify_local_change() {
    if let Some(service) = SERVICE.get() {
        service.notify_local_change();
    }
}

pub(crate) fn status() -> Result<SyncStatus, UserError> {
    Ok(instance()?.status())
}

pub(crate) fn configure(
    folder: Option<String>,
    categories: Vec<SyncCategory>,
    optional_groups: Vec<String>,
) -> Result<SyncStatus, UserError> {
    instance()?.configure(folder, categories, optional_groups)
}

pub(crate) fn configure_lan(
    categories: Vec<SyncCategory>,
    optional_groups: Vec<String>,
) -> Result<SyncStatus, UserError> {
    instance()?.configure_lan(categories, optional_groups)
}

pub(crate) fn lan_home() -> Result<PathBuf, UserError> {
    Ok(instance()?.lan_home())
}

pub(super) fn resolve_webdav_password_for_saved(
    saved: Option<&WebdavConfig>,
    target_url: &reqwest::Url,
    username: &str,
    provided: Option<&str>,
) -> Result<String, UserError> {
    fuyu_kernel::sync::engine::resolve_webdav_password_for_saved(
        saved,
        target_url,
        username,
        provided,
        webdav::secret::read_password,
    )
}

pub(crate) fn configure_webdav(
    url: String,
    username: String,
    password: Option<String>,
    categories: Vec<SyncCategory>,
    optional_groups: Vec<String>,
) -> Result<SyncStatus, UserError> {
    instance()?.configure_webdav(url, username, password, categories, optional_groups)
}

pub(crate) async fn test_webdav(
    url: String,
    username: String,
    password: Option<String>,
) -> Result<(), UserError> {
    let parsed_url = webdav::normalize_webdav_url(&url)?;
    let trimmed_user = username.trim().to_string();
    if trimmed_user.is_empty() {
        return Err(UserError::new(
            "sync.webdavNeedUsername",
            "Enter the WebDAV username.",
        ));
    }
    let parsed_for_blocking = parsed_url.clone();
    let user_for_blocking = trimmed_user.clone();
    let resolved_password = tauri::async_runtime::spawn_blocking(move || {
        let saved_webdav = SERVICE
            .get()
            .and_then(|service| config::load(service.home_dir()).ok())
            .and_then(|config| config.webdav);
        resolve_webdav_password_for_saved(
            saved_webdav.as_ref(),
            &parsed_for_blocking,
            &user_for_blocking,
            password.as_deref(),
        )
    })
    .await
    .map_err(|error| {
        UserError::new("internal", "Something went wrong inside the island.").detail(error)
    })??;
    let backend = webdav::connect(parsed_url.as_str(), &trimmed_user, &resolved_password)?;
    backend.test_connection().await
}

pub(crate) fn stop(forget_webdav: bool) -> Result<SyncStatus, UserError> {
    instance()?.stop(forget_webdav)
}

pub(crate) fn sync_now() -> Result<(), UserError> {
    instance()?.sync_now();
    Ok(())
}

pub(crate) fn confirm() -> Result<(), UserError> {
    instance()?.confirm();
    Ok(())
}
