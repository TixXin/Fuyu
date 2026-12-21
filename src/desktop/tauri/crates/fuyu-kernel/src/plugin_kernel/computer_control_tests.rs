use std::{
    fs,
    io::ErrorKind,
    path::PathBuf,
    sync::atomic::{AtomicU64, Ordering},
    time::{SystemTime, UNIX_EPOCH},
};

use super::{gate_act, ActGate};
use crate::computer_control::{
    guards::{ComputerErrorCode, RefTable},
    Bounds, NativeNode, NativeWindow,
};
use crate::plugin_kernel::system_control_grants::{
    GrantStore, SystemControlAuditOutcome, SystemControlScope, COMPUTER_RATE_LIMIT_MAX, RATE_LIMIT_WINDOW_MS,
};

static COUNTER: AtomicU64 = AtomicU64::new(1);
const PLUGIN: &str = "@fuyu/mobile-bridge";
const OWN_PID: u32 = 9000;

struct TempGrantDir(PathBuf);

impl TempGrantDir {
    fn new() -> Self {
        let base = std::env::temp_dir();
        let _ = fs::create_dir_all(&base);
        let pid = std::process::id();
        loop {
            let stamp = SystemTime::now().duration_since(UNIX_EPOCH).unwrap_or_default().as_nanos();
            let seq = COUNTER.fetch_add(1, Ordering::Relaxed);
            let dir = base.join(format!("fuyu-computer-grants-{pid}-{stamp}-{seq}"));
            match fs::create_dir(&dir) {
                Ok(()) => return Self(dir),
                Err(error) if error.kind() == ErrorKind::AlreadyExists => continue,
                Err(error) => panic!("failed to create temp grants dir {}: {error}", dir.display()),
            }
        }
    }
}

impl Drop for TempGrantDir {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn store() -> (TempGrantDir, GrantStore) {
    let dir = TempGrantDir::new();
    let store = GrantStore::load(dir.0.join("grants.json"));
    (dir, store)
}

fn editor() -> NativeWindow {
    NativeWindow {
        id: 77,
        pid: 321,
        app_name: "Code".to_owned(),
        bundle_or_exe: "/Applications/Visual Studio Code.app".to_owned(),
        title: "main.rs".to_owned(),
        bounds: Bounds::default(),
        focused: true,
        minimized: false,
    }
}

fn refs_for(window: &NativeWindow) -> (RefTable, String) {
    let mut refs = RefTable::new();
    let node = NativeNode {
        path: vec![0, 1],
        role: "button".to_owned(),
        name: "Send".to_owned(),
        value: None,
        bounds: Bounds::default(),
        actions: vec!["press".to_owned()],
        enabled: true,
        focused: false,
        identity: None,
    };
    let generation = refs.record(PLUGIN, window, &[node]);
    (refs, generation)
}

fn gate<'a>(window: Option<&'a NativeWindow>) -> ActGate<'a> {
    ActGate { plugin_id: PLUGIN, restricted_host: false, window, locked: false, stopped: false, own_pid: OWN_PID, action: "press" }
}

#[test]
fn act_needs_the_computer_grant_and_passes_once_granted() {
    let (_dir, mut store) = store();
    let window = editor();
    let (refs, generation) = refs_for(&window);
    assert_eq!(gate_act(&mut store, &refs, &gate(Some(&window)), &generation, "@e1", 1_000), Err(ComputerErrorCode::NoPermission));
    store.set_scope(PLUGIN, SystemControlScope::Computer, true, 1_000).expect("grant");
    let target = gate_act(&mut store, &refs, &gate(Some(&window)), &generation, "@e1", 2_000).expect("allowed");
    assert_eq!(target.path, vec![0, 1]);
    assert_eq!(store.scopes_of(PLUGIN), [false, false, false, false, true, false, false]);
}

#[test]
fn locked_screen_blocks_act_before_anything_runs() {
    let (_dir, mut store) = store();
    store.set_scope(PLUGIN, SystemControlScope::Computer, true, 1_000).expect("grant");
    let window = editor();
    let (refs, generation) = refs_for(&window);
    let locked = ActGate { locked: true, ..gate(Some(&window)) };
    assert_eq!(gate_act(&mut store, &refs, &locked, &generation, "@e1", 2_000), Err(ComputerErrorCode::ScreenLocked));
    let audit = store.audit();
    assert_eq!(audit[0].outcome, SystemControlAuditOutcome::ScreenLocked);
    assert_eq!(serde_json::to_value(audit[0].outcome).expect("serializes"), serde_json::json!("screenLocked"));
    assert_eq!(audit[0].scope, SystemControlScope::Computer);
    assert_eq!(audit[0].target.as_deref(), Some("Code"));
}

