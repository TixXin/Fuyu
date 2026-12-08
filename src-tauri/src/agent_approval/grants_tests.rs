use std::{
    fs,
    path::PathBuf,
    sync::atomic::{AtomicU64, Ordering},
};

use super::decision::Decision;
use super::grants::{
    authorize_grant_window, authorize_read_window, ApprovalGrantLevel, DecideCheckError, GrantStore,
    PluginApprovalAuditEntry, PluginApprovalAuditOutcome, AUDIT_LIMIT, RATE_LIMIT_MAX, RATE_LIMIT_WINDOW_MS,
};

static NEXT_TEMP: AtomicU64 = AtomicU64::new(1);

fn temp_grants_path() -> PathBuf {
    let seq = NEXT_TEMP.fetch_add(1, Ordering::Relaxed);
    std::env::temp_dir()
        .join(format!("fuyu-approval-grants-{}-{seq}", std::process::id()))
        .join("approval-plugin-grants.json")
}

#[test]
fn grants_default_empty_persist_and_clear_on_revoke_or_uninstall() {
    let path = temp_grants_path();
    let mut store = GrantStore::load(path.clone());
    assert!(store.list().is_empty());
    assert_eq!(store.level_of("@ann/guard"), None);

    let granted = store.set("@ann/guard", Some(ApprovalGrantLevel::DenyOnly), 1_000).unwrap().unwrap();
    assert_eq!(granted.plugin_id, "@ann/guard");
    assert_eq!(granted.level, ApprovalGrantLevel::DenyOnly);
    assert_eq!(granted.granted_at, 1_000);

    let reloaded = GrantStore::load(path.clone());
    assert_eq!(reloaded.level_of("@ann/guard"), Some(ApprovalGrantLevel::DenyOnly));
    assert_eq!(reloaded.list().len(), 1);

    store.set("@ann/guard", Some(ApprovalGrantLevel::AllowAndDeny), 2_000).unwrap();
    assert_eq!(GrantStore::load(path.clone()).level_of("@ann/guard"), Some(ApprovalGrantLevel::AllowAndDeny));

    assert!(store.clear("@ann/guard").unwrap());
    assert!(!store.clear("@ann/guard").unwrap());
    assert!(GrantStore::load(path.clone()).list().is_empty());

    assert!(store.set("../bad", Some(ApprovalGrantLevel::DenyOnly), 3_000).is_err());
    let _ = fs::remove_dir_all(path.parent().unwrap());
}

#[test]
fn deny_only_blocks_allow_with_not_permitted_and_records_audit() {
    let path = temp_grants_path();
    let mut store = GrantStore::load(path.clone());

    assert_eq!(
        store.check_decide("@ann/guard", Decision::Deny, 1, "claudeCode", "Bash", 1_000),
        Err(DecideCheckError::PermissionDenied)
    );

    store.set("@ann/guard", Some(ApprovalGrantLevel::DenyOnly), 1_000).unwrap();
    assert_eq!(
        store.check_decide("@ann/guard", Decision::Deny, 1, "claudeCode", "Bash", 1_100),
        Ok(ApprovalGrantLevel::DenyOnly)
    );
    assert_eq!(
        store.check_decide("@ann/guard", Decision::Allow, 2, "claudeCode", "Bash", 1_200),
        Err(DecideCheckError::NotPermitted)
    );

    let audit = store.audit();
    assert_eq!(audit.len(), 1);
    assert_eq!(audit[0].plugin_id, "@ann/guard");
    assert_eq!(audit[0].approval_id, 2);
    assert_eq!(audit[0].decision, Decision::Allow);
    assert_eq!(audit[0].outcome, PluginApprovalAuditOutcome::NotPermitted);

    let _ = fs::remove_dir_all(path.parent().unwrap());
}

#[test]
fn rate_limit_blocks_after_five_calls_in_ten_seconds_and_recovers_after_window() {
    let path = temp_grants_path();
    let mut store = GrantStore::load(path.clone());
    store.set("@ann/auto", Some(ApprovalGrantLevel::AllowAndDeny), 1_000).unwrap();
    store.set("@bob/other", Some(ApprovalGrantLevel::AllowAndDeny), 1_000).unwrap();

    for i in 0..RATE_LIMIT_MAX {
        let at = 10_000 + (i as i64) * 500;
        assert_eq!(
            store.check_decide("@ann/auto", Decision::Allow, i as u64 + 1, "claudeCode", "Bash", at),
            Ok(ApprovalGrantLevel::AllowAndDeny)
        );
    }

    assert_eq!(
        store.check_decide("@ann/auto", Decision::Allow, 99, "claudeCode", "Bash", 15_000),
        Err(DecideCheckError::RateLimited)
    );
    assert_eq!(
        store.check_decide("@bob/other", Decision::Allow, 100, "claudeCode", "Bash", 15_000),
        Ok(ApprovalGrantLevel::AllowAndDeny)
    );

    let audit = store.audit();
    assert_eq!(audit.len(), 1);
    assert_eq!(audit[0].plugin_id, "@ann/auto");
    assert_eq!(audit[0].approval_id, 99);
    assert_eq!(audit[0].outcome, PluginApprovalAuditOutcome::RateLimited);

    assert_eq!(
        store.check_decide("@ann/auto", Decision::Deny, 101, "claudeCode", "Bash", 10_000 + RATE_LIMIT_WINDOW_MS + 1),
        Ok(ApprovalGrantLevel::AllowAndDeny)
    );

    let _ = fs::remove_dir_all(path.parent().unwrap());
}

