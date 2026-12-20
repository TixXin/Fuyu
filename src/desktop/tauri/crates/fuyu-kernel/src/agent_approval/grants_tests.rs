use std::{
    fs,
    path::PathBuf,
    sync::atomic::{AtomicU64, Ordering},
};

use super::decision::Decision;
use super::grants::{
    authorize_grant_window, authorize_read_window, ApprovalGrantLevel, DecideCheck, DecideCheckError, GrantStore,
    PluginApprovalAuditEntry, PluginApprovalAuditOutcome, AUDIT_LIMIT, RATE_LIMIT_MAX, RATE_LIMIT_WINDOW_MS,
};

fn check(
    store: &mut GrantStore,
    plugin_id: &str,
    decision: Decision,
    approval_id: u64,
    scope: Option<String>,
    now_ms: i64,
) -> Result<ApprovalGrantLevel, DecideCheckError> {
    store.check_decide(DecideCheck {
        plugin_id,
        decision,
        approval_id,
        agent: "claudeCode",
        tool_name: "Bash",
        scope,
        now_ms,
    })
}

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
        check(&mut store, "@ann/guard", Decision::Deny, 1, None, 1_000),
        Err(DecideCheckError::PermissionDenied)
    );

    store.set("@ann/guard", Some(ApprovalGrantLevel::DenyOnly), 1_000).unwrap();
    assert_eq!(
        check(&mut store, "@ann/guard", Decision::Deny, 1, None, 1_100),
        Ok(ApprovalGrantLevel::DenyOnly)
    );
    assert_eq!(
        check(&mut store, "@ann/guard", Decision::Allow, 2, None, 1_200),
        Err(DecideCheckError::NotPermitted)
    );
    assert_eq!(
        check(&mut store, "@ann/guard", Decision::Answer, 3, None, 1_250),
        Err(DecideCheckError::NotPermitted)
    );

    let audit = store.audit();
    assert_eq!(audit.len(), 2);
    assert_eq!(audit[0].plugin_id, "@ann/guard");
    assert_eq!(audit[0].approval_id, 3);
    assert_eq!(audit[0].decision, Decision::Answer);
    assert_eq!(audit[0].outcome, PluginApprovalAuditOutcome::NotPermitted);
    assert_eq!(audit[1].approval_id, 2);
    assert_eq!(audit[1].decision, Decision::Allow);
    assert_eq!(audit[1].outcome, PluginApprovalAuditOutcome::NotPermitted);

    store.set("@ann/guard", Some(ApprovalGrantLevel::AllowAndDeny), 1_300).unwrap();
    assert_eq!(
        check(&mut store, "@ann/guard", Decision::Answer, 4, None, 1_350),
        Ok(ApprovalGrantLevel::AllowAndDeny)
    );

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
            check(&mut store, "@ann/auto", Decision::Allow, i as u64 + 1, None, at),
            Ok(ApprovalGrantLevel::AllowAndDeny)
        );
    }

    assert_eq!(
        check(&mut store, "@ann/auto", Decision::Allow, 99, None, 15_000),
        Err(DecideCheckError::RateLimited)
    );
    assert_eq!(
        check(&mut store, "@bob/other", Decision::Allow, 100, None, 15_000),
        Ok(ApprovalGrantLevel::AllowAndDeny)
    );

    let audit = store.audit();
    assert_eq!(audit.len(), 1);
    assert_eq!(audit[0].plugin_id, "@ann/auto");
    assert_eq!(audit[0].approval_id, 99);
    assert_eq!(audit[0].outcome, PluginApprovalAuditOutcome::RateLimited);

    assert_eq!(
        check(&mut store, "@ann/auto", Decision::Deny, 101, None, 10_000 + RATE_LIMIT_WINDOW_MS + 1),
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
            scope: None,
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

    let plugin_outcome = Outcome::plugin(Decision::Allow, None, "@ann/auto".into(), "Auto Guard".into());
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

#[test]
fn reading_legacy_grants_file_preserves_two_tiers_never_auto_upgrades_and_drops_unknown_levels_strictly() {
    let path = temp_grants_path();
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(
        &path,
        r#"{
            "version": 1,
            "grants": {
                "@ann/blocker": { "level": "deny-only", "grantedAt": 100 },
                "@fuyu/mobile-bridge": { "level": "allow-and-deny", "grantedAt": 200 },
                "@future/super": { "level": "allow-project-and-deny", "grantedAt": 300 },
                "@broken/num": { "level": 99, "grantedAt": 400 }
            }
        }"#,
    )
    .unwrap();

    let mut store = GrantStore::load(path.clone());
    assert_eq!(store.level_of("@ann/blocker"), Some(ApprovalGrantLevel::DenyOnly));
    assert_eq!(store.level_of("@fuyu/mobile-bridge"), Some(ApprovalGrantLevel::AllowAndDeny));
    assert_eq!(store.level_of("@future/super"), None);
    assert_eq!(store.level_of("@broken/num"), None);

    assert_eq!(
        check(
            &mut store,
            "@fuyu/mobile-bridge",
            Decision::AllowSession,
            7,
            Some("Bash(npm test:*)".into()),
            500,
        ),
        Err(DecideCheckError::NotPermitted)
    );
    assert_eq!(store.audit()[0].outcome, PluginApprovalAuditOutcome::NotPermitted);
    assert_eq!(store.audit()[0].scope.as_deref(), Some("Bash(npm test:*)"));
    assert_eq!(
        check(&mut store, "@future/super", Decision::Deny, 8, None, 600),
        Err(DecideCheckError::PermissionDenied)
    );

    store.set("@fuyu/mobile-bridge", Some(ApprovalGrantLevel::AllowSessionAndDeny), 700).unwrap();
    let reloaded = GrantStore::load(path.clone());
    assert_eq!(reloaded.level_of("@fuyu/mobile-bridge"), Some(ApprovalGrantLevel::AllowSessionAndDeny));
    assert_eq!(reloaded.level_of("@ann/blocker"), Some(ApprovalGrantLevel::DenyOnly));

    let _ = fs::remove_dir_all(path.parent().unwrap());
}

