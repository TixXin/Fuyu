use std::{
    path::{Path, PathBuf},
    sync::{Arc, Condvar, Mutex, MutexGuard, PoisonError},
    thread,
    time::{Duration, Instant},
};

use fuyu_base::user_error::UserError;

use crate::events::{EventSink, Target};

use super::{
    backend::Backend,
    backend_folder::FolderBackend,
    base,
    categories::Category,
    clock,
    config::{self, SyncBackendKind, SyncCategory, SyncConfig, WebdavConfig},
    crypto::DataKey,
    device,
    lan::{runtime::Wake as LanWake, store::LanBackend},
    layout::DeviceInfo,
    platform::SyncPlatform,
    round::{Clockwork, Options, Round, RoundResult},
    status::{EncryptionState, SyncPhase, SyncStatus},
    webdav, Hlc,
};

pub const STATUS_EVENT: &str = "sync-status-changed";
const PUSH_DELAY: Duration = Duration::from_secs(5);
const PULL_EVERY: Duration = Duration::from_secs(5 * 60);
const STARTUP_PAUSE: Duration = Duration::from_secs(2);
const STARTUP_WAIT: Duration = Duration::from_secs(60);

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Wake {
    Changed,
    Now,
}

#[derive(Default)]
struct WorkerState {
    allowed: bool,
    desired: bool,
    running: bool,
    generation: u64,
    pending: Option<Wake>,
}

fn merge_wake(current: Option<Wake>, next: Wake) -> Wake {
    match (current, next) {
        (Some(Wake::Now), _) | (_, Wake::Now) => Wake::Now,
        _ => Wake::Changed,
    }
}

struct WorkerGuard {
    service: Arc<SyncService>,
    generation: u64,
    armed: bool,
}

impl WorkerGuard {
    fn new(service: &Arc<SyncService>, generation: u64) -> Self {
        Self { service: Arc::clone(service), generation, armed: true }
    }

    fn disarm(&mut self) {
        self.armed = false;
    }
}

impl Drop for WorkerGuard {
    fn drop(&mut self) {
        if !self.armed {
            return;
        }
        let mut worker = guard(&self.service.worker);
        if worker.generation == self.generation {
            worker.running = false;
            self.service.worker_bell.notify_all();
        }
    }
}

pub struct SyncServiceConfig {
    pub home: PathBuf,
    pub data_home: PathBuf,
    pub app_version: String,
    pub device_id: Option<String>,
}

pub struct SyncService {
    home: PathBuf,
    data_home: PathBuf,
    app_version: String,
    device_id_override: Option<String>,
    events: Arc<dyn EventSink>,
    platform: Arc<dyn SyncPlatform>,
    worker: Mutex<WorkerState>,
    worker_bell: Condvar,
    status: Mutex<SyncStatus>,
    options: Mutex<Options>,
    run: Mutex<()>,
}

fn guard<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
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

pub fn start_worker(service: Arc<SyncService>) {
    service.enable_worker();
}

impl SyncService {
    pub fn new(
        service_config: SyncServiceConfig,
        events: Arc<dyn EventSink>,
        platform: Arc<dyn SyncPlatform>,
    ) -> Arc<Self> {
        let loaded = config::load(&service_config.home);
        let initial_device = service_config
            .device_id
            .clone()
            .or_else(|| device::id().ok());
        let active = loaded.active_backend() != SyncBackendKind::Off;
        let status = SyncStatus::new(&loaded, initial_device, false, false);
        Arc::new(Self {
            home: service_config.home,
            data_home: service_config.data_home,
            app_version: service_config.app_version,
            device_id_override: service_config.device_id,
            events,
            platform,
            worker: Mutex::new(WorkerState { desired: active, ..WorkerState::default() }),
            worker_bell: Condvar::new(),
            status: Mutex::new(status),
            options: Mutex::new(Options::default()),
            run: Mutex::new(()),
        })
    }

    pub fn worker_running(&self) -> bool {
        guard(&self.worker).running
    }

