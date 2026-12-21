use std::{
    fs,
    io::ErrorKind,
    path::PathBuf,
    sync::atomic::{AtomicU64, Ordering},
    time::{SystemTime, UNIX_EPOCH},
};

use super::super::selection_grants::{
    authorize_grant_window, authorize_read_window, GrantStore, ReadCheckError, SelectionAuditOutcome, RATE_LIMIT_MAX,
    RATE_LIMIT_WINDOW_MS,
};
use super::{check_error, truncate, MAX_CHARS};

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
            let dir = base.join(format!("fuyu-selection-grants-{pid}-{stamp}-{seq}"));
            match fs::create_dir(&dir) {
                Ok(()) => return Self(dir),
                Err(error) if error.kind() == ErrorKind::AlreadyExists => continue,
                Err(error) => panic!("failed to create temp grants dir {}: {error}", dir.display()),
            }
        }
    }

    fn grants_path(&self) -> PathBuf {
        self.0.join("grants.json")
    }
}

impl Drop for TempGrantDir {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

#[test]
fn reading_is_refused_until_the_user_grants_it_and_the_refusal_is_recorded() {
    let dir = TempGrantDir::new();
    let mut store = GrantStore::load(dir.grants_path());
    assert!(!store.is_granted("@alice/ask"));
    assert_eq!(store.check_read("@alice/ask", 1_000), Err(ReadCheckError::PermissionDenied));
    let audit = store.audit();
    assert_eq!(audit.len(), 1);
    assert_eq!((audit[0].plugin_id.as_str(), audit[0].outcome), ("@alice/ask", SelectionAuditOutcome::Denied));
    assert_eq!(check_error(ReadCheckError::PermissionDenied).code, "permission-denied");
    assert_eq!(check_error(ReadCheckError::RateLimited).code, "rate-limited");
}

#[test]
fn grants_persist_and_revoking_refuses_again() {
    let dir = TempGrantDir::new();
    let path = dir.grants_path();
    let mut store = GrantStore::load(path.clone());
    let granted = store.set("@alice/ask", true, 2_000).expect("grant").expect("present");
    assert_eq!((granted.plugin_id.as_str(), granted.updated_at), ("@alice/ask", 2_000));
    assert!(store.check_read("@alice/ask", 2_100).is_ok());

    let reloaded = GrantStore::load(path.clone());
    assert!(reloaded.is_granted("@alice/ask"));
    assert!(!reloaded.is_granted("@bob/other"));

    assert_eq!(store.set("@alice/ask", false, 3_000).expect("revoke"), None);
    assert_eq!(store.check_read("@alice/ask", 3_100), Err(ReadCheckError::PermissionDenied));
    store.set("@alice/ask", true, 4_000).expect("grant again");
    assert!(store.clear("@alice/ask").expect("clear"));
    assert!(!store.clear("@alice/ask").expect("clear twice"));
    assert!(!GrantStore::load(path).is_granted("@alice/ask"));
    assert!(store.set("../escape", true, 5_000).is_err());
}

#[test]
fn reads_are_rate_limited_per_plugin_within_the_window() {
    let dir = TempGrantDir::new();
    let mut store = GrantStore::load(dir.grants_path());
    store.set("@alice/ask", true, 0).expect("grant alice");
    store.set("@bob/ask", true, 0).expect("grant bob");
    for index in 0..RATE_LIMIT_MAX {
        assert!(store.check_read("@alice/ask", 1_000 + index as i64).is_ok());
    }
    assert_eq!(store.check_read("@alice/ask", 2_000), Err(ReadCheckError::RateLimited));
    assert!(store.check_read("@bob/ask", 2_000).is_ok());
    assert!(store.check_read("@alice/ask", 1_000 + RATE_LIMIT_WINDOW_MS + 1).is_ok());
    assert_eq!(store.audit()[0].outcome, SelectionAuditOutcome::RateLimited);
}

#[test]
fn only_settings_grants_and_the_island_may_only_revoke() {
    assert!(authorize_grant_window("settings", true).is_ok());
    assert!(authorize_grant_window("main", false).is_ok());
    assert!(authorize_grant_window("main", true).is_err());
    assert!(authorize_grant_window("plugin-window-1", false).is_err());
    assert!(authorize_read_window("settings").is_ok());
    assert!(authorize_read_window("plugin-window-1").is_err());
}

#[test]
fn long_selections_are_cut_at_the_limit_on_a_character_boundary() {
    let (short, cut) = truncate("选中".to_owned());
    assert_eq!((short.as_str(), cut), ("选中", false));
    let long = "字".repeat(MAX_CHARS + 5);
    let (text, cut) = truncate(long);
    assert!(cut);
    assert_eq!(text.chars().count(), MAX_CHARS);
}
