use std::{
    path::{Path, PathBuf},
    sync::{
        atomic::{AtomicBool, Ordering},
        Arc, Condvar, Mutex, MutexGuard, PoisonError,
    },
};

use fuyu_base::user_error::UserError;

use crate::{
    events::{EventSink, Target},
    system::update_backup::store::restored_marker,
};

use super::{
    backend::Backend,
    backend_folder::FolderBackend,
    base,
    categories::Category,
    clock,
    config::{self, SyncBackendKind, SyncCategory, SyncConfig, WebdavConfig},
    crypto::DataKey,
    device,
    lan::{host::Host, peers, store::LanBackend},
    layout::DeviceInfo,
    platform::SyncPlatform,
    round::{Clockwork, Options, Round, RoundResult},
    status::{ConfirmReason, EncryptionState, SyncPhase, SyncStatus},
    stored_file::LoadError,
    target::{self, FolderIds},
    webdav,
    worker::WorkerState,
    Hlc,
};

pub use super::worker::{start_worker, Wake};

pub const STATUS_EVENT: &str = "sync-status-changed";

pub struct SyncServiceConfig {
    pub home: PathBuf,
    pub data_home: PathBuf,
    pub app_version: String,
    pub device_id: Option<String>,
}

pub struct SyncService {
    pub(super) home: PathBuf,
    data_home: PathBuf,
    app_version: String,
    device_id_override: Option<String>,
    events: Arc<dyn EventSink>,
    pub(super) platform: Arc<dyn SyncPlatform>,
    pub(super) worker: Mutex<WorkerState>,
    pub(super) worker_active: AtomicBool,
    pub(super) worker_bell: Condvar,
    pub(super) lan_gate: Mutex<()>,
    status: Mutex<SyncStatus>,
    credentials_checked: AtomicBool,
    credentials_refresh: Mutex<()>,
    options: Mutex<Options>,
    run: Mutex<()>,
}

pub(super) fn guard<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

struct GlobalClock;

impl Clockwork for GlobalClock {
    fn tick(&mut self) -> Hlc {
        clock::with(|clock, wall| clock.tick(wall))
    }

    fn observe(&mut self, seen: &Hlc) {
        clock::observe(std::iter::once(seen));
    }

    fn now_ms(&self) -> u64 {
        clock::wall_ms()
    }
}

pub fn device_name() -> String {
    #[cfg(target_os = "macos")]
    if let Ok(output) = std::process::Command::new("scutil")
        .args(["--get", "ComputerName"])
        .output()
    {
        let name = String::from_utf8_lossy(&output.stdout).trim().to_string();
        if output.status.success() && !name.is_empty() {
            return name;
        }
    }
    std::env::var("COMPUTERNAME")
        .or_else(|_| std::env::var("HOSTNAME"))
        .unwrap_or_default()
}

pub fn resolve_webdav_password_for_saved(
    saved: Option<&WebdavConfig>,
    target_url: &reqwest::Url,
    username: &str,
    provided: Option<&str>,
    read_stored: impl FnOnce() -> Result<Option<String>, UserError>,
) -> Result<String, UserError> {
    if let Some(secret) = provided.map(str::trim).filter(|secret| !secret.is_empty()) {
        return Ok(secret.to_string());
    }
    let matches_saved = saved.is_some_and(|existing| {
        webdav::normalize_webdav_url(&existing.url).ok().as_ref() == Some(target_url)
            && existing.username == username
    });
    if matches_saved {
        if let Some(stored) = read_stored()? {
            return Ok(stored);
        }
    }
    Err(UserError::new(
        "sync.webdavNeedPassword",
        "Enter the WebDAV app password.",
    ))
}

pub fn confirm_options(reason: Option<ConfirmReason>) -> Options {
    match reason {
        Some(ConfirmReason::EncryptionRemoved) => Options { allow_plain: true, allow_reset: true, ..Options::default() },
        _ => Options { allow_deletions: true, allow_reset: true, ..Options::default() },
    }
}

fn folder_missing_error(result: &RoundResult, folder: &str) -> Option<UserError> {
    let RoundResult::FolderMissing(message) = result else {
        return None;
    };
    Some(UserError::new("sync.folderMissing", message.clone()).arg("path", folder.to_string()))
}

