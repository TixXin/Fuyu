use serde_json::json;

use super::{extract_questions, validate_answers, HostApprovalQuestion, HostApprovalQuestionOption, MAX_ANSWER_CHARS};
use crate::agent_approval::decision::{Agent, Answers, Kind};

#[test]
fn extracts_normalized_questions_only_for_supported_question_agents() {
    let input = json!({
        "questions": [
            {
                "question": "Which database?",
                "header": "DB",
                "multiSelect": false,
                "options": [
                    { "label": "Postgres", "description": "Relational" },
                    { "label": "SQLite", "description": "" }
                ]
            },
            {
                "question": "Which checks?",
                "header": "",
                "multiple": true,
                "custom": false,
                "options": [
                    { "label": "lint" },
                    { "label": "test" }
                ]
            }
        ]
    });
    for agent in [Agent::ClaudeCode, Agent::Opencode, Agent::Mimo, Agent::Zcode] {
        let extracted = extract_questions(agent, Kind::Question, &input).unwrap();
        assert_eq!(extracted.len(), 2, "{agent:?}");
        assert_eq!(extracted[0].header.as_deref(), Some("DB"));
        assert!(!extracted[0].multi_select);
        assert!(extracted[0].allow_custom);
        assert_eq!(extracted[0].options[0].description.as_deref(), Some("Relational"));
        assert_eq!(extracted[0].options[1].description, None);
        assert_eq!(extracted[1].header, None);
        assert!(extracted[1].multi_select);
        assert!(!extracted[1].allow_custom);
    }
    assert_eq!(extract_questions(Agent::Codex, Kind::Question, &input), None);
    assert_eq!(extract_questions(Agent::Cursor, Kind::Question, &input), None);
    assert_eq!(extract_questions(Agent::ClaudeCode, Kind::Permission, &input), None);
}

#[test]
fn rejects_empty_duplicate_or_unanswerable_question_payloads() {
    assert_eq!(extract_questions(Agent::ClaudeCode, Kind::Question, &json!({})), None);
    assert_eq!(extract_questions(Agent::ClaudeCode, Kind::Question, &json!({ "questions": [] })), None);
    assert_eq!(
        extract_questions(
            Agent::ClaudeCode,
            Kind::Question,
            &json!({ "questions": [{ "question": "Same?", "options": [] }, { "question": "Same?", "options": [] }] })
        ),
        None
    );
    assert_eq!(
        extract_questions(
            Agent::Opencode,
            Kind::Question,
            &json!({ "questions": [{ "question": "Pick one", "custom": false, "options": [] }] })
        ),
        None
    );
}

#[test]
fn validates_single_multi_custom_and_rejects_partial_unknown_or_disallowed_custom_answers() {
    let questions = vec![
        HostApprovalQuestion {
            question: "DB?".into(),
            header: Some("DB".into()),
            multi_select: false,
            allow_custom: false,
            options: vec![
                HostApprovalQuestionOption { label: "Postgres".into(), description: None },
                HostApprovalQuestionOption { label: "SQLite".into(), description: None },
            ],
        },
        HostApprovalQuestion {
            question: "Checks?".into(),
            header: None,
            multi_select: true,
            allow_custom: false,
            options: vec![
                HostApprovalQuestionOption { label: "lint".into(), description: None },
                HostApprovalQuestionOption { label: "test".into(), description: None },
                HostApprovalQuestionOption { label: "build".into(), description: None },
            ],
        },
        HostApprovalQuestion {
            question: "Notes?".into(),
            header: None,
            multi_select: false,
            allow_custom: true,
            options: vec![],
        },
    ];

    let valid: Answers = [
        ("DB?".into(), "SQLite".into()),
        ("Checks?".into(), "build, lint".into()),
        ("Notes?".into(), "  keep\tschema\nplease\x07  ".into()),
    ]
    .into();
    let cleaned = validate_answers(&questions, &valid).unwrap();
    assert_eq!(cleaned.get("DB?").map(String::as_str), Some("SQLite"));
    assert_eq!(cleaned.get("Checks?").map(String::as_str), Some("lint, build"));
    assert_eq!(cleaned.get("Notes?").map(String::as_str), Some("keep schema please"));

    let mut partial = valid.clone();
    partial.remove("Notes?");
    assert!(validate_answers(&questions, &partial).is_err());

    let mut extra = valid.clone();
    extra.insert("Other?".into(), "x".into());
    assert!(validate_answers(&questions, &extra).is_err());

    let mut custom_blocked = valid.clone();
    custom_blocked.insert("DB?".into(), "MySQL".into());
    assert!(validate_answers(&questions, &custom_blocked).is_err());

    let mut multi_blocked = valid.clone();
    multi_blocked.insert("Checks?".into(), "lint, deploy".into());
    assert!(validate_answers(&questions, &multi_blocked).is_err());

    let mut empty_custom = valid.clone();
    empty_custom.insert("Notes?".into(), " \n\t\x00 ".into());
    assert!(validate_answers(&questions, &empty_custom).is_err());

    let mut too_long = valid.clone();
    too_long.insert("Notes?".into(), "a".repeat(MAX_ANSWER_CHARS + 1));
    assert!(validate_answers(&questions, &too_long).is_err());
}

