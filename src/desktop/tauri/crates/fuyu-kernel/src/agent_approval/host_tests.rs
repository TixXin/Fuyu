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
    question::{HostApprovalQuestion, HostApprovalQuestionOption},
    queue::{ApprovalRequest, CloseReason, DecidedBy, Outcome},
    server::{listen, new_shared, ApprovalEvent},
    session_allow::{SessionAllow, SessionAllowKind, SessionAllowSummary},
    tests::{raw_request, send, TOKEN},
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
    let scoped = SessionAllow {
        id: "rule:Bash(ls)".into(),
        kind: SessionAllowKind::CommandExact,
        summary: SessionAllowSummary {
            zh_cn: "本会话里再次运行 ls".into(),
            en: "Running ls again in this session".into(),
        },
        rule: Some("Bash(ls)".into()),
        updates: json!([]),
    };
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
        session_allow: Some(scoped.clone()),
        questions: None,
    };
    let item = HostApprovalItem::from_request(&request);
    assert!(item.can_decide);
    assert_eq!(item.agent, "claudeCode");
    assert_eq!(item.kind, "permission");
    assert_eq!(item.remote_host.as_deref(), Some("prod"));
    assert_eq!(item.session_allow, Some(scoped));
    let encoded = serde_json::to_value(&item).unwrap();
    assert!(encoded.get("agentId").is_none());
    assert!(encoded.get("permissionSuggestions").is_none());
    assert_eq!(encoded["sessionAllow"]["id"], "rule:Bash(ls)");

    let no_scope = ApprovalRequest { session_allow: None, ..request.clone() };
    assert!(serde_json::to_value(HostApprovalItem::from_request(&no_scope)).unwrap().get("sessionAllow").is_none());

    let cursor = ApprovalRequest { agent: Agent::Cursor, ..request.clone() };
    let cursor_item = HostApprovalItem::from_request(&cursor);
    assert!(!cursor_item.can_decide);
    assert!(cursor_item.session_allow.is_none());

    let question_unparsed = ApprovalRequest { kind: Kind::Question, ..request.clone() };
    let unparsed_item = HostApprovalItem::from_request(&question_unparsed);
    assert!(!unparsed_item.can_decide);
    assert!(unparsed_item.session_allow.is_none());
    assert!(unparsed_item.questions.is_none());

    let structured = vec![HostApprovalQuestion {
        question: "Next?".into(),
        raw_question: "Next?".into(),
        header: Some("Step".into()),
        multi_select: false,
        allow_custom: true,
        options: vec![HostApprovalQuestionOption { label: "Ship".into(), raw_label: "Ship".into(), description: Some("Now".into()) }],
    }];
    let question_ready = ApprovalRequest { kind: Kind::Question, questions: Some(structured.clone()), ..request };
    let ready_item = HostApprovalItem::from_request(&question_ready);
    assert!(ready_item.can_decide);
    assert!(ready_item.session_allow.is_none());
    assert_eq!(ready_item.questions, Some(structured));
}

