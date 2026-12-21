use std::{
    fs,
    path::PathBuf,
    sync::{
        atomic::{AtomicU64, Ordering},
        Mutex,
    },
};

use crate::plugin_kernel::mobile_new_session_grants::{
    paired_device_book_path, read_paired_device_book, text_sha256_prefix, MobileNewSessionStore,
    NewSessionLogEntry, NewSessionPermissionCap, PairedDeviceRecord, SetNewSessionGrantInput, MAX_RUNNING,
};

use super::{
    l1::{send_l1_in, ControlDirs},
    phone_follow_up::{gate_follow_up, FollowUpGate},
};

static COUNTER: AtomicU64 = AtomicU64::new(1);
const SESSION: &str = "0c6f3c1e-1111-4a2b-8c3d-000000000001";

struct Env {
    root: PathBuf,
    home: PathBuf,
    app: PathBuf,
}

impl Env {
    fn new() -> Self {
        let seq = COUNTER.fetch_add(1, Ordering::Relaxed);
        let root = std::env::temp_dir().join(format!("fuyu-phone-follow-{}-{seq}", std::process::id()));
        let home = root.join("home");
        let app = root.join("app");
        fs::create_dir_all(&home).unwrap();
        fs::create_dir_all(&app).unwrap();
        Self { root, home, app }
    }

    fn pair(&self, devices: &[(&str, &str, i64)]) -> Vec<PairedDeviceRecord> {
        let path = paired_device_book_path(&self.app);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        let rows: Vec<serde_json::Value> = devices
            .iter()
            .map(|(id, key, at)| serde_json::json!({ "id": id, "name": id, "publicKey": key, "pairedAt": at }))
            .collect();
        fs::write(&path, serde_json::json!({ "devices": rows }).to_string()).unwrap();
        read_paired_device_book(&self.app).unwrap()
    }

    fn store(&self) -> MobileNewSessionStore {
        MobileNewSessionStore::load(self.app.join("mobile-new-session-grants.json"), self.app.join("mobile-new-sessions.json"))
    }

    fn grant(&self, store: &mut MobileNewSessionStore, book: &[PairedDeviceRecord], enabled: bool, cap: NewSessionPermissionCap) {
        store
            .apply_update_with_paired(
                SetNewSessionGrantInput {
                    enabled,
                    allowed_devices: vec!["dev-1".to_owned()],
                    dirs: vec![],
                    agents: vec!["claudeCode".to_owned()],
                    max_permission_mode: cap,
                },
                book,
                &self.home,
                &self.app,
                2_000,
            )
            .unwrap();
    }

    fn phone_started_store(&self, cap: NewSessionPermissionCap) -> (MobileNewSessionStore, Vec<PairedDeviceRecord>) {
        let book = self.pair(&[("dev-1", "pk-1", 1_000)]);
        let mut store = self.store();
        self.grant(&mut store, &book, true, cap);
        store.record_accepted(started_entry(3_000), false);
        (store, book)
    }
}

impl Drop for Env {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.root);
    }
}

fn started_entry(at: i64) -> NewSessionLogEntry {
    NewSessionLogEntry {
        at,
        device_id: "dev-1".to_owned(),
        paired_name: "Phone".to_owned(),
        dir_id: "dir-1".to_owned(),
        dir_label: "repo".to_owned(),
        dir_path: String::new(),
        provider: "claudeCode".to_owned(),
        permission_mode: "default".to_owned(),
        session_id: Some(SESSION.to_owned()),
        accepted: true,
        pending: false,
        error_code: None,
        retry_after_ms: None,
        text_bytes: 5,
        text_sha256_prefix: text_sha256_prefix("hello"),
        client_id: "c-1".to_owned(),
    }
}

fn code(result: Result<FollowUpGate, super::ControlSendResult>) -> Option<String> {
    result.err().and_then(|rejected| rejected.error_code)
}

