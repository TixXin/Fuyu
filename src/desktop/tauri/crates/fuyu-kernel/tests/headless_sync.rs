#![allow(clippy::expect_used, clippy::unwrap_used)]

use std::{
    fs,
    path::{Path, PathBuf},
    sync::{
        atomic::{AtomicBool, AtomicUsize, Ordering},
        mpsc, Arc, Mutex, PoisonError,
    },
};

use serde_json::{json, Value};

use fuyu_base::user_error::UserError;
use fuyu_kernel::{
    commands::CommandTable,
    events::{RecordedEvents, Target},
    sync::{
        categories::{todos as todos_cat, Category},
        clock::Hlc,
        commands::{register as register_sync_commands, COMMAND_NAMES},
        config::{self as sync_config, SyncBackendKind, SyncCategory, SyncConfig, WebdavConfig},
        crypto::DataKey,
        engine::{SyncService, SyncServiceConfig, STATUS_EVENT},
        lan::{
            host::{Host, Serve},
            identity::Identity,
            runtime::Wake as LanWake,
            wire::Entry as LanEntry,
        },
        layout::Doc,
        platform::SyncPlatform,
    },
};

fn temp_dir(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!(
        "fuyu-kernel-headless-sync-{name}-{}",
        std::process::id()
    ));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).expect("create temp dir");
    dir
}

struct SharedTodos {
    data: Arc<Mutex<Value>>,
    device: String,
}

impl Category for SharedTodos {
    fn kind(&self) -> SyncCategory {
        SyncCategory::Todos
    }

    fn load(&mut self) -> Result<Option<Doc>, String> {
        let data = self.data.lock().unwrap_or_else(PoisonError::into_inner);
        Ok(Some(todos_cat::to_doc(&data, &self.device)))
    }

    fn store(&mut self, merged: &Doc) -> Result<(), String> {
        let mut data = self.data.lock().unwrap_or_else(PoisonError::into_inner);
        *data = todos_cat::apply(&data, merged);
        Ok(())
    }
}

struct MemorySyncPlatform {
    todos: Arc<Mutex<Value>>,
    webdav_password: Mutex<Option<String>>,
    data_key: Mutex<Option<DataKey>>,
    password_reads: AtomicUsize,
    key_reads: AtomicUsize,
    copied_recovery: Mutex<Option<String>>,
    saved_recovery_dir: PathBuf,
}

impl MemorySyncPlatform {
    fn new(saved_recovery_dir: PathBuf, initial_todos: Value) -> Self {
        Self {
            todos: Arc::new(Mutex::new(initial_todos)),
            webdav_password: Mutex::new(None),
            data_key: Mutex::new(None),
            password_reads: AtomicUsize::new(0),
            key_reads: AtomicUsize::new(0),
            copied_recovery: Mutex::new(None),
            saved_recovery_dir,
        }
    }

    fn password_reads(&self) -> usize {
        self.password_reads.load(Ordering::SeqCst)
    }

    fn key_reads(&self) -> usize {
        self.key_reads.load(Ordering::SeqCst)
    }

    fn clear_data_key(&self) {
        *self.data_key.lock().unwrap_or_else(PoisonError::into_inner) = None;
    }

    fn todos_snapshot(&self) -> Value {
        self.todos
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .clone()
    }
}

impl SyncPlatform for MemorySyncPlatform {
    fn build_categories(
        &self,
        _home: &Path,
        _data_home: &Path,
        device_id: &str,
        _config: &SyncConfig,
    ) -> Vec<Box<dyn Category>> {
        vec![Box::new(SharedTodos {
            data: Arc::clone(&self.todos),
            device: device_id.to_owned(),
        })]
    }

    fn read_webdav_password(&self) -> Result<Option<String>, UserError> {
        self.password_reads.fetch_add(1, Ordering::SeqCst);
        Ok(self
            .webdav_password
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .clone())
    }

    fn save_webdav_password(&self, secret: &str) -> Result<(), UserError> {
        *self
            .webdav_password
            .lock()
            .unwrap_or_else(PoisonError::into_inner) = Some(secret.to_owned());
        Ok(())
    }

    fn delete_webdav_password(&self) -> Result<(), UserError> {
        *self
            .webdav_password
            .lock()
            .unwrap_or_else(PoisonError::into_inner) = None;
        Ok(())
    }