    pub fn enable_worker(self: &Arc<Self>) {
        let active = config::load(&self.home).active_backend() != SyncBackendKind::Off;
        let mut worker = guard(&self.worker);
        worker.allowed = true;
        worker.desired = active;
        self.spawn_worker_locked(worker, true);
    }

    fn spawn_worker_locked(self: &Arc<Self>, mut worker: MutexGuard<'_, WorkerState>, startup_pause: bool) {
        if !worker.allowed || !worker.desired || worker.running {
            drop(worker);
            self.worker_bell.notify_all();
            return;
        }
        worker.generation = worker.generation.wrapping_add(1);
        let generation = worker.generation;
        worker.running = true;
        drop(worker);
        let service = Arc::clone(self);
        let spawned = thread::Builder::new()
            .name("fuyu-sync".into())
            .spawn(move || service.work(generation, startup_pause));
        if let Err(error) = spawned {
            let mut worker = guard(&self.worker);
            if worker.generation == generation {
                worker.running = false;
            }
            drop(worker);
            self.worker_bell.notify_all();
            eprintln!("could not start the sync thread: {error}");
        }
    }

    fn sync_worker_state(self: &Arc<Self>, active: bool) {
        let mut worker = guard(&self.worker);
        worker.desired = active;
        if active {
            worker.pending = Some(merge_wake(worker.pending, Wake::Now));
            self.spawn_worker_locked(worker, false);
        } else {
            worker.pending = None;
            drop(worker);
            self.worker_bell.notify_all();
        }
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

    fn wake_callback(self: &Arc<Self>) -> LanWake {
        let weak = Arc::downgrade(self);
        Arc::new(move || {
            if let Some(service) = weak.upgrade() {
                service.wake(Wake::Now);
            }
        })
    }

    fn wake(self: &Arc<Self>, wake: Wake) {
        let mut worker = guard(&self.worker);
        if !worker.desired {
            return;
        }
        worker.pending = Some(merge_wake(worker.pending, wake));
        self.spawn_worker_locked(worker, false);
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
    }

    fn finish_worker_if_stopped<'a>(&self, mut worker: MutexGuard<'a, WorkerState>, generation: u64, run_guard: &mut WorkerGuard) -> Option<MutexGuard<'a, WorkerState>> {
        if worker.desired {
            return Some(worker);
        }
        if worker.generation == generation {
            worker.running = false;
        }
        run_guard.disarm();
        drop(worker);
        self.worker_bell.notify_all();
        None
    }

    fn work(self: &Arc<Self>, generation: u64, startup_pause: bool) {
        let mut run_guard = WorkerGuard::new(self, generation);
        self.refresh_credential_flags();
        if startup_pause {
            let (worker, _) = self
                .worker_bell
                .wait_timeout_while(guard(&self.worker), STARTUP_PAUSE, |w| w.desired && w.pending.is_none())
                .unwrap_or_else(PoisonError::into_inner);
            if self.finish_worker_if_stopped(worker, generation, &mut run_guard).is_none() {
                return;
            }
            self.platform.wait_until_decided(STARTUP_WAIT);
        }
        let mut push_at: Option<Instant> = None;
        let mut pull_at = Instant::now();
        loop {
            let due = push_at.map_or(pull_at, |push_at| push_at.min(pull_at));
            let wait = due.saturating_duration_since(Instant::now());
            let (worker, _) = self
                .worker_bell
                .wait_timeout_while(guard(&self.worker), wait, |w| w.desired && w.pending.is_none())
                .unwrap_or_else(PoisonError::into_inner);
            let Some(mut worker) = self.finish_worker_if_stopped(worker, generation, &mut run_guard) else {
                return;
            };
            let woken = worker.pending.take();
            drop(worker);
            if woken == Some(Wake::Changed) {
                push_at = Some(Instant::now() + PUSH_DELAY);
                continue;
            }
            self.round();
            push_at = None;
            pull_at = Instant::now() + PULL_EVERY;
        }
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

    pub fn prepare_after_remote_reset(&self) {
        base::forget(&self.home.join(base::DIR_NAME));
        *guard(&self.options) = Options {
            allow_deletions: false,
            allow_reset: true,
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
            status.phase = SyncPhase::Error;
            status.last_error = Some(error.to_string());
            status.error = Some(error);
        });
    }

    pub fn round(self: &Arc<Self>) {
        let _running = guard(&self.run);
        let config = config::load(&self.home);
        let has_pw = self.platform.has_webdav_password();
        let unlocked_key = self.platform.read_data_key().ok().flatten();
        let has_enc = unlocked_key.is_some();
        let active = config.active_backend();
        if active == SyncBackendKind::Off {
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
        };
        let options = std::mem::take(&mut *guard(&self.options));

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
                (out, None)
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
                let host = match self.platform.start_lan(
                    &self.home,
                    &device_id,
                    &me.name,
                    self.wake_callback(),
                ) {
                    Ok(host) => host,
                    Err(error) => {
                        self.fail_round(&config, has_pw, has_enc, error);
                        return;
                    }
                };
                let backend = LanBackend::new(&self.home, &device_id, Some(host));
                let out =
                    self.run_with_backend(&config, &backend, &me, options, unlocked_key.as_ref());
                if backend.wrote() {
                    backend.poke_peers();
                }
                (out, None)
            }
        };

        let now = clock::wall_ms();
        self.update(|status| status.finish(result, user_error, &device_id, now));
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
        guard(&self.status).clone()
    }

    fn apply_saved_config(
        self: &Arc<Self>,
        previous: &SyncConfig,
        next: SyncConfig,
    ) -> Result<SyncStatus, UserError> {
        let running = guard(&self.run);
        if previous.target_key() != next.target_key() {
            base::forget(&self.home.join(base::DIR_NAME));
            *guard(&self.options) = Options::default();
        }
        config::save(&self.home, &next).map_err(UserError::from)?;
        drop(running);
        if next.active_backend() != SyncBackendKind::Lan {
            self.platform.stop_lan();
        }
        let has_pw = self.platform.has_webdav_password();
        let has_enc = self.platform.has_data_key();
        let updated = self.update(|status| status.configure(&next, has_pw, has_enc));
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
        let previous = config::load(&self.home);
        let backend = if trimmed_folder.is_some() {
            SyncBackendKind::Folder
        } else {
            SyncBackendKind::Off
        };
        let next = SyncConfig {
            version: previous.version,
            backend: Some(backend),
            folder: trimmed_folder,
            webdav: previous.webdav.clone(),
            categories,
            optional_groups,
            plugin_secrets: false,
        }
        .normalized();
        self.apply_saved_config(&previous, next)
    }

    pub fn configure_lan(
        self: &Arc<Self>,
        categories: Vec<SyncCategory>,
        optional_groups: Vec<String>,
    ) -> Result<SyncStatus, UserError> {
        let previous = config::load(&self.home);
        let next = SyncConfig {
            version: previous.version,
            backend: Some(SyncBackendKind::Lan),
            folder: previous.folder.clone(),
            webdav: previous.webdav.clone(),
            categories,
            optional_groups,
            plugin_secrets: false,
        }
        .normalized();
        let device_id = self.resolve_device_id().map_err(UserError::from)?;
        self.platform
            .start_lan(&self.home, &device_id, &device_name(), self.wake_callback())?;
        self.apply_saved_config(&previous, next)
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
        let previous = config::load(&self.home);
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
        let next = SyncConfig {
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
        }
        .normalized();
        self.apply_saved_config(&previous, next)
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
        let saved_webdav = config::load(&self.home).webdav;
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
        let previous = config::load(&self.home);
        if forget_webdav {
            self.platform.delete_webdav_password()?;
        }
        let next = SyncConfig {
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
        }
        .normalized();
        self.apply_saved_config(&previous, next)
    }

    pub fn sync_now(self: &Arc<Self>) {
        self.wake(Wake::Now);
    }

    pub fn confirm(self: &Arc<Self>) {
        *guard(&self.options) = Options {
            allow_deletions: true,
            allow_reset: true,
        };
        self.wake(Wake::Now);
    }
}
