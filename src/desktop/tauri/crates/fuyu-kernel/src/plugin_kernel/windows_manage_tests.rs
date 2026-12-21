use std::{
    fs,
    io::ErrorKind,
    path::PathBuf,
    sync::atomic::{AtomicU64, Ordering},
    time::{SystemTime, UNIX_EPOCH},
};

use super::super::system_control_grants::{GrantStore, SystemControlAuditOutcome, SystemControlScope};
use super::{check_gate, Gate, GateError, WindowsRates, READ_RATE_LIMIT_MAX, WRITE_RATE_LIMIT_MAX};

static COUNTER: AtomicU64 = AtomicU64::new(1);

struct TempGrantDir(PathBuf);

impl TempGrantDir {
    fn new() -> Self {
        let base = std::env::temp_dir();
        let _ = fs::create_dir_all(&base);
        let pid = std::process::id();
        loop {
            let stamp = SystemTime::now().duration_since(UNIX_EPOCH).unwrap_or_default().as_nanos();
            let seq = COUNTER.fetch_add(1, Ordering::Relaxed);
            let dir = base.join(format!("fuyu-windows-grants-{pid}-{stamp}-{seq}"));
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

const PLUGIN: &str = "@fuyu/window-snap";

fn gate(write: bool, restricted: bool) -> Gate<'static> {
    Gate { plugin_id: PLUGIN, restricted, write, action: if write { "snap" } else { "list" }, target: Some("Safari") }
}

#[test]
fn reads_and_writes_are_off_until_each_is_granted() {
    let (_dir, mut store) = store();
    let mut rates = WindowsRates::new();
    assert_eq!(check_gate(&mut store, &mut rates, &gate(false, false), 1), Err(GateError::PermissionDenied));
    assert_eq!(check_gate(&mut store, &mut rates, &gate(true, false), 2), Err(GateError::PermissionDenied));

    store.set_scope(PLUGIN, SystemControlScope::WindowsRead, true, 3).expect("grant read");
    assert_eq!(check_gate(&mut store, &mut rates, &gate(false, false), 4), Ok(()));
    assert_eq!(check_gate(&mut store, &mut rates, &gate(true, false), 5), Err(GateError::PermissionDenied));

    store.set_scope(PLUGIN, SystemControlScope::WindowsWrite, true, 6).expect("grant write");
    assert_eq!(check_gate(&mut store, &mut rates, &gate(true, false), 7), Ok(()));

    store.set_scope(PLUGIN, SystemControlScope::WindowsRead, false, 8).expect("revoke read");
    assert_eq!(check_gate(&mut store, &mut rates, &gate(true, false), 9), Err(GateError::PermissionDenied));
    assert_eq!(check_gate(&mut store, &mut rates, &gate(false, false), 10), Err(GateError::PermissionDenied));

    let audit = store.audit();
    let denied: Vec<_> = audit.iter().filter(|entry| entry.outcome == SystemControlAuditOutcome::Denied).collect();
    assert_eq!(denied.len(), 5);
    assert!(denied.iter().all(|entry| entry.target.as_deref() == Some("Safari")));
    assert!(denied.iter().any(|entry| entry.scope == SystemControlScope::WindowsWrite && entry.action == "snap"));
    assert!(denied.iter().any(|entry| entry.scope == SystemControlScope::WindowsRead && entry.action == "list"));
}

#[test]
fn restricted_hosts_are_refused_even_with_both_grants() {
    let (_dir, mut store) = store();
    let mut rates = WindowsRates::new();
    store.set_scope(PLUGIN, SystemControlScope::WindowsRead, true, 1).expect("grant read");
    store.set_scope(PLUGIN, SystemControlScope::WindowsWrite, true, 1).expect("grant write");
    assert_eq!(check_gate(&mut store, &mut rates, &gate(false, true), 2), Err(GateError::Forbidden));
    assert_eq!(check_gate(&mut store, &mut rates, &gate(true, true), 3), Err(GateError::Forbidden));
    assert!(store.audit().iter().all(|entry| entry.outcome == SystemControlAuditOutcome::Denied));
}

#[test]
fn reads_and_writes_have_separate_rate_windows() {
    let (_dir, mut store) = store();
    let mut rates = WindowsRates::new();
    store.set_scope(PLUGIN, SystemControlScope::WindowsRead, true, 1).expect("grant read");
    store.set_scope(PLUGIN, SystemControlScope::WindowsWrite, true, 1).expect("grant write");
    for at in 0..WRITE_RATE_LIMIT_MAX {
        assert_eq!(check_gate(&mut store, &mut rates, &gate(true, false), 100 + at as i64), Ok(()));
    }
    assert_eq!(check_gate(&mut store, &mut rates, &gate(true, false), 200), Err(GateError::RateLimited));
    for at in 0..READ_RATE_LIMIT_MAX {
        assert_eq!(check_gate(&mut store, &mut rates, &gate(false, false), 300 + at as i64), Ok(()));
    }
    assert_eq!(check_gate(&mut store, &mut rates, &gate(false, false), 400), Err(GateError::RateLimited));
    assert_eq!(check_gate(&mut store, &mut rates, &gate(true, false), 20_000), Ok(()));
    assert_eq!(
        store.audit().iter().filter(|entry| entry.outcome == SystemControlAuditOutcome::RateLimited).count(),
        2
    );
}
