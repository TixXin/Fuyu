use std::time::{Duration, Instant};

use serde_json::json;

use super::*;
use crate::agent_approval::{
    decision::Kind,
    queue::Queue,
    server::new_shared,
};

fn input(agent: &str) -> SubmitInput {
    SubmitInput {
        plugin_id: "@ann/agy-approval".into(),
        display_name: " Agy approval ".into(),
        agent: agent.into(),
        session_id: "conv-1".into(),
        cwd: Some("/repo".into()),
        tool_name: "run_command".into(),
        tool_input: json!({ "CommandLine": "rm -rf build" }),
    }
}

#[test]
fn prepare_only_takes_agents_without_an_approval_hook() {
    let (agent, hook, by) = prepare(input("antigravity")).unwrap();
    assert_eq!(agent, Agent::Antigravity);
    assert_eq!((hook.session_id.as_str(), hook.tool_name.as_str(), hook.cwd.as_deref()), ("conv-1", "run_command", Some("/repo")));
    assert_eq!(by, SubmittedBy { plugin_id: "@ann/agy-approval".into(), display_name: "Agy approval".into() });
    for spoofed in ["claudeCode", "codex", "cursor", "nobody"] {
        assert_eq!(prepare(input(spoofed)).unwrap_err().code, "unsupported-agent");
    }
    assert!(crate::agent_approval::decision::route("/antigravity/submitted").is_none());
}

#[test]
fn prepare_rejects_bad_fields() {
    let blank_plugin = SubmitInput { plugin_id: " ".into(), ..input("antigravity") };
    assert_eq!(prepare(blank_plugin).unwrap_err().code, "forbidden");
    let blank_session = SubmitInput { session_id: "\n".into(), ..input("antigravity") };
    assert_eq!(prepare(blank_session).unwrap_err().code, "bad-params");
    let long_tool = SubmitInput { tool_name: "x".repeat(300), ..input("antigravity") };
    assert_eq!(prepare(long_tool).unwrap_err().code, "bad-params");
    let huge = SubmitInput { tool_input: json!({ "CommandLine": "x".repeat(20_000) }), ..input("antigravity") };
    assert_eq!(prepare(huge).unwrap_err().code, "bad-params");
    let unnamed = SubmitInput { display_name: String::new(), ..input("antigravity") };
    assert_eq!(prepare(unnamed).unwrap().2.display_name, "@ann/agy-approval");
}

#[test]
fn limiter_caps_open_approvals_and_bursts_per_plugin() {
    let mut limiter = Limiter::new();
    let t0 = Instant::now();
    for id in 1..=4 {
        limiter.admit("a", t0).unwrap();
        limiter.opened("a", id);
    }
    assert_eq!(limiter.admit("a", t0).unwrap_err().code, "rate-limited");
    limiter.admit("b", t0).unwrap();
    limiter.closed(1);
    for _ in 0..6 {
        limiter.admit("a", t0).unwrap();
    }
    assert_eq!(limiter.admit("a", t0).unwrap_err().code, "rate-limited");
    limiter.admit("a", t0 + Duration::from_secs(11)).unwrap();
}

#[test]
fn verdict_maps_every_close_to_allow_deny_or_ask() {
    let user = |decision| Outcome::user(decision, Some("no".into()), None);
    assert_eq!(verdict(Some(&user(Decision::Allow)), CloseReason::Decided), ("allow", None));
    assert_eq!(verdict(Some(&user(Decision::AllowAlways)), CloseReason::Decided), ("allow", None));
    assert_eq!(verdict(Some(&user(Decision::AllowSession)), CloseReason::Decided), ("ask", None));
    assert_eq!(verdict(Some(&user(Decision::Deny)), CloseReason::Decided), ("deny", Some("no".into())));
    assert_eq!(verdict(Some(&user(Decision::Terminal)), CloseReason::Decided), ("ask", None));
    assert_eq!(verdict(None, CloseReason::Timeout), ("ask", None));
    assert_eq!(verdict(Some(&user(Decision::Allow)), CloseReason::Shutdown), ("ask", None));
    let payload = settled_payload(9, "@ann/agy-approval", Some(&user(Decision::Deny)), CloseReason::Decided);
    assert_eq!(payload, json!({ "id": 9, "pluginId": "@ann/agy-approval", "decision": "deny", "reason": "decided", "message": "no" }));
    assert_eq!(settled_payload(3, "p", None, CloseReason::HandedBack)["decision"], "ask");
}

#[test]
fn submitted_requests_carry_their_plugin_and_wait_like_hook_requests() {
    let mut queue = Queue::default();
    let (agent, hook, by) = prepare(input("antigravity")).unwrap();
    let (request, shown) = queue.push_from(agent, Kind::Permission, hook, 1, Some(by.clone()));
    assert!(shown);
    assert_eq!(request.submitted_by, Some(by));
    let encoded = serde_json::to_value(&request).unwrap();
    assert_eq!(encoded["agent"], "antigravity");
    assert_eq!(encoded["submittedBy"], json!({ "pluginId": "@ann/agy-approval", "displayName": "Agy approval" }));
    assert!(Agent::Antigravity.lacks_waiting_event());

    let shared = new_shared(Duration::from_secs(5), std::sync::Arc::new(|_| {}));
    shared.set_enabled(true);
    let (agent, hook, by) = prepare(input("antigravity")).unwrap();
    let offered = shared.offer_from(agent, hook, Some(by)).unwrap();
    shared.decide(offered.id, Outcome::user(Decision::Allow, None, None)).unwrap();
    let (outcome, reason) = shared.wait_for(offered.id);
    assert_eq!(verdict(outcome.as_ref(), reason), ("allow", None));
}