    fn read_data_key(&self) -> Result<Option<DataKey>, UserError> {
        self.key_reads.fetch_add(1, Ordering::SeqCst);
        Ok(self
            .data_key
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .clone())
    }

    fn save_data_key(&self, key: &DataKey) -> Result<(), UserError> {
        *self.data_key.lock().unwrap_or_else(PoisonError::into_inner) = Some(key.clone());
        Ok(())
    }

    fn delete_data_key(&self) -> Result<(), UserError> {
        *self.data_key.lock().unwrap_or_else(PoisonError::into_inner) = None;
        Ok(())
    }

    fn copy_recovery_key(&self, key: &DataKey) -> Result<(), UserError> {
        *self
            .copied_recovery
            .lock()
            .unwrap_or_else(PoisonError::into_inner) = Some(key.to_recovery_key());
        Ok(())
    }

    fn save_recovery_key_file(&self, key: &DataKey) -> Result<String, UserError> {
        let path = self.saved_recovery_dir.join("recovery.txt");
        fs::write(&path, key.to_recovery_key()).map_err(|error| {
            UserError::new("file.write", "Could not write recovery file.").detail(error)
        })?;
        Ok(path.to_string_lossy().into_owned())
    }
}

fn empty_todos() -> Value {
    json!({
        "date": "2026-12-13",
        "todos": [],
        "scheduled": [],
        "archives": [],
        "dailyNote": "",
        "tombstones": []
    })
}

fn setup_node(
    root: &Path,
    name: &str,
    device_id: &str,
    initial_todos: Value,
) -> (
    CommandTable,
    Arc<SyncService>,
    Arc<RecordedEvents>,
    Arc<MemorySyncPlatform>,
) {
    let home = root.join(format!("home-{name}"));
    let data_home = root.join(format!("data-{name}"));
    fs::create_dir_all(&home).expect("home dir");
    fs::create_dir_all(&data_home).expect("data dir");
    let events = Arc::new(RecordedEvents::default());
    let platform = Arc::new(MemorySyncPlatform::new(home.clone(), initial_todos));
    let service = SyncService::new(
        SyncServiceConfig {
            home,
            data_home,
            app_version: "0.3.18-test".into(),
            device_id: Some(device_id.into()),
        },
        Arc::clone(&events) as _,
        Arc::clone(&platform) as _,
    );
    let mut table = CommandTable::new();
    register_sync_commands(&mut table, Arc::clone(&service)).expect("register sync commands");
    (table, service, events, platform)
}

#[test]
fn command_table_registers_all_21_sync_commands() {
    let root = temp_dir("register");
    let (mut table, service, _, _) = setup_node(&root, "a", "devrega", empty_todos());
    for name in COMMAND_NAMES {
        assert!(table.has(name), "missing command {name}");
    }
    assert_eq!(table.names().len(), 21);
    assert!(register_sync_commands(&mut table, service).is_err());
}

#[test]
fn headless_folder_sync_round_emits_status_and_merges_two_devices() {
    let root = temp_dir("two-devices");
    let folder = root.join("cloud");
    fs::create_dir_all(&folder).expect("cloud dir");

    let initial_a = json!({
        "date": "2026-12-13",
        "todos": [{
            "id": "todo-1",
            "title": "Headless sync item",
            "completed": false,
            "updatedAt": Hlc::from_millis(1_800_000_001_000, "deva").to_string(),
            "deviceId": "deva"
        }],
        "scheduled": [],
        "archives": [],
        "dailyNote": "",
        "tombstones": []
    });

    let (table_a, svc_a, events_a, _) = setup_node(&root, "a", "deva", initial_a);
    let (table_b, svc_b, events_b, platform_b) = setup_node(&root, "b", "devb", empty_todos());

    let initial_status = table_a
        .call("get_sync_status", json!({}))
        .expect("initial status");
    assert_eq!(initial_status["phase"], "off");
    assert_eq!(initial_status["deviceId"], "deva");

    let configured_a = table_a
        .call(
            "set_sync_config",
            json!({
                "folder": folder.to_string_lossy(),
                "categories": ["todos"],
                "optionalGroups": []
            }),
        )
        .expect("configure a");
    assert_eq!(configured_a["backend"], "folder");

    svc_a.run_round_blocking().expect("round a");
    let status_a = table_a.call("get_sync_status", json!({})).expect("status a");
    assert_eq!(status_a["phase"], "idle");

    let emitted = events_a.take();
    assert!(
        emitted
            .iter()
            .any(|(target, name, payload)| *target == Target::Everywhere
                && name == STATUS_EVENT
                && payload["phase"] == "idle"),
        "expected sync-status-changed idle event"
    );

    table_b
        .call(
            "set_sync_config",
            json!({
                "folder": folder.to_string_lossy(),
                "categories": ["todos"],
                "optionalGroups": []
            }),
        )
        .expect("configure b");
    svc_b.run_round_blocking().expect("round b");

    let b_todos = platform_b.todos_snapshot();
    assert_eq!(b_todos["todos"].as_array().expect("todos").len(), 1);
    assert_eq!(b_todos["todos"][0]["title"], "Headless sync item");
    assert!(!events_b.take().is_empty());

    let stopped = table_a
        .call("stop_sync", json!({ "forgetWebdav": false }))
        .expect("stop a");
    assert_eq!(stopped["phase"], "off");
}