impl SyncService {
    pub fn new(
        service_config: SyncServiceConfig,
        events: Arc<dyn EventSink>,
        platform: Arc<dyn SyncPlatform>,
    ) -> Arc<Self> {
        let (loaded, problem) = match config::load(&service_config.home) {
            Ok(loaded) => (loaded, None),
            Err(error) => (SyncConfig::default(), Some(error)),
        };
        let initial_device = service_config
            .device_id
            .clone()
            .or_else(|| device::id().ok());
        let active = loaded.active_backend() != SyncBackendKind::Off || matches!(problem, Some(LoadError::Unreadable(_)));
        let mut status = SyncStatus::new(&loaded, initial_device, false, false);
        if let Some(problem) = problem {
            status.fail(config::load_failed(problem));
        }
        Arc::new(Self {
            home: service_config.home,
            data_home: service_config.data_home,
            app_version: service_config.app_version,
            device_id_override: service_config.device_id,
            events,
            platform,
            worker: Mutex::new(WorkerState { desired: active, ..WorkerState::default() }),
            worker_active: AtomicBool::new(false),
            worker_bell: Condvar::new(),
            lan_gate: Mutex::new(()),
            status: Mutex::new(status),
            credentials_checked: AtomicBool::new(false),
            credentials_refresh: Mutex::new(()),
            options: Mutex::new(Options::default()),
            run: Mutex::new(()),
        })
    }

    pub fn home_dir(&self) -> &Path {
        &self.home
    }

    pub fn platform(&self) -> &dyn SyncPlatform {
        self.platform.as_ref()
    }