#[test]
fn restricted_host_and_blacklisted_apps_are_refused_even_with_a_grant() {
    let (_dir, mut store) = store();
    store.set_scope(PLUGIN, SystemControlScope::Computer, true, 1_000).expect("grant");
    let window = editor();
    let (refs, generation) = refs_for(&window);
    let restricted = ActGate { restricted_host: true, ..gate(Some(&window)) };
    assert_eq!(gate_act(&mut store, &refs, &restricted, &generation, "@e1", 2_000), Err(ComputerErrorCode::NoPermission));
    assert_eq!(store.audit()[0].outcome, SystemControlAuditOutcome::Denied);

    let vault = NativeWindow { app_name: "1Password".to_owned(), bundle_or_exe: "/Applications/1Password.app".to_owned(), ..editor() };
    assert_eq!(gate_act(&mut store, &refs, &gate(Some(&vault)), &generation, "@e1", 2_000), Err(ComputerErrorCode::RestrictedApp));
    assert_eq!(store.audit()[0].outcome, SystemControlAuditOutcome::RestrictedApp);

    let own = NativeWindow { pid: OWN_PID, app_name: "Fuyu".to_owned(), bundle_or_exe: "/Applications/Fuyu.app".to_owned(), ..editor() };
    assert_eq!(gate_act(&mut store, &refs, &gate(Some(&own)), &generation, "@e1", 2_000), Err(ComputerErrorCode::RestrictedApp));

    let stopped = ActGate { stopped: true, ..gate(Some(&window)) };
    assert_eq!(gate_act(&mut store, &refs, &stopped, &generation, "@e1", 2_000), Err(ComputerErrorCode::NoPermission));
    assert_eq!(store.audit()[0].outcome, SystemControlAuditOutcome::Stopped);
    assert_eq!(gate_act(&mut store, &refs, &gate(None), &generation, "@e1", 2_000), Err(ComputerErrorCode::WindowGone));
    assert_eq!(store.audit()[0].outcome, SystemControlAuditOutcome::Failed);
}

#[test]
fn stale_refs_are_reported_after_the_rate_and_grant_checks() {
    let (_dir, mut store) = store();
    store.set_scope(PLUGIN, SystemControlScope::Computer, true, 1_000).expect("grant");
    let window = editor();
    let (mut refs, generation) = refs_for(&window);
    assert_eq!(gate_act(&mut store, &refs, &gate(Some(&window)), &generation, "@e2", 2_000), Err(ComputerErrorCode::StaleRef));
    assert_eq!(gate_act(&mut store, &refs, &gate(Some(&window)), "g999", "@e1", 2_000), Err(ComputerErrorCode::StaleRef));
    refs.record(PLUGIN, &window, &[]);
    assert_eq!(gate_act(&mut store, &refs, &gate(Some(&window)), &generation, "@e1", 2_000), Err(ComputerErrorCode::StaleRef));
}

#[test]
fn act_is_limited_to_twenty_calls_per_ten_seconds_without_touching_other_buckets() {
    let (_dir, mut store) = store();
    store.set_scope(PLUGIN, SystemControlScope::Computer, true, 1_000).expect("grant");
    let window = editor();
    let (refs, generation) = refs_for(&window);
    for offset in 0..COMPUTER_RATE_LIMIT_MAX {
        assert!(gate_act(&mut store, &refs, &gate(Some(&window)), &generation, "@e1", 10_000 + offset as i64).is_ok());
    }
    assert_eq!(gate_act(&mut store, &refs, &gate(Some(&window)), &generation, "@e1", 10_050), Err(ComputerErrorCode::RateLimited));
    assert_eq!(store.audit()[0].outcome, SystemControlAuditOutcome::RateLimited);
    assert!(gate_act(&mut store, &refs, &gate(Some(&window)), &generation, "@e1", 10_000 + RATE_LIMIT_WINDOW_MS + 100).is_ok());
}