#[test]
fn headless_encryption_lifecycle_via_command_table() {
    let root = temp_dir("encryption");
    let folder = root.join("cloud");
    fs::create_dir_all(&folder).expect("cloud dir");

    let (table, svc, events, platform) = setup_node(&root, "enc", "devenc", empty_todos());
    table
        .call(
            "set_sync_config",
            json!({
                "folder": folder.to_string_lossy(),
                "categories": ["todos"],
                "optionalGroups": []
            }),
        )
        .expect("configure folder");
    svc.run_round_blocking().expect("initial plain round");
    events.take();

    let enabled = table
        .call(
            "enable_sync_encryption",
            json!({ "passphrase": "first-secret-pass" }),
        )
        .expect("enable encryption");
    assert_eq!(enabled["encryption"]["state"], "unlocked");
    assert_eq!(enabled["encryption"]["hasLocalKey"], true);
    assert!(enabled["encryption"]["keyId"].as_str().is_some());

    table
        .call("copy_sync_recovery_key", json!({}))
        .expect("copy recovery key");
    let recovery = platform
        .copied_recovery
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .clone()
        .expect("copied recovery text");
    assert!(recovery.starts_with("FUYU-"));

    let saved_path = table
        .call("save_sync_recovery_key", json!({}))
        .expect("save recovery key");
    let saved_path = saved_path.as_str().expect("path string");
    assert_eq!(fs::read_to_string(saved_path).expect("read recovery"), recovery);

    let rewrapped = table
        .call(
            "change_sync_passphrase",
            json!({
                "currentSecret": "first-secret-pass",
                "newPassphrase": "second-secret-pass"
            }),
        )
        .expect("change passphrase");
    assert_eq!(rewrapped["encryption"]["state"], "unlocked");

    platform.clear_data_key();
    let unlocked = table
        .call(
            "unlock_sync_encryption",
            json!({ "secret": "second-secret-pass" }),
        )
        .expect("unlock with new passphrase");
    assert_eq!(unlocked["encryption"]["state"], "unlocked");
    assert_eq!(unlocked["encryption"]["hasLocalKey"], true);

    let disabled = table
        .call("disable_sync_encryption", json!({ "secret": recovery }))
        .expect("disable with recovery key");
    assert_eq!(disabled["encryption"]["state"], "off");
    assert_eq!(disabled["encryption"]["hasLocalKey"], false);

    let reset = table
        .call("reset_sync_remote", json!({ "passphrase": null }))
        .expect("reset remote");
    assert_eq!(reset["encryption"]["state"], "off");
    assert!(!events.take().is_empty());
}