#[test]
fn question_answering_enforces_grants_validation_and_answers_claude_zcode_and_opencode_hooks() {
    use std::{
        sync::{Arc, Mutex},
        time::Duration,
    };
    use crate::agent_approval::{
        decision::Decision,
        grants::{ApprovalGrantLevel, GrantStore, PluginApprovalAuditOutcome},
        host::{decide_in, DecideInput, HostApprovalItem},
        server::{listen, ApprovalEvent},
        tests::{raw_request, send, TOKEN},
    };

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
    let dir = std::env::temp_dir().join(format!("fuyu-question-host-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let mut store = GrantStore::load(dir.join("approval-plugin-grants.json"));

    let claude_body = json!({
        "session_id": "s-q-claude",
        "cwd": "/repo",
        "tool_name": "AskUserQuestion",
        "tool_input": {
            "questions": [
                {
                    "question": "Which route?",
                    "header": "Routing",
                    "multiSelect": false,
                    "options": [
                        { "label": "Keep old", "description": "Safe" },
                        { "label": "Migrate all", "description": "Clean" }
                    ]
                },
                {
                    "question": "Checks?",
                    "header": "CI",
                    "multiSelect": true,
                    "custom": false,
                    "options": [
                        { "label": "lint", "description": "" },
                        { "label": "test", "description": "" }
                    ]
                }
            ]
        }
    })
    .to_string();

    let wire = raw_request(port, "/claude/ask-user-question", TOKEN, "", &claude_body);
    let waiting = std::thread::spawn(move || send(port, &wire));
    let deadline = std::time::Instant::now() + Duration::from_secs(5);
    while shared.pending().is_empty() {
        assert!(std::time::Instant::now() < deadline);
        std::thread::sleep(Duration::from_millis(15));
    }
    let active = shared.pending()[0].clone();
    let item = HostApprovalItem::from_request(&active);
    assert!(item.can_decide);
    assert_eq!(item.questions.as_ref().map(Vec::len), Some(2));
    assert!(!item.questions.as_ref().unwrap()[1].allow_custom);

    let full_answers: Answers = [
        ("Which route?".into(), "Use hybrid".into()),
        ("Checks?".into(), "test, lint".into()),
    ]
    .into();

    let no_grant = decide_in(
        &shared,
        &mut store,
        DecideInput {
            plugin_id: "@fuyu/mobile-bridge",
            display_name: "Phone",
            id: active.id,
            decision: "answer",
            message: None,
            session_allow_id: None,
            answers: Some(full_answers.clone()),
            now_ms: 1_000,
        },
    )
    .unwrap_err();
    assert_eq!(no_grant.code, "permission-denied");

    store.set("@fuyu/mobile-bridge", Some(ApprovalGrantLevel::DenyOnly), 1_050).unwrap();
    let deny_only = decide_in(
        &shared,
        &mut store,
        DecideInput {
            plugin_id: "@fuyu/mobile-bridge",
            display_name: "Phone",
            id: active.id,
            decision: "answer",
            message: None,
            session_allow_id: None,
            answers: Some(full_answers.clone()),
            now_ms: 1_100,
        },
    )
    .unwrap_err();
    assert_eq!(deny_only.code, "not-permitted");
    assert_eq!(store.audit()[0].decision, Decision::Answer);
    assert_eq!(store.audit()[0].outcome, PluginApprovalAuditOutcome::NotPermitted);

    store.set("@fuyu/mobile-bridge", Some(ApprovalGrantLevel::AllowAndDeny), 1_200).unwrap();

    let partial: Answers = [("Which route?".into(), "Keep old".into())].into();
    assert_eq!(
        decide_in(
            &shared,
            &mut store,
            DecideInput {
                plugin_id: "@fuyu/mobile-bridge",
                display_name: "Phone",
                id: active.id,
                decision: "answer",
                message: None,
                session_allow_id: None,
                answers: Some(partial),
                now_ms: 1_210,
            },
        )
        .unwrap_err()
        .code,
        "bad-params"
    );

    let custom_blocked: Answers = [
        ("Which route?".into(), "Keep old".into()),
        ("Checks?".into(), "custom".into()),
    ]
    .into();
    assert_eq!(
        decide_in(
            &shared,
            &mut store,
            DecideInput {
                plugin_id: "@fuyu/mobile-bridge",
                display_name: "Phone",
                id: active.id,
                decision: "answer",
                message: None,
                session_allow_id: None,
                answers: Some(custom_blocked),
                now_ms: 1_220,
            },
        )
        .unwrap_err()
        .code,
        "bad-params"
    );

    assert_eq!(
        decide_in(
            &shared,
            &mut store,
            DecideInput {
                plugin_id: "@fuyu/mobile-bridge",
                display_name: "Phone",
                id: active.id,
                decision: "allow",
                message: None,
                session_allow_id: None,
                answers: None,
                now_ms: 1_230,
            },
        )
        .unwrap_err()
        .code,
        "unsupported-kind"
    );

    let accepted = decide_in(
        &shared,
        &mut store,
        DecideInput {
            plugin_id: "@fuyu/mobile-bridge",
            display_name: "Phone",
            id: active.id,
            decision: "answer",
            message: None,
            session_allow_id: None,
            answers: Some(full_answers),
            now_ms: 1_250,
        },
    )
    .unwrap();
    assert!(accepted.accepted);
    assert_eq!(accepted.decision, "answer");
    assert_eq!(store.audit()[0].decision, Decision::Answer);
    assert_eq!(store.audit()[0].outcome, PluginApprovalAuditOutcome::Allowed);

    let (status, hook_reply) = waiting.join().unwrap();
    assert_eq!(status, 200);
    let parsed: serde_json::Value = serde_json::from_str(&hook_reply).unwrap();
    assert_eq!(parsed["hookSpecificOutput"]["permissionDecision"], "allow");
    assert_eq!(parsed["hookSpecificOutput"]["updatedInput"]["answers"]["Which route?"], "Use hybrid");
    assert_eq!(parsed["hookSpecificOutput"]["updatedInput"]["answers"]["Checks?"], "lint, test");

    for (path, session) in [("/zcode/ask-user-question", "ses_zc"), ("/opencode/question", "ses_oc"), ("/mimo/question", "ses_mimo")] {
        let body = if path == "/zcode/ask-user-question" {
            json!({
                "session_id": session,
                "cwd": "/repo",
                "tool_name": "AskUserQuestion",
                "tool_input": {
                    "questions": [{ "question": "Pick checks?", "header": "CI", "multiSelect": true, "custom": false, "options": [{ "label": "lint" }, { "label": "test" }] }]
                }
            })
            .to_string()
        } else {
            json!({
                "id": "que_1",
                "sessionID": session,
                "questions": [{ "question": "Pick checks?", "header": "CI", "multiple": true, "custom": false, "options": [{ "label": "lint", "description": "" }, { "label": "test", "description": "" }] }]
            })
            .to_string()
        };
        let wire = raw_request(port, path, TOKEN, "", &body);
        let wait = std::thread::spawn(move || send(port, &wire));
        let deadline = std::time::Instant::now() + Duration::from_secs(5);
        while shared.pending().is_empty() {
            assert!(std::time::Instant::now() < deadline);
            std::thread::sleep(Duration::from_millis(15));
        }
        let req = shared.pending()[0].clone();
        let host_item = HostApprovalItem::from_request(&req);
        assert!(host_item.can_decide);
        assert!(!host_item.questions.as_ref().unwrap()[0].allow_custom);
        let ans: Answers = [("Pick checks?".into(), "test, lint".into())].into();
        decide_in(
            &shared,
            &mut store,
            DecideInput {
                plugin_id: "@fuyu/mobile-bridge",
                display_name: "Phone",
                id: req.id,
                decision: "answer",
                message: None,
                session_allow_id: None,
                answers: Some(ans),
                now_ms: 2_000,
            },
        )
        .unwrap();
        let (code, reply) = wait.join().unwrap();
        assert_eq!(code, 200);
        let reply: serde_json::Value = serde_json::from_str(&reply).unwrap();
        if path == "/zcode/ask-user-question" {
            assert_eq!(reply["hookSpecificOutput"]["updatedInput"]["answers"]["Pick checks?"], "lint, test");
        } else {
            assert_eq!(reply, json!({ "answers": [["lint", "test"]] }));
        }
    }
    let _ = std::fs::remove_dir_all(&dir);
}