#[test]
fn a_failed_write_never_raises_a_level_and_never_keeps_a_revoked_one() {
    let path = temp_grants_path();
    let block = || {
        fs::remove_file(&path).unwrap();
        fs::create_dir_all(path.join("block")).unwrap();
    };
    let mut store = GrantStore::load(path.clone());
    store.set("a", Some(ApprovalGrantLevel::DenyOnly), 1).unwrap();
    block();
    assert!(store.set("a", Some(ApprovalGrantLevel::AllowSessionAndDeny), 2).is_err());
    assert_eq!(store.level_of("a"), Some(ApprovalGrantLevel::DenyOnly));
    assert!(store.set("new", Some(ApprovalGrantLevel::DenyOnly), 2).is_err());
    assert_eq!(store.level_of("new"), None);

    fs::remove_dir_all(&path).unwrap();
    store.set("a", Some(ApprovalGrantLevel::AllowSessionAndDeny), 3).unwrap();
    block();
    assert!(store.set("a", Some(ApprovalGrantLevel::DenyOnly), 4).is_err());
    assert_eq!(store.level_of("a"), Some(ApprovalGrantLevel::DenyOnly));
    assert!(store.set("a", None, 5).is_err());
    assert_eq!(store.level_of("a"), None);

    fs::remove_dir_all(&path).unwrap();
    store.set("a", Some(ApprovalGrantLevel::AllowAndDeny), 6).unwrap();
    block();
    assert!(store.clear("a").is_err());
    assert_eq!(store.level_of("a"), None);
    let _ = fs::remove_dir_all(path.parent().unwrap());
}