#[test]
fn a_missing_sync_folder_reports_a_coded_error_with_its_path() {
    let root = temp_dir("folder-missing");
    let folder = root.join("cloud");
    fs::create_dir_all(&folder).expect("cloud dir");
    let (table, svc, _, _) = setup_node(&root, "gone", "devgone", empty_todos());
    let config = json!({ "folder": folder.to_string_lossy(), "categories": ["todos"], "optionalGroups": [] });
    table.call("set_sync_config", config).expect("configure");
    fs::remove_dir_all(&folder).expect("remove cloud dir");

    svc.run_round_blocking().expect("round");
    let status = table.call("get_sync_status", json!({})).expect("status");
    assert_eq!(status["phase"], "folderMissing");
    assert_eq!(status["error"]["code"], "sync.folderMissing");
    assert_eq!(status["error"]["args"]["path"], folder.to_string_lossy().as_ref());
}

#[test]
fn headless_sync_validation_and_unstarted_lan_errors() {
    let root = temp_dir("errors");
    let (table, _, _, _) = setup_node(&root, "err", "deverr", empty_todos());

    let bad_folder = table
        .call(
            "set_sync_config",
            json!({
                "folder": "relative/not-a-dir",
                "categories": ["todos"],
                "optionalGroups": []
            }),
        )
        .expect_err("reject relative folder");
    assert_eq!(bad_folder.code, "sync.badFolder");

    let bad_webdav = table
        .call(
            "test_sync_webdav",
            json!({
                "url": "https://dav.example.com/fuyu/",
                "username": "   ",
                "password": "secret"
            }),
        )
        .expect_err("reject blank username");
    assert_eq!(bad_webdav.code, "sync.webdavNeedUsername");

    let lan_state = table
        .call("get_sync_lan_state", json!({}))
        .expect("lan state");
    assert_eq!(lan_state["running"], false);

    let lan_err = table
        .call("start_sync_lan_pairing", json!({}))
        .expect_err("lan off");
    assert_eq!(lan_err.code, "sync.lanOff");

    table.call("sync_now", json!({})).expect("sync now");
    table
        .call("confirm_sync_deletions", json!({}))
        .expect("confirm deletions");
}

#[test]
fn sync_worker_stays_stopped_when_unconfigured_starts_on_configure_exits_on_stop_and_restarts() {
    let wait_until = |predicate: &dyn Fn() -> bool| -> bool {
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(3);
        while std::time::Instant::now() < deadline {
            if predicate() {
                return true;
            }
            std::thread::sleep(std::time::Duration::from_millis(10));
        }
        predicate()
    };

    let root = temp_dir("worker-lifecycle");
    let folder = root.join("cloud");
    fs::create_dir_all(&folder).expect("cloud dir");
    let (table, service, _, _) = setup_node(&root, "worker", "devw", empty_todos());

    fuyu_kernel::sync::engine::start_worker(Arc::clone(&service));
    assert!(!service.worker_running(), "sync worker must not start while backend is Off");

    table
        .call(
            "set_sync_config",
            json!({
                "folder": folder.to_string_lossy(),
                "categories": ["todos"],
                "optionalGroups": []
            }),
        )
        .expect("configure folder sync");
    assert!(wait_until(&|| service.worker_running()), "sync worker should start once configured");
    assert!(
        wait_until(&|| service.status().last_sync_at.is_some()),
        "sync worker should complete an initial round"
    );

    table
        .call("stop_sync", json!({ "forgetWebdav": false }))
        .expect("stop sync");
    assert!(wait_until(&|| !service.worker_running()), "sync worker should exit when stopped");

    table
        .call(
            "set_sync_config",
            json!({
                "folder": folder.to_string_lossy(),
                "categories": ["todos"],
                "optionalGroups": []
            }),
        )
        .expect("reconfigure folder sync");
    assert!(wait_until(&|| service.worker_running()), "sync worker should restart when reconfigured");

    table
        .call("stop_sync", json!({ "forgetWebdav": false }))
        .expect("stop sync again");
    assert!(wait_until(&|| !service.worker_running()), "sync worker should exit again");
}