#[test]
fn decide_enforces_grants_two_tier_levels_rate_limit_duplicates_and_kinds() {
    let events = Arc::new(Mutex::new(Vec::<ApprovalEvent>::new()));
    let sink = Arc::clone(&events);
    let shared = new_shared(Duration::from_secs(30), Arc::new(move |event| sink.lock().unwrap().push(event)));
    shared.set_enabled(true);
    let mut store = temp_store("decide");

    let call = |shared: &crate::agent_approval::server::Shared, store: &mut GrantStore, id: u64, decision: &str, message: Option<String>, now_ms: i64| {
        decide_in(
            shared,
            store,
            DecideInput {
                plugin_id: "@ann/guard",
                display_name: "Guard",
                id,
                decision,
                message,
                session_allow_id: None,
                answers: None,
                now_ms,
            },
        )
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
        session_allow: None,
        questions: None,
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
    notify_event(&ApprovalEvent::Closed {
        id: 3,
        reason: CloseReason::Decided,
        decision: Some(Decision::AllowSession),
        decided_by: Some(DecidedBy::Plugin { plugin_id: "@fuyu/mobile-bridge".into(), display_name: "Phone".into() }),
        request: None,
    });
    TEST_EVENTS.with(|events| {
        let list = events.borrow();
        assert_eq!(list.len(), 4);
        assert_eq!(list[0].0, HOST_ARRIVED_EVENT);
        assert_eq!(list[0].1["approval"]["id"], 1);
        assert_eq!(list[1].0, HOST_CLOSED_EVENT);
        assert_eq!(list[1].1["decision"], "allow");
        assert_eq!(list[1].1["decidedBy"]["kind"], "plugin");
        assert_eq!(list[1].1["decidedBy"]["pluginId"], "@ann/guard");
        assert_eq!(list[2].0, HOST_CLOSED_EVENT);
        assert_eq!(list[2].1["decision"], "deny");
        assert_eq!(list[2].1["decidedBy"]["kind"], "user");
        assert_eq!(list[3].0, HOST_CLOSED_EVENT);
        assert_eq!(list[3].1["decision"], "allowSession");
        assert_eq!(list[3].1["decidedBy"]["pluginId"], "@fuyu/mobile-bridge");
    });

    on_host_disconnected(10);
    assert!(!WATCHING.load(std::sync::atomic::Ordering::SeqCst));
    let _ = Outcome::user(Decision::Allow, None, None);
}

fn scoped_input(session_id: &str, rule_content: &str) -> HookInput {
    HookInput::parse(
        &json!({
            "session_id": session_id,
            "cwd": "/repo",
            "tool_name": "Bash",
            "tool_input": { "command": "npm test" },
            "permission_suggestions": [{
                "type": "addRules",
                "rules": [{ "toolName": "Bash", "ruleContent": rule_content }],
                "behavior": "allow",
                "destination": "localSettings"
            }]
        })
        .to_string()
        .into_bytes(),
    )
    .unwrap()
}

#[test]
fn session_allow_enforces_third_tier_grant_keeps_request_waiting_on_scope_mismatch_and_answers_hook() {
    let events = Arc::new(Mutex::new(Vec::<ApprovalEvent>::new()));
    let sink = Arc::clone(&events);
    let (shared, port) = listen(
        0,
        TOKEN.into(),
        Duration::from_secs(30),
        Arc::new(move |event| sink.lock().unwrap().push(event)),
    )
    .unwrap();
    shared.set_enabled(true);
    let mut store = temp_store("session-allow");

    let body = json!({
        "session_id": "s-live",
        "cwd": "/repo",
        "hook_event_name": "PermissionRequest",
        "tool_name": "Bash",
        "tool_input": { "command": "npm test" },
        "permission_suggestions": [{
            "type": "addRules",
            "rules": [{ "toolName": "Bash", "ruleContent": "git add *" }],
            "behavior": "allow",
            "destination": "localSettings"
        }]
    })
    .to_string();
    let req_wire = raw_request(port, "/claude/permission-request", TOKEN, "", &body);
    let waiting_hook = std::thread::spawn(move || send(port, &req_wire));
    let deadline = std::time::Instant::now() + Duration::from_secs(5);
    while shared.pending().is_empty() {
        assert!(std::time::Instant::now() < deadline, "timed out waiting for hook request");
        std::thread::sleep(Duration::from_millis(15));
    }
    let active = shared.pending()[0].clone();
    assert_eq!(
        active.session_allow.as_ref().map(|item| item.id.as_str()),
        Some("rule:Bash(git add *)")
    );

    store.set("@fuyu/mobile-bridge", Some(ApprovalGrantLevel::AllowAndDeny), 1_000).unwrap();
    let tier2_err = decide_in(
        &shared,
        &mut store,
        DecideInput {
            plugin_id: "@fuyu/mobile-bridge",
            display_name: "Phone",
            id: active.id,
            decision: "allowSession",
            message: None,
            session_allow_id: Some("rule:Bash(git add *)".into()),
            answers: None,
            now_ms: 1_100,
        },
    )
    .unwrap_err();
    assert_eq!(tier2_err.code, "not-permitted");
    assert_eq!(store.audit()[0].outcome, PluginApprovalAuditOutcome::NotPermitted);
    assert_eq!(store.audit()[0].scope.as_deref(), Some("Bash(git add *)"));
    assert_eq!(shared.find_shown(active.id).map(|(_, decided)| decided), Some(false));

    store.set("@fuyu/mobile-bridge", Some(ApprovalGrantLevel::AllowSessionAndDeny), 1_200).unwrap();

    let missing_scope = decide_in(
        &shared,
        &mut store,
        DecideInput {
            plugin_id: "@fuyu/mobile-bridge",
            display_name: "Phone",
            id: active.id,
            decision: "allowSession",
            message: None,
            session_allow_id: None,
            answers: None,
            now_ms: 1_250,
        },
    )
    .unwrap_err();
    assert_eq!(missing_scope.code, "bad-params");

    let stray_scope = decide_in(
        &shared,
        &mut store,
        DecideInput {
            plugin_id: "@fuyu/mobile-bridge",
            display_name: "Phone",
            id: active.id,
            decision: "allow",
            message: None,
            session_allow_id: Some("rule:Bash(git add *)".into()),
            answers: None,
            now_ms: 1_260,
        },
    )
    .unwrap_err();
    assert_eq!(stray_scope.code, "bad-params");

    let mismatch = decide_in(
        &shared,
        &mut store,
        DecideInput {
            plugin_id: "@fuyu/mobile-bridge",
            display_name: "Phone",
            id: active.id,
            decision: "allowSession",
            message: None,
            session_allow_id: Some("rule:Bash(cargo test *)".into()),
            answers: None,
            now_ms: 1_300,
        },
    )
    .unwrap_err();
    assert_eq!(mismatch.code, "scope-mismatch");
    assert_eq!(store.audit()[0].outcome, PluginApprovalAuditOutcome::Rejected);
    assert_eq!(store.audit()[0].scope.as_deref(), Some("rule:Bash(cargo test *)"));
    assert_eq!(shared.pending().len(), 1);
    assert_eq!(shared.find_shown(active.id).map(|(_, decided)| decided), Some(false));

    let unscoped = shared.offer(Agent::Codex, scoped_input("s-codex", "git add *")).unwrap();
    assert!(unscoped.session_allow.is_none());
    let codex_mismatch = decide_in(
        &shared,
        &mut store,
        DecideInput {
            plugin_id: "@fuyu/mobile-bridge",
            display_name: "Phone",
            id: unscoped.id,
            decision: "allowSession",
            message: None,
            session_allow_id: Some("rule:Bash(git add *)".into()),
            answers: None,
            now_ms: 1_350,
        },
    )
    .unwrap_err();
    assert_eq!(codex_mismatch.code, "scope-mismatch");
    assert_eq!(shared.find_shown(unscoped.id).map(|(_, decided)| decided), Some(false));

    let accepted = decide_in(
        &shared,
        &mut store,
        DecideInput {
            plugin_id: "@fuyu/mobile-bridge",
            display_name: "Phone",
            id: active.id,
            decision: "allowSession",
            message: None,
            session_allow_id: Some("rule:Bash(git add *)".into()),
            answers: None,
            now_ms: 1_400,
        },
    )
    .unwrap();
    assert!(accepted.accepted);
    assert_eq!(accepted.decision, "allowSession");
    assert_eq!(store.audit()[0].outcome, PluginApprovalAuditOutcome::Allowed);
    assert_eq!(store.audit()[0].decision, Decision::AllowSession);
    assert_eq!(store.audit()[0].scope.as_deref(), Some("Bash(git add *)"));

    let (status, hook_reply) = waiting_hook.join().unwrap();
    assert_eq!(status, 200);
    let parsed: serde_json::Value = serde_json::from_str(&hook_reply).unwrap();
    assert_eq!(parsed["hookSpecificOutput"]["decision"]["behavior"], "allow");
    assert_eq!(
        parsed["hookSpecificOutput"]["decision"]["updatedPermissions"],
        json!([{
            "type": "addRules",
            "rules": [{ "toolName": "Bash", "ruleContent": "git add *" }],
            "behavior": "allow",
            "destination": "session"
        }])
    );
}

#[test]
fn concurrent_decide_attempts_on_the_same_request_succeed_at_most_once() {
    let shared = new_shared(Duration::from_secs(30), Arc::new(|_| {}));
    shared.set_enabled(true);
    let store = Arc::new(Mutex::new(temp_store("concurrent")));
    store
        .lock()
        .unwrap()
        .set("@fuyu/mobile-bridge", Some(ApprovalGrantLevel::AllowSessionAndDeny), 1_000)
        .unwrap();

    for round in 0..16 {
        let req = shared
            .offer(Agent::ClaudeCode, scoped_input(&format!("s-race-{round}"), "git add *"))
            .unwrap();
        let barrier = Arc::new(std::sync::Barrier::new(3));
        let mut handles = Vec::new();

        {
            let shared = Arc::clone(&shared);
            let store = Arc::clone(&store);
            let barrier = Arc::clone(&barrier);
            let id = req.id;
            handles.push(std::thread::spawn(move || {
                barrier.wait();
                let mut guard = store.lock().unwrap();
                decide_in(
                    &shared,
                    &mut guard,
                    DecideInput {
                        plugin_id: "@fuyu/mobile-bridge",
                        display_name: "Phone A",
                        id,
                        decision: "allowSession",
                        message: None,
                        session_allow_id: Some("rule:Bash(git add *)".into()),
                        answers: None,
                        now_ms: 20_000 + round * 10_000,
                    },
                )
                .map(|_| "plugin-session")
                .map_err(|err| err.code)
            }));
        }

        {
            let shared = Arc::clone(&shared);
            let store = Arc::clone(&store);
            let barrier = Arc::clone(&barrier);
            let id = req.id;
            handles.push(std::thread::spawn(move || {
                barrier.wait();
                let mut guard = store.lock().unwrap();
                decide_in(
                    &shared,
                    &mut guard,
                    DecideInput {
                        plugin_id: "@fuyu/mobile-bridge",
                        display_name: "Phone B",
                        id,
                        decision: "deny",
                        message: None,
                        session_allow_id: None,
                        answers: None,
                        now_ms: 20_001 + round * 10_000,
                    },
                )
                .map(|_| "plugin-deny")
                .map_err(|err| err.code)
            }));
        }

        {
            let shared = Arc::clone(&shared);
            let barrier = Arc::clone(&barrier);
            let id = req.id;
            handles.push(std::thread::spawn(move || {
                barrier.wait();
                shared
                    .decide_typed(id, Outcome::user(Decision::Allow, None, None))
                    .map(|()| "user-allow")
                    .map_err(|_| "already-decided")
            }));
        }

        let outcomes: Vec<Result<&str, &str>> = handles.into_iter().map(|h| h.join().unwrap()).collect();
        let winners = outcomes.iter().filter(|res| res.is_ok()).count();
        let losers: Vec<&str> = outcomes.iter().filter_map(|res| res.err()).collect();
        assert_eq!(winners, 1, "round {round}: {outcomes:?}");
        assert_eq!(losers, vec!["already-decided", "already-decided"], "round {round}: {outcomes:?}");
    }
}

#[test]
fn a_request_settled_in_the_terminal_takes_no_late_answer() {
    let shared = new_shared(Duration::from_secs(5), Arc::new(|_| {}));
    shared.set_enabled(true);
    let mut store = temp_store("late");
    store.set("@fuyu/mobile-bridge", Some(ApprovalGrantLevel::AllowSessionAndDeny), 1).unwrap();
    for (round, decision) in ["allowSession", "allow"].into_iter().enumerate() {
        let item = shared.offer(Agent::ClaudeCode, scoped_input(&format!("s-{round}"), "git add *")).unwrap();
        shared.close_elsewhere(item.id);
        let late = decide_in(
            &shared,
            &mut store,
            DecideInput {
                plugin_id: "@fuyu/mobile-bridge",
                display_name: "Phone",
                id: item.id,
                decision,
                message: None,
                session_allow_id: (decision == "allowSession").then(|| "rule:Bash(git add *)".into()),
                answers: None,
                now_ms: 2,
            },
        )
        .unwrap_err();
        assert_eq!(late.code, "not-found");
        assert!(shared.decide(item.id, Outcome::user(Decision::Allow, None, None)).is_err());
        assert_eq!(shared.wait_for(item.id), (None, CloseReason::AnsweredElsewhere));
    }
}

#[test]
fn the_audit_shortens_long_commands_and_unmatched_scopes() {
    let shared = new_shared(Duration::from_secs(5), Arc::new(|_| {}));
    shared.set_enabled(true);
    let mut store = temp_store("audit-scope");
    store.set("@fuyu/mobile-bridge", Some(ApprovalGrantLevel::AllowSessionAndDeny), 1).unwrap();
    let command = "cargo test --workspace --all-targets --all-features";
    let item = shared.offer(Agent::ClaudeCode, scoped_input("s", command)).unwrap();
    let mut call = |scope: String, now_ms: i64| {
        let result = decide_in(
            &shared,
            &mut store,
            DecideInput {
                plugin_id: "@fuyu/mobile-bridge",
                display_name: "Phone",
                id: item.id,
                decision: "allowSession",
                message: None,
                session_allow_id: Some(scope),
                answers: None,
                now_ms,
            },
        );
        (result.is_ok(), store.audit()[0].scope.clone().unwrap())
    };
    let (accepted, unmatched) = call("rule:Bash(curl -H 'Authorization: Bearer sk-secret-123' https://example.com)".into(), 2);
    assert!(!accepted && !unmatched.contains("sk-secret"), "{unmatched}");
    let (accepted, matched) = call(format!("rule:Bash({command})"), 3);
    assert!(accepted && matched.starts_with("Bash(cargo test") && !matched.contains("--all-features"), "{matched}");
    assert_ne!(matched, unmatched);
}
