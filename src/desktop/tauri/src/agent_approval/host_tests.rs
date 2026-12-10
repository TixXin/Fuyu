use std::{
    sync::{Arc, Mutex},
    time::Duration,
};

use serde_json::json;

use super::{
    decide_in, notify_event, on_host_disconnected, set_watching_for_connection, DecideInput, HostApprovalItem,
    HOST_ARRIVED_EVENT, HOST_CLOSED_EVENT, TEST_EVENTS, WATCHING, WATCH_TEST_LOCK,
};
use crate::agent_approval::{
    decision::{Agent, Decision, HookInput, Kind},
    grants::{ApprovalGrantLevel, GrantStore, PluginApprovalAuditOutcome},
    queue::{ApprovalRequest, CloseReason, DecidedBy, Outcome},
    server::{new_shared, ApprovalEvent},
};

fn temp_store(name: &str) -> GrantStore {
    let dir = std::env::temp_dir().join(format!("fuyu-approval-host-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    GrantStore::load(dir.join("approval-plugin-grants.json"))
}

fn sample_input(session_id: &str, tool_name: &str) -> HookInput {
    HookInput::parse(
        &json!({
            "session_id": session_id,
            "cwd": "/repo",
            "tool_name": tool_name,
            "tool_input": { "command": "echo hi" },
            "permission_suggestions": [{ "type": "addRules" }],
            "agent_id": "secret-agent-id"
        })
        .to_string()
        .into_bytes(),
    )
    .unwrap()
}

#[test]
fn host_approval_item_hides_internal_fields_and_sets_can_decide_rules() {
    let request = ApprovalRequest {
        id: 7,
        agent: Agent::ClaudeCode,
        kind: Kind::Permission,
        session_id: "s1".into(),
        cwd: Some("/repo".into()),
        tool_name: "Bash".into(),
        tool_input: json!({ "command": "ls" }),
        permission_suggestions: Some(json!([{ "behavior": "allow" }])),
        received_at: 100,
        agent_id: Some("sub-1".into()),
        remote_host: Some("prod".into()),
        submitted_by: None,
    };
    let item = HostApprovalItem::from_request(&request);
    assert!(item.can_decide);
    assert_eq!(item.agent, "claudeCode");
    assert_eq!(item.kind, "permission");
    assert_eq!(item.remote_host.as_deref(), Some("prod"));
    let encoded = serde_json::to_value(&item).unwrap();
    assert!(encoded.get("agentId").is_none());
    assert!(encoded.get("permissionSuggestions").is_none());

    let cursor = ApprovalRequest { agent: Agent::Cursor, ..request.clone() };
    assert!(!HostApprovalItem::from_request(&cursor).can_decide);

    let question = ApprovalRequest { kind: Kind::Question, ..request };
    assert!(!HostApprovalItem::from_request(&question).can_decide);
}

#[test]
fn decide_enforces_grants_two_tier_levels_rate_limit_duplicates_and_kinds() {
    let events = Arc::new(Mutex::new(Vec::<ApprovalEvent>::new()));
    let sink = Arc::clone(&events);
    let shared = new_shared(Duration::from_secs(30), Arc::new(move |event| sink.lock().unwrap().push(event)));
    shared.set_enabled(true);
    let mut store = temp_store("decide");

    let call = |shared: &crate::agent_approval::server::Shared, store: &mut GrantStore, id: u64, decision: &str, message: Option<String>, now_ms: i64| {
        decide_in(shared, store, DecideInput { plugin_id: "@ann/guard", display_name: "Guard", id, decision, message, now_ms })
    };

    let first = shared.offer(Agent::ClaudeCode, sample_input("s1", "Bash")).unwrap();
    let denied = call(&shared, &mut store, first.id, "deny", None, 1_000).unwrap_err();
    assert_eq!(denied.code, "permission-denied");

    store.set("@ann/guard", Some(ApprovalGrantLevel::DenyOnly), 1_000).unwrap();
    let not_permitted = call(&shared, &mut store, first.id, "allow", None, 1_100).unwrap_err();
    assert_eq!(not_permitted.code, "not-permitted");
    assert_eq!(store.audit()[0].outcome, PluginApprovalAuditOutcome::NotPermitted);

    let bad_decision = call(&shared, &mut store, first.id, "allowAlways", None, 1_150).unwrap_err();
    assert_eq!(bad_decision.code, "bad-params");

    let long_msg = "x".repeat(501);
    let too_long = call(&shared, &mut store, first.id, "deny", Some(long_msg), 1_160).unwrap_err();
    assert_eq!(too_long.code, "bad-params");

    let ok = call(&shared, &mut store, first.id, "deny", Some("blocked\n\x07".into()), 1_200).unwrap();
    assert!(ok.accepted);
    assert_eq!(ok.decision, "deny");
    assert_eq!(store.audit()[0].outcome, PluginApprovalAuditOutcome::Denied);

    let dup = call(&shared, &mut store, first.id, "deny", None, 1_300).unwrap_err();
    assert_eq!(dup.code, "already-decided");

    let cursor = shared.offer(Agent::Cursor, sample_input("s-cursor", "Shell")).unwrap();
    let unsupported = call(&shared, &mut store, cursor.id, "deny", None, 1_400).unwrap_err();
    assert_eq!(unsupported.code, "unsupported-kind");

    let missing = call(&shared, &mut store, 9999, "deny", None, 1_500).unwrap_err();
    assert_eq!(missing.code, "not-found");

    store.set("@ann/guard", Some(ApprovalGrantLevel::AllowAndDeny), 2_000).unwrap();
    for idx in 0..4 {
        let req = shared.offer(Agent::ClaudeCode, sample_input(&format!("s-rate-{idx}"), "Bash")).unwrap();
        let res = call(&shared, &mut store, req.id, "allow", None, 2_000 + idx * 100).unwrap();
        assert_eq!(res.decision, "allow");
    }
    let sixth = shared.offer(Agent::ClaudeCode, sample_input("s-rate-6", "Bash")).unwrap();
    let limited = call(&shared, &mut store, sixth.id, "allow", None, 2_500).unwrap_err();
    assert_eq!(limited.code, "rate-limited");
    assert_eq!(store.audit()[0].outcome, PluginApprovalAuditOutcome::RateLimited);
}

#[test]
fn host_watching_gates_event_forwarding_respects_seq_and_stops_on_disconnect() {
    let _guard = WATCH_TEST_LOCK.lock().unwrap();
    TEST_EVENTS.with(|events| events.borrow_mut().clear());
    set_watching_for_connection(false, None, None);

    let req = ApprovalRequest {
        id: 1,
        agent: Agent::ClaudeCode,
        kind: Kind::Permission,
        session_id: "s1".into(),
        cwd: None,
        tool_name: "Bash".into(),
        tool_input: json!({ "command": "pwd" }),
        permission_suggestions: None,
        received_at: 10,
        agent_id: None,
        remote_host: None,
        submitted_by: None,
    };
    notify_event(&ApprovalEvent::Requested(req.clone()));
    TEST_EVENTS.with(|events| assert!(events.borrow().is_empty()));

    assert!(set_watching_for_connection(true, Some(10), Some(5)));
    assert!(WATCHING.load(std::sync::atomic::Ordering::SeqCst));
    set_watching_for_connection(false, Some(10), Some(4));
    assert!(WATCHING.load(std::sync::atomic::Ordering::SeqCst));

    notify_event(&ApprovalEvent::Requested(req.clone()));
    notify_event(&ApprovalEvent::Closed {
        id: 1,
        reason: CloseReason::Decided,
        decision: Some(Decision::Allow),
        decided_by: Some(DecidedBy::Plugin { plugin_id: "@ann/guard".into(), display_name: "Guard".into() }),
        request: Some(req),
    });
    notify_event(&ApprovalEvent::Closed {
        id: 2,
        reason: CloseReason::Decided,
        decision: Some(Decision::Deny),
        decided_by: Some(DecidedBy::User),
        request: None,
    });
    TEST_EVENTS.with(|events| {
        let list = events.borrow();
        assert_eq!(list.len(), 3);
        assert_eq!(list[0].0, HOST_ARRIVED_EVENT);
        assert_eq!(list[0].1["approval"]["id"], 1);
        assert_eq!(list[1].0, HOST_CLOSED_EVENT);
        assert_eq!(list[1].1["decision"], "allow");
        assert_eq!(list[1].1["decidedBy"]["kind"], "plugin");
        assert_eq!(list[1].1["decidedBy"]["pluginId"], "@ann/guard");
        assert_eq!(list[2].0, HOST_CLOSED_EVENT);
        assert_eq!(list[2].1["decision"], "deny");
        assert_eq!(list[2].1["decidedBy"]["kind"], "user");
    });

    on_host_disconnected(10);
    assert!(!WATCHING.load(std::sync::atomic::Ordering::SeqCst));
    let _ = Outcome::user(Decision::Allow, None, None);
}