#[test]
fn sync_worker_stops_and_resumes_with_plugin_switch() {
    let wait_until = |predicate: &dyn Fn() -> bool| -> bool {
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(3);
        while std::time::Instant::now() < deadline {
            if predicate() {
                return true;
            }
            std::thread::sleep(std::time::Duration::from_millis(10));
        }
        predicate()
    };

    let root = temp_dir("worker-plugin-switch");
    let folder = root.join("cloud");
    fs::create_dir_all(&folder).expect("cloud dir");
    let (table, service, _, _) = setup_node(&root, "plugin-sw", "devsw", empty_todos());

    table
        .call(
            "set_sync_config",
            json!({
                "folder": folder.to_string_lossy(),
                "categories": ["todos"],
                "optionalGroups": []
            }),
        )
        .expect("configure folder sync while plugin disabled");
    assert!(!service.worker_running(), "sync worker must stay stopped while plugin switch is off");

    service.enable_worker();
    assert!(wait_until(&|| service.worker_running()), "enabling plugin switch should start configured sync worker");

    service.disable_worker();
    assert!(wait_until(&|| !service.worker_running()), "disabling plugin switch should stop sync worker");

    service.sync_now();
    service.notify_local_change();
    std::thread::sleep(std::time::Duration::from_millis(50));
    assert!(!service.worker_running(), "wakes must not respawn sync worker while plugin switch is off");

    service.enable_worker();
    assert!(wait_until(&|| service.worker_running()), "re-enabling plugin switch should restart sync worker");

    service.disable_worker();
    assert!(wait_until(&|| !service.worker_running()), "final disable should stop sync worker");
}

#[test]
fn stopped_webdav_config_refreshes_credential_flags_lazily_on_status_read() {
    let root = temp_dir("stopped-webdav-credentials");
    let home = root.join("home");
    let data_home = root.join("data");
    fs::create_dir_all(&home).expect("home dir");
    fs::create_dir_all(&data_home).expect("data dir");

    let saved = SyncConfig {
        version: 1,
        backend: Some(SyncBackendKind::Off),
        folder: None,
        webdav: Some(WebdavConfig {
            url: "https://dav.example.com/fuyu/".into(),
            username: "alice".into(),
        }),
        categories: vec![SyncCategory::Todos],
        optional_groups: Vec::new(),
        plugin_secrets: false,
    }
    .normalized();
    sync_config::save(&home, &saved).expect("save stopped webdav config");

    let events = Arc::new(RecordedEvents::default());
    let platform = Arc::new(MemorySyncPlatform::new(home.clone(), empty_todos()));
    platform.save_webdav_password("app-secret").expect("save webdav password");
    platform.save_data_key(&DataKey::generate().expect("key")).expect("save data key");

    let service = SyncService::new(
        SyncServiceConfig {
            home,
            data_home,
            app_version: "0.3.18-test".into(),
            device_id: Some("devcred".into()),
        },
        events,
        Arc::clone(&platform) as _,
    );
    let mut table = CommandTable::new();
    register_sync_commands(&mut table, Arc::clone(&service)).expect("register sync commands");

    fuyu_kernel::sync::engine::start_worker(Arc::clone(&service));
    assert!(!service.worker_running());
    assert_eq!(platform.password_reads(), 0);
    assert_eq!(platform.key_reads(), 0);

    let first = table.call("get_sync_status", json!({})).expect("first status");
    assert_eq!(first["phase"], "off");
    assert_eq!(first["webdav"]["url"], "https://dav.example.com/fuyu/");
    assert_eq!(first["webdav"]["hasPassword"], true);
    assert_eq!(first["encryption"]["hasLocalKey"], true);
    assert_eq!(platform.password_reads(), 1);
    assert_eq!(platform.key_reads(), 1);

    let second = table.call("get_sync_status", json!({})).expect("second status");
    assert_eq!(second["webdav"]["hasPassword"], true);
    assert_eq!(second["encryption"]["hasLocalKey"], true);
    assert_eq!(platform.password_reads(), 1);
    assert_eq!(platform.key_reads(), 1);
}

struct NullLanServe;

impl Serve for NullLanServe {
    fn list(&self, _dir: &str) -> Result<Vec<LanEntry>, String> {
        Ok(Vec::new())
    }

    fn read(&self, _path: &str) -> Result<Option<Vec<u8>>, String> {
        Ok(None)
    }

    fn clip(&self, _from: &fuyu_kernel::sync::lan::peers::Peer, _item: Value) -> Result<(), String> {
        Ok(())
    }
}

struct GatedLanPlatform {
    lan_running: AtomicBool,
    lan_starts: AtomicUsize,
    entered_round: Mutex<Option<mpsc::Sender<()>>>,
    release_round: Mutex<Option<mpsc::Receiver<()>>>,
}

