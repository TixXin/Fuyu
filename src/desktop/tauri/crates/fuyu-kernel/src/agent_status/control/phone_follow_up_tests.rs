use std::{
    fs,
    path::PathBuf,
    sync::{
        atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering},
        Barrier, Mutex,
    },
    time::Duration,
};

use crate::plugin_kernel::mobile_new_session_grants::{
    paired_device_book_path, read_paired_device_book, text_sha256_prefix, MobileNewSessionStore,
    NewSessionLogEntry, NewSessionPermissionCap, PairedDeviceRecord, SetNewSessionGrantInput, MAX_RUNNING,
};

use super::{
    l1::ControlDirs,
    phone_follow_up::{
        gate_follow_up, phone_permission_cap, probe_with_cap, register_observed_session_alias,
        send_l1_in, send_l1_with, FollowUpGate,
    },
    ControlProbe, ControlSendResult,
};
use crate::agent_status::transcript::{run_relay_with_session_observer, StreamRelay};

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

fn sample_probe(session_id: &str) -> ControlProbe {
    ControlProbe {
        provider: "claudeCode".to_owned(),
        session_id: session_id.to_owned(),
        control_tier: "L1".to_owned(),
        can_read_history: true,
        can_approve: true,
        can_send_prompt: true,
        can_switch_effort: true,
        effort_options: Some(vec!["low".to_owned(), "medium".to_owned()]),
        permission_modes: Some(vec!["default".to_owned(), "acceptEdits".to_owned(), "plan".to_owned()]),
        can_interrupt: false,
        needs_unlock: false,
        channel: Some("claude-cli".to_owned()),
        cwd: None,
        title: None,
        host_app: None,
        running: false,
        desktop_app: None,
        screen_locked: false,
        reason_code: None,
    }
}

#[test]
fn probe_filters_permission_modes_by_the_phone_new_session_cap() {
    let env = Env::new();
    let (store, _book) = env.phone_started_store(NewSessionPermissionCap::Default);
    let capped = probe_with_cap(sample_probe(SESSION), phone_permission_cap(&store, "claudeCode", SESSION));
    assert_eq!(capped.permission_modes, Some(vec!["default".to_owned(), "plan".to_owned()]));

    let desktop = probe_with_cap(
        sample_probe("desktop-session"),
        phone_permission_cap(&store, "claudeCode", "desktop-session"),
    );
    assert_eq!(
        desktop.permission_modes,
        Some(vec!["default".to_owned(), "acceptEdits".to_owned(), "plan".to_owned()])
    );

    let env_edits = Env::new();
    let (raised, _book) = env_edits.phone_started_store(NewSessionPermissionCap::AcceptEdits);
    let raised_probe = probe_with_cap(sample_probe(SESSION), phone_permission_cap(&raised, "claudeCode", SESSION));
    assert_eq!(
        raised_probe.permission_modes,
        Some(vec!["default".to_owned(), "acceptEdits".to_owned(), "plan".to_owned()])
    );
}

#[test]
fn follow_up_releases_the_store_lock_before_spawning_while_reserving_an_in_flight_slot() {
    let env = Env::new();
    let (store, _book) = env.phone_started_store(NewSessionPermissionCap::Default);
    let store = Mutex::new(store);
    let dirs = ControlDirs { home: &env.home, app: &env.app, agent: &env.app };
    let mut unlocked_inside_run = false;
    let mut observed_in_flight = 0usize;
    let mut concurrent_at_cap_code = None;

    let result = send_l1_with(
        &store,
        dirs,
        "claudeCode",
        SESSION,
        None,
        || 0,
        |mode, device| {
            assert_eq!(mode, Some("default"));
            assert_eq!(device, Some("dev-1"));
            if let Ok(guard) = store.try_lock() {
                unlocked_inside_run = true;
                observed_in_flight = guard.in_flight_count();
            }
            let second = send_l1_with(
                &store,
                dirs,
                "claudeCode",
                SESSION,
                None,
                || MAX_RUNNING - 1,
                |_, _| ControlSendResult::accepted_l1("claude-cli".to_owned()),
                |_, _| {},
            );
            concurrent_at_cap_code = second.error_code;
            ControlSendResult::accepted_l1("claude-cli".to_owned())
        },
        |_, _| {},
    );

    assert!(result.accepted);
    assert!(unlocked_inside_run);
    assert_eq!(observed_in_flight, 1);
    assert_eq!(concurrent_at_cap_code.as_deref(), Some("TOO_MANY_RUNNING"));
    assert_eq!(store.lock().unwrap().in_flight_count(), 0);
}