#[test]
fn follow_up_on_a_phone_started_session_cannot_raise_the_permission_mode_above_the_cap() {
    let env = Env::new();
    let (store, book) = env.phone_started_store(NewSessionPermissionCap::Default);
    let gate = |mode: Option<&str>| gate_follow_up(&store, Some(&book), "claudeCode", SESSION, mode, 0);

    assert_eq!(code(gate(Some("acceptEdits"))).as_deref(), Some("PERMISSION_MODE_NOT_ALLOWED"));
    assert_eq!(code(gate(Some("bypassPermissions"))).as_deref(), Some("PERMISSION_MODE_NOT_ALLOWED"));
    for (asked, used) in [(None, "default"), (Some(""), "default"), (Some("plan"), "plan"), (Some("default"), "default")] {
        assert_eq!(
            gate(asked).unwrap(),
            FollowUpGate::PhoneSession { device_id: "dev-1".to_owned(), permission_mode: used.to_owned() },
            "{asked:?}"
        );
    }
    assert_eq!(
        gate_follow_up(&store, Some(&book), "claudeCode", "desktop-session", Some("acceptEdits"), 0).unwrap(),
        FollowUpGate::NotPhoneSession
    );
    assert_eq!(
        code(gate_follow_up(&store, Some(&book), "claudeCode", SESSION, None, MAX_RUNNING)).as_deref(),
        Some("TOO_MANY_RUNNING")
    );

    let reloaded = env.store();
    assert_eq!(
        code(gate_follow_up(&reloaded, Some(&book), "claudeCode", SESSION, Some("acceptEdits"), 0)).as_deref(),
        Some("PERMISSION_MODE_NOT_ALLOWED")
    );

    let env_edits = Env::new();
    let (raised, raised_book) = env_edits.phone_started_store(NewSessionPermissionCap::AcceptEdits);
    assert!(gate_follow_up(&raised, Some(&raised_book), "claudeCode", SESSION, Some("acceptEdits"), 0).is_ok());
}

#[test]
fn send_l1_refuses_a_raised_permission_mode_before_reaching_any_channel() {
    let env = Env::new();
    let (store, _book) = env.phone_started_store(NewSessionPermissionCap::Default);
    let store = Mutex::new(store);
    let dirs = ControlDirs { home: &env.home, app: &env.app, agent: &env.app };
    let raised = send_l1_in(&store, dirs, "claudeCode", SESSION, "keep going", None, None, Some("acceptEdits"));
    assert!(!raised.accepted);
    assert_eq!(raised.error_code.as_deref(), Some("PERMISSION_MODE_NOT_ALLOWED"));
    let within_cap = send_l1_in(&store, dirs, "claudeCode", SESSION, "keep going", None, None, Some("default"));
    assert_eq!(within_cap.error_code.as_deref(), Some("NO_L1_CHANNEL"));
}

#[test]
fn follow_up_needs_the_starting_phone_to_stay_allowed_and_paired_with_the_same_identity() {
    let env = Env::new();
    let (mut store, book) = env.phone_started_store(NewSessionPermissionCap::AcceptEdits);

    env.grant(&mut store, &book, false, NewSessionPermissionCap::AcceptEdits);
    assert_eq!(
        code(gate_follow_up(&store, Some(&book), "claudeCode", SESSION, None, 0)).as_deref(),
        Some("NEW_SESSION_NOT_ALLOWED")
    );
    env.grant(&mut store, &book, true, NewSessionPermissionCap::AcceptEdits);
    assert!(gate_follow_up(&store, Some(&book), "claudeCode", SESSION, None, 0).is_ok());

    store.clear_logs().unwrap();
    assert!(gate_follow_up(&store, Some(&book), "claudeCode", SESSION, Some("acceptEdits"), 0).is_ok());

    assert!(store.forget_device("dev-1", 4_000).unwrap());
    assert_eq!(
        code(gate_follow_up(&store, Some(&book), "claudeCode", SESSION, None, 0)).as_deref(),
        Some("DEVICE_NOT_ALLOWED")
    );

    let repaired = env.pair(&[("dev-1", "pk-1", 9_000)]);
    env.grant(&mut store, &repaired, true, NewSessionPermissionCap::AcceptEdits);
    assert!(store.is_device_authorized("dev-1", Some(&repaired)).is_some());
    assert_eq!(
        code(gate_follow_up(&store, Some(&repaired), "claudeCode", SESSION, None, 0)).as_deref(),
        Some("DEVICE_NOT_ALLOWED")
    );
}

#[test]
fn sessions_logged_before_the_registry_existed_are_still_recognised() {
    let env = Env::new();
    let book = env.pair(&[("dev-1", "pk-1", 1_000)]);
    let mut store = env.store();
    env.grant(&mut store, &book, true, NewSessionPermissionCap::Default);
    let legacy = serde_json::json!({
        "version": 2,
        "acceptedEntries": [serde_json::to_value(started_entry(3_000)).unwrap()],
        "rejectedEntries": [],
        "rateLimits": {},
        "idempotency": [],
    });
    fs::write(env.app.join("mobile-new-sessions.json"), legacy.to_string()).unwrap();
    let reloaded = env.store();
    assert_eq!(
        code(gate_follow_up(&reloaded, Some(&book), "claudeCode", SESSION, Some("acceptEdits"), 0)).as_deref(),
        Some("PERMISSION_MODE_NOT_ALLOWED")
    );
}