impl GatedLanPlatform {
    fn new(entered_tx: mpsc::Sender<()>, release_rx: mpsc::Receiver<()>) -> Self {
        Self {
            lan_running: AtomicBool::new(false),
            lan_starts: AtomicUsize::new(0),
            entered_round: Mutex::new(Some(entered_tx)),
            release_round: Mutex::new(Some(release_rx)),
        }
    }
}

impl SyncPlatform for GatedLanPlatform {
    fn build_categories(&self, _home: &Path, _data_home: &Path, _device_id: &str, _config: &SyncConfig) -> Vec<Box<dyn Category>> {
        Vec::new()
    }

    fn read_webdav_password(&self) -> Result<Option<String>, UserError> {
        Ok(None)
    }

    fn save_webdav_password(&self, _secret: &str) -> Result<(), UserError> {
        Ok(())
    }

    fn delete_webdav_password(&self) -> Result<(), UserError> {
        Ok(())
    }

    fn has_data_key(&self) -> bool {
        false
    }

    fn read_data_key(&self) -> Result<Option<DataKey>, UserError> {
        let entered = self.entered_round.lock().unwrap_or_else(PoisonError::into_inner).take();
        let release = self.release_round.lock().unwrap_or_else(PoisonError::into_inner).take();
        if let (Some(tx), Some(rx)) = (entered, release) {
            let _ = tx.send(());
            let _ = rx.recv_timeout(std::time::Duration::from_secs(5));
        }
        Ok(None)
    }

    fn save_data_key(&self, _key: &DataKey) -> Result<(), UserError> {
        Ok(())
    }

    fn delete_data_key(&self) -> Result<(), UserError> {
        Ok(())
    }

    fn start_lan(&self, home: &Path, device_id: &str, name: &str, _wake: LanWake) -> Result<Arc<Host>, UserError> {
        self.lan_starts.fetch_add(1, Ordering::SeqCst);
        self.lan_running.store(true, Ordering::SeqCst);
        Ok(Host::new(
            Identity { cert_der: Vec::new(), key_der: Vec::new(), fingerprint: "0".repeat(64) },
            device_id.to_owned(),
            name.to_owned(),
            home.to_path_buf(),
            Arc::new(NullLanServe),
        ))
    }

    fn stop_lan(&self) {
        self.lan_running.store(false, Ordering::SeqCst);
    }
}

#[test]
fn disabling_sync_during_in_flight_lan_round_does_not_leave_lan_running() {
    let wait_until = |predicate: &dyn Fn() -> bool| -> bool {
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(5);
        while std::time::Instant::now() < deadline {
            if predicate() {
                return true;
            }
            std::thread::sleep(std::time::Duration::from_millis(10));
        }
        predicate()
    };

    let root = temp_dir("lan-disable-race");
    let home = root.join("home");
    let data_home = root.join("data");
    fs::create_dir_all(&home).expect("home dir");
    fs::create_dir_all(&data_home).expect("data dir");
    let saved = SyncConfig {
        version: 1,
        backend: Some(SyncBackendKind::Lan),
        folder: None,
        webdav: None,
        categories: vec![SyncCategory::Todos],
        optional_groups: Vec::new(),
        plugin_secrets: false,
    }
    .normalized();
    sync_config::save(&home, &saved).expect("save lan config");

    let (entered_tx, entered_rx) = mpsc::channel();
    let (release_tx, release_rx) = mpsc::channel();
    let events = Arc::new(RecordedEvents::default());
    let platform = Arc::new(GatedLanPlatform::new(entered_tx, release_rx));
    let service = SyncService::new(
        SyncServiceConfig {
            home,
            data_home,
            app_version: "0.3.18-test".into(),
            device_id: Some("devlan".into()),
        },
        events,
        Arc::clone(&platform) as _,
    );

    service.enable_worker();
    service.sync_now();
    entered_rx
        .recv_timeout(std::time::Duration::from_secs(5))
        .expect("worker entered round before start_lan");

    service.disable_worker();
    let _ = release_tx.send(());

    assert!(wait_until(&|| !service.worker_running()), "sync worker should exit after disable");
    assert!(
        !platform.lan_running.load(Ordering::SeqCst),
        "LAN host must not remain running after disable_worker raced an in-flight round"
    );
}