#[test]
fn rotated_session_id_from_claude_stream_is_registered_and_stays_capped() {
    let env = Env::new();
    let (store, book) = env.phone_started_store(NewSessionPermissionCap::Default);
    let rotated = "0c6f3c1e-2222-4a2b-8c3d-000000000002";
    assert_eq!(
        gate_follow_up(&store, Some(&book), "claudeCode", rotated, Some("acceptEdits"), 0).unwrap(),
        FollowUpGate::NotPhoneSession
    );

    let store = Mutex::new(store);
    let stream = format!(
        "{{\"type\":\"system\",\"subtype\":\"init\",\"session_id\":\"{rotated}\"}}\n\
         {{\"type\":\"result\",\"subtype\":\"success\",\"session_id\":\"{rotated}\"}}\n"
    );
    let relay = StreamRelay::new("claudeCode", SESSION, "stream-1".to_owned());
    run_relay_with_session_observer(
        stream.as_bytes(),
        relay,
        || None,
        |_| {},
        |observed| {
            let _ = register_observed_session_alias(&store, "claudeCode", SESSION, observed);
        },
    );

    let guard = store.lock().unwrap();
    assert_eq!(
        code(gate_follow_up(&guard, Some(&book), "claudeCode", rotated, Some("acceptEdits"), 0)).as_deref(),
        Some("PERMISSION_MODE_NOT_ALLOWED")
    );
    assert_eq!(phone_permission_cap(&guard, "claudeCode", rotated), Some(NewSessionPermissionCap::Default));
    drop(guard);

    let mut reloaded = env.store();
    assert_eq!(
        code(gate_follow_up(&reloaded, Some(&book), "claudeCode", rotated, Some("acceptEdits"), 0)).as_deref(),
        Some("PERMISSION_MODE_NOT_ALLOWED")
    );
    assert!(reloaded.forget_device("dev-1", 5_000).unwrap());
    assert_eq!(
        code(gate_follow_up(&reloaded, Some(&book), "claudeCode", rotated, None, 0)).as_deref(),
        Some("DEVICE_NOT_ALLOWED")
    );
}

#[test]
fn follow_up_revoked_mid_flight_rejects_after_launch() {
    for mode in ["disable", "forget", "repair"] {
        let env = Env::new();
        let (store, book) = env.phone_started_store(NewSessionPermissionCap::Default);
        let store = Mutex::new(store);
        let dirs = ControlDirs { home: &env.home, app: &env.app, agent: &env.app };
        let mut stopped = Vec::new();
        let result = send_l1_with(
            &store,
            dirs,
            "claudeCode",
            SESSION,
            None,
            || 0,
            |_, _| {
                match mode {
                    "disable" => {
                        let mut guard = store.lock().unwrap();
                        env.grant(&mut guard, &book, false, NewSessionPermissionCap::Default);
                    }
                    "forget" => {
                        let mut guard = store.lock().unwrap();
                        assert!(guard.forget_device("dev-1", 4_000).unwrap());
                    }
                    "repair" => {
                        let repaired = env.pair(&[("dev-1", "pk-1", 9_000)]);
                        let mut guard = store.lock().unwrap();
                        env.grant(&mut guard, &repaired, true, NewSessionPermissionCap::Default);
                    }
                    _ => unreachable!(),
                }
                ControlSendResult::accepted_l1("claude-cli".to_owned())
            },
            |prov, sid| stopped.push((prov.to_owned(), sid.to_owned())),
        );
        assert!(!result.accepted, "{mode}");
        assert_eq!(result.error_code.as_deref(), Some("DEVICE_NOT_ALLOWED"), "{mode}");
        assert_eq!(stopped, vec![("claudeCode".to_owned(), SESSION.to_owned())], "{mode}");
        assert_eq!(store.lock().unwrap().in_flight_count(), 0, "{mode}");
    }
}

#[test]
fn follow_up_reads_running_count_under_store_lock_and_respects_concurrency_cap() {
    let env = Env::new();
    let (store, _book) = env.phone_started_store(NewSessionPermissionCap::Default);
    let store = Mutex::new(store);
    let dirs = ControlDirs { home: &env.home, app: &env.app, agent: &env.app };
    let running = AtomicUsize::new(MAX_RUNNING - 1);
    let read_while_locked = AtomicBool::new(false);
    let started = Barrier::new(2);

    let rejected = std::thread::scope(|scope| {
        let handle = scope.spawn(|| {
            started.wait();
            send_l1_with(
                &store,
                dirs,
                "claudeCode",
                SESSION,
                None,
                || {
                    read_while_locked.store(store.try_lock().is_err(), Ordering::SeqCst);
                    running.load(Ordering::SeqCst)
                },
                |_, _| ControlSendResult::accepted_l1("claude-cli".to_owned()),
                |_, _| {},
            )
        });
        {
            let _guard = store.lock().unwrap();
            started.wait();
            std::thread::sleep(Duration::from_millis(25));
            running.store(MAX_RUNNING, Ordering::SeqCst);
        }
        handle.join().unwrap()
    });
    assert!(read_while_locked.load(Ordering::SeqCst));
    assert!(!rejected.accepted);
    assert_eq!(rejected.error_code.as_deref(), Some("TOO_MANY_RUNNING"));

    let running = AtomicUsize::new(0);
    let accepted = AtomicUsize::new(0);
    let workers = MAX_RUNNING + 2;
    let barrier = Barrier::new(workers);
    std::thread::scope(|scope| {
        for _ in 0..workers {
            scope.spawn(|| {
                barrier.wait();
                let res = send_l1_with(
                    &store,
                    dirs,
                    "claudeCode",
                    SESSION,
                    None,
                    || running.load(Ordering::SeqCst),
                    |_, _| {
                        std::thread::sleep(Duration::from_millis(20));
                        running.fetch_add(1, Ordering::SeqCst);
                        ControlSendResult::accepted_l1("claude-cli".to_owned())
                    },
                    |_, _| {},
                );
                if res.accepted {
                    accepted.fetch_add(1, Ordering::SeqCst);
                } else {
                    assert_eq!(res.error_code.as_deref(), Some("TOO_MANY_RUNNING"));
                }
            });
        }
    });
    assert_eq!(accepted.load(Ordering::SeqCst), MAX_RUNNING);
    assert_eq!(running.load(Ordering::SeqCst), MAX_RUNNING);
    assert_eq!(store.lock().unwrap().in_flight_count(), 0);
}
