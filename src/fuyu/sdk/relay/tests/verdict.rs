use fuyu_relay::{Decision, Request, Verdict, approvable, decision};
use serde_json::{Value, json};

fn request(agent: &str, body: &Value) -> Request {
    Request {
        channel: "approval".to_owned(),
        args: vec![agent.to_owned()],
        wait: true,
        body: body.to_string().into_bytes(),
        ..Request::default()
    }
}

fn command() -> Value {
    json!({ "session_id": "s", "tool_name": "Bash", "tool_input": { "command": "ls" } })
}

fn said(agent: &str, body: &Value, verdict: Verdict) -> Option<Value> {
    match decision(&request(agent, body), verdict) {
        Decision::Answer(bytes) => Some(serde_json::from_slice(&bytes).unwrap()),
        Decision::HandBack => None,
    }
}

#[test]
fn every_agent_gets_its_own_words() {
    let allow = json!({ "hookSpecificOutput": {
        "hookEventName": "PermissionRequest", "decision": { "behavior": "allow" } } });
    let deny = json!({ "hookSpecificOutput": {
        "hookEventName": "PermissionRequest",
        "decision": { "behavior": "deny", "message": "Denied in Fuyu" } } });
    for agent in ["claudeCode", "codex", "workbuddy", "qoder", "codebuddy", "qwen", "zcode"] {
        assert_eq!(said(agent, &command(), Verdict::Allow), Some(allow.clone()), "{agent}");
        assert_eq!(said(agent, &command(), Verdict::Deny), Some(deny.clone()), "{agent}");
        assert_eq!(said(agent, &command(), Verdict::HandBack), None, "{agent}");
    }
    for agent in ["trae", "traeCn", "droid"] {
        let permission = |verdict| said(agent, &command(), verdict).unwrap()["hookSpecificOutput"].clone();
        assert_eq!(permission(Verdict::Allow)["permissionDecision"], "allow");
        assert_eq!(permission(Verdict::Deny)["permissionDecision"], "deny");
        assert_eq!(permission(Verdict::HandBack)["permissionDecision"], "ask");
    }
    assert_eq!(said("dsh", &command(), Verdict::Allow).unwrap()["outcome"], "allowed-once");
    assert_eq!(said("dsh", &command(), Verdict::Deny).unwrap()["outcome"], "rejected");
    assert_eq!(said("copilot", &command(), Verdict::Allow), Some(json!({ "behavior": "allow" })));
    assert_eq!(said("copilot", &command(), Verdict::Deny).unwrap()["behavior"], "deny");
}

#[test]
fn an_allowed_plan_carries_its_text_back() {
    let plan = json!({ "session_id": "s", "tool_name": "ExitPlanMode", "tool_input": { "plan": "do it" } });
    let allowed = said("claudeCode", &plan, Verdict::Allow).unwrap();
    assert_eq!(allowed["hookSpecificOutput"]["decision"]["updatedInput"], json!({ "plan": "do it" }));
}

#[test]
fn what_no_card_may_answer_is_handed_back() {
    let question = json!({ "session_id": "s", "tool_name": "AskUserQuestion", "tool_input": {} });
    let nameless = json!({ "session_id": "s" });
    let mut asks_later = request("claudeCode", &command());
    asks_later.args.push("question".to_owned());
    for refused in [
        request("claudeCode", &question),
        request("claudeCode", &nameless),
        request("cursor", &command()),
        request("antigravity", &command()),
        request("someoneElse", &command()),
        Request { channel: "status".to_owned(), ..request("claudeCode", &command()) },
        Request { wait: false, ..request("claudeCode", &command()) },
        Request { body: b"not json".to_vec(), ..request("claudeCode", &command()) },
        asks_later,
    ] {
        assert!(!approvable(&refused), "{refused:?}");
        assert!(matches!(decision(&refused, Verdict::Allow), Decision::HandBack));
    }
}

#[test]
fn codex_reviewing_its_own_approvals_gets_no_card() {
    let path = std::env::temp_dir().join(format!("fuyu-relay-rollout-{}.jsonl", std::process::id()));
    let context = |policy: &str, reviewer: &str| {
        let payload = json!({ "approval_policy": policy, "approvals_reviewer": reviewer });
        format!("{}\n", json!({ "type": "turn_context", "payload": payload }))
    };
    let mut body = command();
    body["transcript_path"] = json!(path.to_string_lossy());
    for (rollout, shown) in [
        (context("on-request", "user"), true),
        (context("on-request", "auto_review"), false),
        (context("never", "user"), false),
        (context("never", "user") + &context("on-request", "user"), true),
    ] {
        std::fs::write(&path, rollout).unwrap();
        assert_eq!(approvable(&request("codex", &body)), shown);
        assert!(approvable(&request("claudeCode", &body)));
    }
    std::fs::remove_file(&path).unwrap();
}