#[test]
fn audit_log_caps_at_limit_and_keeps_newest_first() {
    let path = temp_grants_path();
    let mut store = GrantStore::load(path.clone());
    for i in 0..(AUDIT_LIMIT + 10) {
        let outcome = match i % 3 {
            0 => PluginApprovalAuditOutcome::Allowed,
            1 => PluginApprovalAuditOutcome::Denied,
            _ => PluginApprovalAuditOutcome::Rejected,
        };
        store.record_audit(PluginApprovalAuditEntry {
            at: i as i64,
            plugin_id: "@ann/auto".into(),
            approval_id: i as u64,
            agent: "claudeCode".into(),
            tool_name: "Bash".into(),
            decision: Decision::Deny,
            outcome,
        });
    }
    let audit = store.audit();
    assert_eq!(audit.len(), AUDIT_LIMIT);
    assert_eq!(audit[0].approval_id, (AUDIT_LIMIT + 9) as u64);
    assert_eq!(audit.last().unwrap().approval_id, 10);
}

#[test]
fn window_authorization_allows_only_settings_to_grant_and_island_only_to_revoke() {
    assert!(authorize_grant_window("settings", true).is_ok());
    assert!(authorize_grant_window("settings", false).is_ok());
    assert!(authorize_grant_window("main", false).is_ok());
    assert!(authorize_grant_window("main", true).is_err());
    assert!(authorize_grant_window("plugin-window-1", true).is_err());
    assert!(authorize_grant_window("plugin-window-1", false).is_err());

    assert!(authorize_read_window("settings", false).is_ok());
    assert!(authorize_read_window("settings", true).is_ok());
    assert!(authorize_read_window("main", false).is_ok());
    assert!(authorize_read_window("main", true).is_err());
    assert!(authorize_read_window("plugin-window-1", false).is_err());
}

#[test]
fn plugin_decision_is_rejected_on_duplicate_and_emits_attribution_on_close() {
    use std::sync::{Arc, Mutex};
    use std::time::Duration;
    use serde_json::json;
    use super::decision::{Agent, HookInput, Kind};
    use super::queue::{CloseReason, DecidedBy, Outcome};
    use super::server::{new_shared, ApprovalEvent};

    let events = Arc::new(Mutex::new(Vec::new()));
    let log = Arc::clone(&events);
    let shared = new_shared(Duration::from_secs(5), Arc::new(move |event| log.lock().unwrap().push(event)));
    shared.set_enabled(true);
    let input = HookInput::parse(&json!({
        "session_id": "s1",
        "cwd": "E:\\p",
        "tool_name": "Bash",
        "tool_input": { "command": "echo ok" }
    }).to_string().into_bytes()).unwrap();
    let request = shared.offer(Agent::ClaudeCode, input).unwrap();
    assert_eq!(request.kind, Kind::Permission);

    let plugin_outcome = Outcome {
        decision: Decision::Allow,
        message: None,
        answers: None,
        decided_by: DecidedBy::Plugin { plugin_id: "@ann/auto".into(), display_name: "Auto Guard".into() },
    };
    shared.decide(request.id, plugin_outcome.clone()).unwrap();
    let second = shared.decide(request.id, Outcome::user(Decision::Deny, None, None));
    assert!(second.is_err());

    shared.close(request.id, CloseReason::Decided);
    let captured = events.lock().unwrap();
    let closed = captured.iter().find_map(|event| match event {
        ApprovalEvent::Closed { id, reason, decision, decided_by, request } => Some((*id, *reason, *decision, decided_by.clone(), request.clone())),
        _ => None,
    }).unwrap();
    assert_eq!(closed.0, request.id);
    assert_eq!(closed.1, CloseReason::Decided);
    assert_eq!(closed.2, Some(Decision::Allow));
    assert_eq!(closed.3, Some(DecidedBy::Plugin { plugin_id: "@ann/auto".into(), display_name: "Auto Guard".into() }));
    assert_eq!(closed.4.unwrap().tool_name, "Bash");
}
