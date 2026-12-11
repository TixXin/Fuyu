use std::fs;

use super::{
    GlobalSub, HostPointerRegionSpec, MonitorState, TrackedRegion, MIN_THROTTLE_MS,
};
use crate::plugin_kernel::pointer_grants::{
    authorize_grant_window, authorize_read_window, is_sensitive_app, PointerAuditOutcome,
    PointerGrantStore, PointerScope,
};

fn temp_grants_path(tag: &str) -> std::path::PathBuf {
    let dir = std::env::temp_dir().join(format!(
        "fuyu-pointer-grants-{tag}-{}",
        std::process::id()
    ));
    let _ = fs::remove_dir_all(&dir);
    dir.join("pointer-plugin-grants.json")
}

#[test]
fn pointer_grant_store_persists_per_scope_and_audits() {
    let path = temp_grants_path("persist");
    let mut store = PointerGrantStore::load(path.clone());
    assert!(!store.has_scope("@alice/hover", PointerScope::Region));
    assert!(!store.has_scope("@alice/hover", PointerScope::Global));

    let updated = store
        .set_scope("@alice/hover", PointerScope::Region, true, 1000)
        .expect("grant region")
        .expect("grant record");
    assert_eq!(updated.scopes, vec![PointerScope::Region]);
    assert_eq!(store.scopes_of("@alice/hover"), [true, false]);

    store
        .set_scope("@alice/hover", PointerScope::Global, true, 2000)
        .expect("grant global");
    let reloaded = PointerGrantStore::load(path.clone());
    assert_eq!(reloaded.scopes_of("@alice/hover"), [true, true]);

    store
        .set_scope("@alice/hover", PointerScope::Global, false, 3000)
        .expect("revoke global");
    assert_eq!(store.scopes_of("@alice/hover"), [true, false]);
    assert_eq!(
        store.audit().first().map(|entry| entry.outcome),
        Some(PointerAuditOutcome::Revoked)
    );

    assert!(store.clear("@alice/hover", 4000).expect("clear"));
    assert_eq!(store.scopes_of("@alice/hover"), [false, false]);
    let _ = fs::remove_dir_all(path.parent().expect("parent"));
}

#[test]
fn pointer_grant_window_authorization_locks_grants_to_settings() {
    assert!(authorize_grant_window("settings", true).is_ok());
    assert!(authorize_grant_window("settings", false).is_ok());
    assert!(authorize_grant_window("main", true).is_err());
    assert!(authorize_grant_window("main", false).is_ok());
    assert!(authorize_grant_window("desktop-widgets-0", true).is_err());
    assert!(authorize_grant_window("desktop-widgets-0", false).is_ok());
    assert!(authorize_grant_window("plugin-window-1", true).is_err());
    assert!(authorize_grant_window("plugin-window-1", false).is_err());

    assert!(authorize_read_window("settings", true).is_ok());
    assert!(authorize_read_window("main", true).is_err());
    assert!(authorize_read_window("main", false).is_ok());
    assert!(authorize_read_window("plugin-window-1", false).is_err());
}

#[test]
fn sensitive_app_blacklist_catches_password_managers_and_auth_prompts() {
    assert!(is_sensitive_app(Some("1Password"), Some("1Password.exe")));
    assert!(is_sensitive_app(Some("Bitwarden"), None));
    assert!(is_sensitive_app(Some("KeePassXC"), None));
    assert!(is_sensitive_app(Some("SecurityAgent"), None));
    assert!(is_sensitive_app(Some("consent"), Some("consent.exe")));
    assert!(!is_sensitive_app(Some("Code"), Some("Code.exe")));
    assert!(!is_sensitive_app(Some("Finder"), None));
}

#[test]
fn region_tracker_enforces_enter_and_leave_debounce() {
    let mut region = TrackedRegion::from_spec(HostPointerRegionSpec {
        id: "dock".into(),
        x: 100.0,
        y: 200.0,
        width: 80.0,
        height: 40.0,
        enter_delay_ms: Some(120),
        leave_delay_ms: Some(200),
    })
    .expect("valid region");

    assert_eq!(region.step(120.0, 210.0, 1000), None);
    assert_eq!(region.step(120.0, 210.0, 1100), None);
    assert_eq!(region.step(120.0, 210.0, 1120), Some(true));
    assert_eq!(region.step(120.0, 210.0, 1200), None);

    assert_eq!(region.step(10.0, 10.0, 1300), None);
    assert_eq!(region.step(10.0, 10.0, 1450), None);
    assert_eq!(region.step(10.0, 10.0, 1500), Some(false));
}

#[test]
fn monitor_state_throttles_global_moves_and_pauses_on_sensitive_focus() {
    let mut state = MonitorState::default();
    state.globals.insert(
        "@alice/cursor".into(),
        GlobalSub {
            throttle_ms: MIN_THROTTLE_MS,
            last_sent_ms: 0,
            last_point: None,
        },
    );

    let first = state.step(Some((100.0, 100.0)), 1000, None);
    assert_eq!(first.len(), 1);
    assert_eq!(first[0]["kind"], "move");

    let too_soon = state.step(Some((120.0, 100.0)), 1010, None);
    assert!(too_soon.is_empty());

    let next = state.step(Some((120.0, 100.0)), 1040, None);
    assert_eq!(next.len(), 1);
    assert_eq!(next[0]["data"]["x"], 120.0);

    let paused = state.step(Some((140.0, 100.0)), 1100, Some("sensitive-app"));
    assert_eq!(paused.len(), 1);
    assert_eq!(paused[0]["kind"], "paused");
    assert_eq!(paused[0]["data"]["paused"], true);
    assert_eq!(paused[0]["data"]["reason"], "sensitive-app");

    let silent = state.step(Some((160.0, 100.0)), 1200, Some("sensitive-app"));
    assert!(silent.is_empty());

    let resumed = state.step(Some((180.0, 100.0)), 1300, None);
    assert_eq!(resumed.len(), 2);
    assert_eq!(resumed[0]["kind"], "paused");
    assert_eq!(resumed[0]["data"]["paused"], false);
    assert_eq!(resumed[1]["kind"], "move");
}
