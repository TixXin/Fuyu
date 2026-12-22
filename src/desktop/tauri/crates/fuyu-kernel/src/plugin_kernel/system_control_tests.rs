use std::{
    fs,
    io::ErrorKind,
    path::PathBuf,
    sync::atomic::{AtomicU64, Ordering},
    time::{SystemTime, UNIX_EPOCH},
};

use super::{
    authorize_grant_window, authorize_read_window, GrantStore, RateBucket,
    SystemControlAuditOutcome, SystemControlScope, WriteCheckError, CONTINUOUS_RATE_LIMIT_MAX,
    DISCRETE_RATE_LIMIT_MAX, TRIM_COOLDOWN_MS,
};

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
            let dir = base.join(format!("fuyu-sys-grants-{pid}-{stamp}-{seq}"));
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
fn grants_default_denied_persist_and_revoke_cleanly() {
    let dir = TempGrantDir::new();
    let path = dir.grants_path();
    let mut store = GrantStore::load(path.clone());
    assert!(!store.has_scope("@alice/panel", SystemControlScope::Audio));
    assert_eq!(store.scopes_of("@alice/panel"), [false, false, false, false, false, false, false]);

    let updated = store
        .set_scope("@alice/panel", SystemControlScope::Audio, true, 1000)
        .expect("grant audio")
        .expect("present");
    assert_eq!(updated.scopes, vec![SystemControlScope::Audio]);
    store
        .set_scope("@alice/panel", SystemControlScope::Power, true, 2000)
        .expect("grant power");

    let reloaded = GrantStore::load(path.clone());
    assert_eq!(reloaded.scopes_of("@alice/panel"), [true, false, true, false, false, false, false]);
    assert_eq!(reloaded.list().len(), 1);

    let mut reloaded = reloaded;
    reloaded
        .set_scope("@alice/panel", SystemControlScope::Audio, false, 3000)
        .expect("revoke audio");
    assert_eq!(reloaded.scopes_of("@alice/panel"), [false, false, true, false, false, false, false]);

    assert!(reloaded.clear("@alice/panel").expect("clear all"));
    assert_eq!(reloaded.list().len(), 0);
}

#[test]
fn write_checks_enforce_grants_rate_limits_and_trim_cooldown() {
    let dir = TempGrantDir::new();
    let mut store = GrantStore::load(dir.grants_path());

    assert_eq!(
        store.check_write("@alice/panel", SystemControlScope::Audio, "setVolume", RateBucket::Continuous, 1000),
        Err(WriteCheckError::PermissionDenied)
    );
    assert_eq!(store.audit().first().map(|e| e.outcome), Some(SystemControlAuditOutcome::Denied));

    store.set_scope("@alice/panel", SystemControlScope::Audio, true, 1000).expect("grant audio");
    for i in 0..CONTINUOUS_RATE_LIMIT_MAX {
        assert_eq!(
            store.check_write("@alice/panel", SystemControlScope::Audio, "setVolume", RateBucket::Continuous, 2000 + i as i64),
            Ok(())
        );
    }
    assert_eq!(
        store.check_write("@alice/panel", SystemControlScope::Audio, "setVolume", RateBucket::Continuous, 2100),
        Err(WriteCheckError::RateLimited)
    );

    store.set_scope("@alice/panel", SystemControlScope::Apps, true, 1000).expect("grant apps");
    for i in 0..DISCRETE_RATE_LIMIT_MAX {
        assert_eq!(
            store.check_write("@alice/panel", SystemControlScope::Apps, "launchApp", RateBucket::Discrete, 5000 + i as i64),
            Ok(())
        );
    }
    assert_eq!(
        store.check_write("@alice/panel", SystemControlScope::Apps, "launchApp", RateBucket::Discrete, 5100),
        Err(WriteCheckError::RateLimited)
    );

    assert_eq!(
        store.check_write("@alice/panel", SystemControlScope::Apps, "trimMemoryApps", RateBucket::TrimMemory, 20_000),
        Ok(())
    );
    assert_eq!(
        store.check_write("@alice/panel", SystemControlScope::Apps, "trimMemoryApps", RateBucket::TrimMemory, 20_000 + TRIM_COOLDOWN_MS - 1),
        Err(WriteCheckError::RateLimited)
    );
    assert_eq!(
        store.check_write("@alice/panel", SystemControlScope::Apps, "trimMemoryApps", RateBucket::TrimMemory, 20_000 + TRIM_COOLDOWN_MS),
        Ok(())
    );
}

#[test]
fn window_authorization_blocks_plugin_windows_and_non_settings_grants() {
    assert!(authorize_grant_window("settings", true).is_ok());
    assert!(authorize_grant_window("settings", false).is_ok());
    assert!(authorize_grant_window("main", true).is_err());
    assert!(authorize_grant_window("main", false).is_ok());
    assert!(authorize_grant_window("desktop-widgets", true).is_err());
    assert!(authorize_grant_window("desktop-widgets", false).is_ok());
    assert!(authorize_grant_window("desktop-widgets-primary", false).is_ok());
    assert!(authorize_grant_window("plugin-window-1", true).is_err());
    assert!(authorize_grant_window("plugin-window-1", false).is_err());

    assert!(authorize_read_window("settings", true).is_ok());
    assert!(authorize_read_window("main", true).is_err());
    assert!(authorize_read_window("main", false).is_ok());
    assert!(authorize_read_window("desktop-widgets", false).is_ok());
    assert!(authorize_read_window("plugin-window-1", false).is_err());
}

#[test]
fn transcript_grant_is_stored_as_agents_transcript_and_survives_reload() {
    let dir = TempGrantDir::new();
    let path = dir.grants_path();
    let mut store = GrantStore::load(path.clone());
    assert!(!store.has_scope("@bob/notes", SystemControlScope::AgentsTranscript));
    store
        .set_scope("@bob/notes", SystemControlScope::AgentsTranscript, true, 1_000)
        .unwrap();
    assert!(fs::read_to_string(&path).unwrap().contains("\"agents-transcript\""));
    let reloaded = GrantStore::load(path);
    assert!(reloaded.has_scope("@bob/notes", SystemControlScope::AgentsTranscript));
    assert!(!reloaded.has_scope("@bob/notes", SystemControlScope::Computer));
}

#[test]
fn clipboard_read_grant_is_stored_as_clipboard_read_and_survives_reload() {
    let dir = TempGrantDir::new();
    let path = dir.grants_path();
    let mut store = GrantStore::load(path.clone());
    assert!(!store.has_scope("@bob/notes", SystemControlScope::ClipboardRead));
    store
        .set_scope("@bob/notes", SystemControlScope::ClipboardRead, true, 1_000)
        .unwrap();
    assert!(fs::read_to_string(&path).unwrap().contains("\"clipboard-read\""));
    let reloaded = GrantStore::load(path);
    assert!(reloaded.has_scope("@bob/notes", SystemControlScope::ClipboardRead));
    assert!(!reloaded.has_scope("@bob/notes", SystemControlScope::AgentsTranscript));
}