    pub fn lock_run(&self) -> MutexGuard<'_, ()> {
        guard(&self.run)
    }

    fn resolve_device_id(&self) -> Result<String, String> {
        if let Some(id) = &self.device_id_override {
            return Ok(id.clone());
        }
        device::id()
    }

    pub fn ensure_credential_flags(&self) {
        if self.credentials_checked.load(Ordering::Acquire) {
            return;
        }
        let _refreshing = guard(&self.credentials_refresh);
        if self.credentials_checked.load(Ordering::Acquire) {
            return;
        }
        self.refresh_credential_flags();
    }

    pub fn refresh_credential_flags(&self) {
        let has_pw = self.platform.has_webdav_password();
        let has_enc = self.platform.has_data_key();
        self.update(|status| {
            if let Some(webdav) = status.webdav.as_mut() {
                webdav.has_password = has_pw;
            }
            status.encryption.has_local_key = has_enc;
        });
        self.credentials_checked.store(true, Ordering::Release);
    }

    pub fn set_encryption_summary(
        &self,
        state: EncryptionState,
        has_local_key: bool,
        key_id: Option<String>,
    ) -> SyncStatus {
        self.update(|status| {
            status.encryption.state = state;
            status.encryption.has_local_key = has_local_key;
            status.encryption.key_id = key_id;
        })
    }

    pub fn note_encryption(&self, key_id: Option<&str>) -> Result<(), String> {
        if let Some(target) = config::load(&self.home).ok().and_then(|config| config.target_key()) {
            if let Err(error) = base::record_encryption(base::Place { home: &self.home, target: &target }, key_id) {
                eprintln!("could not update the list of encrypted sync locations: {error}");
            }
        }
        let dir = self.home.join(base::DIR_NAME);
        match key_id {
            Some(key_id) => base::remember_encryption(&dir, key_id),
            None => base::forget_encryption(&dir),
        }
    }

    pub fn prepare_after_remote_reset(&self) {
        if let Err(error) = base::clear(&self.home.join(base::DIR_NAME)) {
            eprintln!("could not clear the sync state: {error}");
        }
        *guard(&self.options) = Options {
            allow_reset: true,
            ..Options::default()
        };
    }

    pub fn run_round_blocking(self: &Arc<Self>) -> Result<SyncStatus, UserError> {
        self.round();
        Ok(guard(&self.status).clone())
    }

    fn update(&self, change: impl FnOnce(&mut SyncStatus)) -> SyncStatus {
        let (changed, next) = {
            let mut current = guard(&self.status);
            let mut next = current.clone();
            change(&mut next);
            let changed = *current != next;
            if changed {
                *current = next.clone();
            }
            (changed, next)
        };
        if changed {
            if let Ok(payload) = serde_json::to_value(&next) {
                self.events.send(Target::Everywhere, STATUS_EVENT, payload);
            }
        }
        next
    }

    fn fail_round(&self, config: &SyncConfig, has_pw: bool, has_enc: bool, error: UserError) {
        self.update(|status| {
            status.configure(config, has_pw, has_enc);
            status.fail(error);
        });
    }

    fn start_lan_if_allowed(
        self: &Arc<Self>,
        device_id: &str,
        name: &str,
    ) -> Result<Option<Arc<Host>>, UserError> {
        let _lan = guard(&self.lan_gate);
        if !guard(&self.worker).allowed {
            return Ok(None);
        }
        self.platform
            .start_lan(&self.home, device_id, name, self.wake_callback())
            .map(Some)
    }

    pub fn round(self: &Arc<Self>) {
        let _running = guard(&self.run);
        let config = match config::load(&self.home) {
            Ok(config) => config,
            Err(error) => {
                self.update(|status| status.fail(config::load_failed(error)));
                return;
            }
        };
        let has_pw = self.platform.has_webdav_password();
        let (unlocked_key, key_error) = match self.platform.read_data_key() {
            Ok(key) => (key, None),
            Err(error) => (None, Some(error)),
        };
        let has_enc = unlocked_key.is_some();
        self.credentials_checked.store(true, Ordering::Release);
        let active = config.active_backend();
        if active == SyncBackendKind::Off {
            guard(&self.worker).desired = false;
            self.update(|status| status.configure(&config, has_pw, has_enc));
            return;
        }
        let device_id = match self.resolve_device_id() {
            Ok(id) => id,
            Err(error) => {
                self.fail_round(&config, has_pw, has_enc, UserError::from(error));
                return;
            }
        };
        self.update(|status| {
            status.configure(&config, has_pw, has_enc);
            status.device_id = Some(device_id.clone());
            status.phase = SyncPhase::Syncing;
        });
        let me = DeviceInfo {
            device_id: device_id.clone(),
            name: device_name(),
            platform: std::env::consts::OS.into(),
            app_version: self.app_version.clone(),
            last_sync_at: 0,
            older_until: None,
        };
        let options = Options {
            key_unreadable: key_error.is_some() && active != SyncBackendKind::Lan,
            ..std::mem::take(&mut *guard(&self.options))
        };

        let (result, user_error) = match active {
            SyncBackendKind::Off => return,
            SyncBackendKind::Folder => {
                let Some(folder) = config.folder.as_deref() else {
                    self.update(|status| status.configure(&config, has_pw, has_enc));
                    return;
                };
                let backend = FolderBackend::new(PathBuf::from(folder));
                let out =
                    self.run_with_backend(&config, &backend, &me, options, unlocked_key.as_ref());
                let error = folder_missing_error(&out, folder);
                (out, error)
            }
            SyncBackendKind::Webdav => {
                let Some(webdav_cfg) = config.webdav.as_ref() else {
                    self.update(|status| status.configure(&config, has_pw, has_enc));
                    return;
                };
                let password = match self.platform.read_webdav_password() {
                    Ok(Some(password)) => password,
                    Ok(None) => {
                        let error = UserError::new(
                            "sync.webdavNeedPassword",
                            "Enter the WebDAV app password.",
                        );
                        self.fail_round(&config, false, has_enc, error);
                        return;
                    }
                    Err(error) => {
                        self.fail_round(&config, has_pw, has_enc, error);
                        return;
                    }
                };
                let backend = match self.platform.connect_webdav(
                    &webdav_cfg.url,
                    &webdav_cfg.username,
                    &password,
                ) {
                    Ok(backend) => backend,
                    Err(error) => {
                        self.fail_round(&config, true, has_enc, error);
                        return;
                    }
                };
                let out =
                    self.run_with_backend(&config, &backend, &me, options, unlocked_key.as_ref());
                let taken = backend.take_last_error();
                (out, taken)
            }
            SyncBackendKind::Lan => {
                let host = match self.start_lan_if_allowed(&device_id, &me.name) {
                    Ok(Some(host)) => host,
                    Ok(None) => {
                        self.update(|status| status.configure(&config, has_pw, has_enc));
                        return;
                    }
                    Err(error) => {
                        self.fail_round(&config, has_pw, has_enc, error);
                        return;
                    }
                };
                if let Some(problem) = host.problem() {
                    self.fail_round(&config, has_pw, has_enc, peers::load_failed(problem));
                    return;
                }
                let backend = LanBackend::new(&self.home, &device_id, Some(host));
                let out = self.run_with_backend(&config, &backend, &me, options, None);
                if backend.wrote() {
                    backend.poke_peers();
                }
                (out, None)
            }
        };

        if let (Some(error), RoundResult::EncryptionLocked { .. }) = (key_error, &result) {
            self.fail_round(&config, has_pw, false, error);
            return;
        }
        let now = clock::wall_ms();
        let dropped_key = options.allow_plain
            && active != SyncBackendKind::Lan
            && matches!(result, RoundResult::Done { encrypted_key_id: None, .. })
            && !base::another_location_needs_key(&self.home, unlocked_key.as_ref().map(DataKey::key_id).as_deref())
            && self.platform.delete_data_key().is_ok();
        self.update(|status| {
            status.finish(result, user_error, &device_id, now);
            if dropped_key {
                status.encryption.has_local_key = false;
            }
        });
    }

    fn run_with_backend(
        &self,
        config: &SyncConfig,
        backend: &dyn Backend,
        me: &DeviceInfo,
        options: Options,
        unlocked_key: Option<&DataKey>,
    ) -> RoundResult {
        let state_dir = self.home.join(base::DIR_NAME);
        if let Err(error) = base::drop_docs_after_restore(&state_dir, &restored_marker(&self.data_home)) {
            return RoundResult::Failed(error);
        }
        let target = config.target_key();
        let device = me.device_id.as_str();
        let mut all =
            self.platform
                .build_categories(&self.home, &self.data_home, device, config);
        let mut enabled: Vec<&mut dyn Category> = Vec::new();
        let mut disabled: Vec<SyncCategory> = Vec::new();
        for category in &mut all {
            if config.enabled(category.kind()) {
                enabled.push(category.as_mut());
            } else {
                disabled.push(category.kind());
            }
        }
        let data_home = &self.data_home;
        let app_version = &self.app_version;
        let platform = &self.platform;
        let mut backup = || platform.create_backup(data_home, app_version);
        let mut clock = GlobalClock;
        let mut round = Round {
            backend,
            me,
            state_dir: &state_dir,
            place: target.as_deref().map(|target| base::Place { home: &self.home, target }),
            clock: &mut clock,
            options,
            unlocked_key,
            backup: &mut backup,
        };
        round.run(&mut enabled, &disabled)
    }

    pub fn open_backend(&self, config: &SyncConfig) -> Result<Box<dyn Backend>, UserError> {
        match config.active_backend() {
            SyncBackendKind::Off => Err(UserError::new(
                "sync.needBackendFirst",
                "Choose a sync folder or connect WebDAV first.",
            )),
            SyncBackendKind::Folder => {
                let folder = config.folder.as_deref().ok_or_else(|| {
                    UserError::new("sync.needBackendFirst", "Choose a sync folder first.")
                })?;
                Ok(Box::new(FolderBackend::new(PathBuf::from(folder))))
            }
            SyncBackendKind::Webdav => {
                let webdav_cfg = config.webdav.as_ref().ok_or_else(|| {
                    UserError::new("sync.needBackendFirst", "Configure WebDAV first.")
                })?;
                let password = self.platform.read_webdav_password()?.ok_or_else(|| {
                    UserError::new("sync.webdavNeedPassword", "Enter the WebDAV app password.")
                })?;
                Ok(Box::new(self.platform.connect_webdav(
                    &webdav_cfg.url,
                    &webdav_cfg.username,
                    &password,
                )?))
            }
            SyncBackendKind::Lan => Err(UserError::new(
                "sync.lanNoEncryption",
                "The local network link is already encrypted; end-to-end encryption is for sync folders and WebDAV.",
            )),
        }
    }

    pub fn notify_local_change(self: &Arc<Self>) {
        if guard(&self.status).phase != SyncPhase::Off {
            self.wake(Wake::Changed);
        }
    }

    pub fn status(&self) -> SyncStatus {
        self.ensure_credential_flags();
        guard(&self.status).clone()
    }

    fn fallback_previous_key_id(&self, state: &base::State) -> Option<String> {
        if state.encrypted_key_id.is_some() || !state.synced_once || state.known_plain {
            return None;
        }
        match self.platform.read_data_key() {
            Ok(Some(key)) => Some(key.key_id()),
            Ok(None) => None,
            Err(_) => Some(base::UNKNOWN_KEY_ID.to_owned()),
        }
    }

    fn probe_folders(&self, next_folder: Option<&str>) -> FolderIds {
        let previous = config::load(&self.home).ok().and_then(|config| config.target_key());
        let next = next_folder.map(target::folder_key);
        if previous == next {
            return FolderIds::default();
        }
        let stored = base::encrypted_target_keys(&self.home);
        FolderIds::probe(stored.iter().chain(&previous).chain(&next).map(String::as_str))
    }

    fn apply_config_update(
        self: &Arc<Self>,
        next_folder: Option<&str>,
        build: impl FnOnce(&SyncConfig) -> Result<SyncConfig, UserError>,
    ) -> Result<SyncStatus, UserError> {
        let ids = self.probe_folders(next_folder);
        let running = guard(&self.run);
        let previous = config::load_to_change(&self.home)?;
        let next = build(&previous)?.normalized();
        let prev_target = previous.target_key();
        let next_target = next.target_key();
        let same = match (prev_target.as_deref(), next_target.as_deref()) {
            (None, None) => true,
            (Some(left), Some(right)) => target::same_target(left, right, &ids),
            _ => false,
        };
        if !same {
            let state = base::read_state(&self.home.join(base::DIR_NAME)).map_err(UserError::from)?;
            let fallback = self.fallback_previous_key_id(&state);
            base::leave(&self.home, prev_target.as_deref(), fallback.as_deref(), &ids).map_err(UserError::from)?;
        }
        config::keep_damaged(&self.home).map_err(UserError::from)?;
        config::save(&self.home, &next).map_err(UserError::from)?;
        if !same {
            if let Err(error) = base::enter(&self.home, next_target.as_deref(), None, &ids) {
                eprintln!("could not clear the sync state, the next round tries again: {error}");
            }
            *guard(&self.options) = Options::default();
        }
        drop(running);
        if next.active_backend() != SyncBackendKind::Lan {
            let _lan = guard(&self.lan_gate);
            self.platform.stop_lan();
        }
        let has_pw = self.platform.has_webdav_password();
        let has_enc = self.platform.has_data_key();
        let updated = self.update(|status| status.configure(&next, has_pw, has_enc));
        self.credentials_checked.store(true, Ordering::Release);
        self.sync_worker_state(next.active_backend() != SyncBackendKind::Off);
        Ok(updated)
    }

    pub fn configure(
        self: &Arc<Self>,
        folder: Option<String>,
        categories: Vec<SyncCategory>,
        optional_groups: Vec<String>,
    ) -> Result<SyncStatus, UserError> {
        let trimmed_folder = folder
            .map(|folder| folder.trim().to_string())
            .filter(|folder| !folder.is_empty());
        if let Some(folder) = &trimmed_folder {
            let path = Path::new(folder);
            if !path.is_absolute() || !path.is_dir() {
                return Err(UserError::new(
                    "sync.badFolder",
                    format!("{folder} is not a folder that can be used for sync."),
                )
                .arg("path", folder.clone()));
            }
        }
        let backend = if trimmed_folder.is_some() {
            SyncBackendKind::Folder
        } else {
            SyncBackendKind::Off
        };
        self.apply_config_update(trimmed_folder.clone().as_deref(), |previous| {
            Ok(SyncConfig {
                version: previous.version,
                backend: Some(backend),
                folder: trimmed_folder,
                webdav: previous.webdav.clone(),
                categories,
                optional_groups,
                plugin_secrets: false,
            })
        })
    }

    pub fn configure_lan(
        self: &Arc<Self>,
        categories: Vec<SyncCategory>,
        optional_groups: Vec<String>,
    ) -> Result<SyncStatus, UserError> {
        let device_id = self.resolve_device_id().map_err(UserError::from)?;
        self.start_lan_if_allowed(&device_id, &device_name())?;
        self.apply_config_update(None, |previous| {
            Ok(SyncConfig {
                version: previous.version,
                backend: Some(SyncBackendKind::Lan),
                folder: previous.folder.clone(),
                webdav: previous.webdav.clone(),
                categories,
                optional_groups,
                plugin_secrets: false,
            })
        })
    }

    pub fn lan_home(&self) -> PathBuf {
        self.home.clone()
    }

    pub fn configure_webdav(
        self: &Arc<Self>,
        url: String,
        username: String,
        password: Option<String>,
        categories: Vec<SyncCategory>,
        optional_groups: Vec<String>,
    ) -> Result<SyncStatus, UserError> {
        let parsed_url = webdav::normalize_webdav_url(&url)?;
        let clean_url = webdav::clean_webdav_url(&url)?;
        let trimmed_user = username.trim().to_string();
        if trimmed_user.is_empty() {
            return Err(UserError::new(
                "sync.webdavNeedUsername",
                "Enter the WebDAV username.",
            ));
        }
        self.apply_config_update(None, |previous| {
            let resolved_password = resolve_webdav_password_for_saved(
                previous.webdav.as_ref(),
                &parsed_url,
                &trimmed_user,
                password.as_deref(),
                || self.platform.read_webdav_password(),
            )?;
            if password
                .as_deref()
                .is_some_and(|raw| !raw.trim().is_empty())
            {
                self.platform.save_webdav_password(&resolved_password)?;
            }
            Ok(SyncConfig {
                version: previous.version,
                backend: Some(SyncBackendKind::Webdav),
                folder: previous.folder.clone(),
                webdav: Some(WebdavConfig {
                    url: clean_url,
                    username: trimmed_user,
                }),
                categories,
                optional_groups,
                plugin_secrets: false,
            })
        })
    }

    pub fn prepare_webdav_test(
        &self,
        url: &str,
        username: &str,
        password: Option<&str>,
    ) -> Result<webdav::WebdavBackend, UserError> {
        let parsed_url = webdav::normalize_webdav_url(url)?;
        let trimmed_user = username.trim().to_string();
        if trimmed_user.is_empty() {
            return Err(UserError::new(
                "sync.webdavNeedUsername",
                "Enter the WebDAV username.",
            ));
        }
        let saved_webdav = config::load(&self.home).ok().and_then(|config| config.webdav);
        let resolved_password = resolve_webdav_password_for_saved(
            saved_webdav.as_ref(),
            &parsed_url,
            &trimmed_user,
            password,
            || self.platform.read_webdav_password(),
        )?;
        self.platform
            .connect_webdav(parsed_url.as_str(), &trimmed_user, &resolved_password)
    }

    pub fn test_webdav_blocking(
        &self,
        url: &str,
        username: &str,
        password: Option<&str>,
    ) -> Result<(), UserError> {
        let backend = self.prepare_webdav_test(url, username, password)?;
        webdav::block_on(backend.test_connection())
    }

    pub fn stop(self: &Arc<Self>, forget_webdav: bool) -> Result<SyncStatus, UserError> {
        self.apply_config_update(None, |previous| {
            if forget_webdav {
                self.platform.delete_webdav_password()?;
            }
            Ok(SyncConfig {
                version: previous.version,
                backend: Some(SyncBackendKind::Off),
                folder: if previous.active_backend() == SyncBackendKind::Folder {
                    None
                } else {
                    previous.folder.clone()
                },
                webdav: if forget_webdav {
                    None
                } else {
                    previous.webdav.clone()
                },
                categories: previous.categories.clone(),
                optional_groups: previous.optional_groups.clone(),
                plugin_secrets: previous.plugin_secrets,
            })
        })
    }

    pub fn sync_now(self: &Arc<Self>) {
        self.wake(Wake::Now);
    }

    pub fn confirm(self: &Arc<Self>) {
        let reason = guard(&self.status).confirm.as_ref().map(|confirm| confirm.reason);
        *guard(&self.options) = confirm_options(reason);
        self.wake(Wake::Now);
    }
}
