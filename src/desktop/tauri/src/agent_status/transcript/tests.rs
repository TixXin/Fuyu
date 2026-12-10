use std::{
    fs,
    path::PathBuf,
    sync::Mutex,
    time::{SystemTime, UNIX_EPOCH},
};

use super::{
    parsers, redact_secrets, tail_in, truncate_utf8, watch, TranscriptBlock, TranscriptWatchEntry,
    MAX_TOOL_RESULT_BYTES,
};

static WATCH_TEST_LOCK: Mutex<()> = Mutex::new(());

fn temp_dir(label: &str) -> PathBuf {
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    let dir = std::env::temp_dir().join(format!("fuyu-transcript-{label}-{}-{nanos}", std::process::id()));
    fs::create_dir_all(&dir).unwrap();
    dir
}

#[test]
fn parses_claude_code_jsonl_with_thinking_tools_approval_truncation_and_redaction() {
    let huge_output = "中文数据".repeat(2500);
    let lines = [
        r#"{"type":"user","uuid":"u1","timestamp":"2026-12-09T01:00:00Z","message":{"role":"user","content":"Check OPENAI_API_KEY=sk-proj-1234567890abcdef1234567890"}}"#.to_string(),
        r#"{"type":"assistant","uuid":"a1","effort":"high","timestamp":"2026-12-09T01:00:02Z","message":{"role":"assistant","model":"claude-sonnet-4-6-20260901","content":[{"type":"thinking","thinking":"Inspecting the file with Bearer eyJhbGciOiJIUzI1NiJ9.abcdef"},{"type":"text","text":"Let me run a check."},{"type":"tool_use","id":"call_1","name":"Bash","input":{"command":"echo ghp_1234567890abcdef1234567890"}}],"stop_reason":"tool_use"}}"#.to_string(),
        serde_json::json!({
            "type": "user",
            "uuid": "t1",
            "timestamp": "2026-12-09T01:00:03Z",
            "message": {
                "role": "user",
                "content": [{
                    "type": "tool_result",
                    "tool_use_id": "call_1",
                    "content": huge_output,
                    "is_error": false
                }]
            }
        })
        .to_string(),
        r#"{"type":"assistant","uuid":"a2","timestamp":"2026-12-09T01:00:05Z","message":{"role":"assistant","model":"claude-sonnet-4-6-20260901","content":[{"type":"tool_use","id":"call_2","name":"AskUserQuestion","input":{"question":"Continue?"}}],"stop_reason":"tool_use"}}"#.to_string(),
        r#"{"type":"user","isMeta":true,"message":{"role":"user","content":"ignored meta"}}"#.to_string(),
    ]
    .join("\n");

    let messages = parsers::parse_claude_jsonl(&lines);
    assert_eq!(messages.len(), 4);
    assert_eq!(messages[0].role, "user");
    assert_eq!(
        messages[0].blocks,
        vec![TranscriptBlock::Text {
            text: "Check OPENAI_API_KEY=[REDACTED]".to_string()
        }]
    );

    assert_eq!(messages[1].role, "assistant");
    assert_eq!(messages[1].model.as_deref(), Some("Sonnet 4.6"));
    assert_eq!(messages[1].effort.as_deref(), Some("high"));
    assert_eq!(messages[1].blocks.len(), 3);
    assert!(matches!(&messages[1].blocks[0], TranscriptBlock::Thinking { summary } if summary.contains("Bearer [REDACTED]")));
    assert!(matches!(&messages[1].blocks[2], TranscriptBlock::ToolUse { name, input: Some(inp), .. } if name == "Bash" && inp.contains("[REDACTED]") && !inp.contains("ghp_12345")));

    assert_eq!(messages[2].role, "tool");
    match &messages[2].blocks[0] {
        TranscriptBlock::ToolResult { output, truncated, is_error, .. } => {
            assert!(*truncated);
            assert!(!*is_error);
            assert!(output.len() <= MAX_TOOL_RESULT_BYTES + 32);
            assert!(output.ends_with("...[truncated]"));
        }
        other => panic!("expected tool result, got {other:?}"),
    }

    assert!(messages[3].blocks.iter().any(|b| matches!(b, TranscriptBlock::Approval { .. })));
}

#[test]
fn parses_antigravity_codex_dsh_workbuddy_and_cursor_real_formats() {
    let ag = [
        r#"{"type":"USER_INPUT","id":"1","content":"<USER_REQUEST>\nFix bug\n</USER_REQUEST>","timestamp":1700000001000}"#,
        r#"{"type":"PLANNER_RESPONSE","id":"2","thought":"Checking","content":"Done","model":"Gemini 4","effort":"high","tool_calls":[{"id":"c1","name":"read_file","args":{"path":"a.rs"}}],"timestamp":1700000002000}"#,
        r#"{"type":"TOOL_RESULT","id":"3","call_id":"c1","name":"read_file","output":"ok","timestamp":1700000003000}"#,
        r#"{"type":"ERROR","id":"4","error":"network failed","timestamp":1700000004000}"#,
    ]
    .join("\n");
    let ag_msgs = parsers::parse_antigravity_jsonl(&ag);
    assert_eq!(ag_msgs.len(), 4);
    assert_eq!(ag_msgs[0].blocks, vec![TranscriptBlock::Text { text: "Fix bug".into() }]);
    assert_eq!(ag_msgs[1].blocks.len(), 3);
    assert_eq!(ag_msgs[2].role, "tool");
    assert!(matches!(ag_msgs[3].blocks[0], TranscriptBlock::Error { .. }));

    let codex = [
        r#"{"type":"turn_context","timestamp":"2026-12-09T02:00:00Z","payload":{"model":"gpt-5.3-codex","effort":"xhigh"}}"#,
        r#"{"type":"event_msg","timestamp":"2026-12-09T02:00:01Z","payload":{"type":"user_message","message":"Run tests"}}"#,
        r#"{"type":"response_item","timestamp":"2026-12-09T02:00:02Z","payload":{"type":"function_call","call_id":"fc1","name":"shell","arguments":"{\"cmd\":\"cargo test\"}"}}"#,
        r#"{"type":"response_item","timestamp":"2026-12-09T02:00:03Z","payload":{"type":"function_call_output","call_id":"fc1","output":"all passed"}}"#,
        r#"{"type":"event_msg","timestamp":"2026-12-09T02:00:04Z","payload":{"type":"agent_message","message":"Tests green"}}"#,
    ]
    .join("\n");
    let codex_msgs = parsers::parse_codex_jsonl(&codex);
    assert_eq!(codex_msgs.len(), 4);
    assert_eq!(codex_msgs[0].role, "user");
    assert_eq!(codex_msgs[1].model.as_deref(), Some("gpt-5.3-codex"));
    assert_eq!(codex_msgs[1].effort.as_deref(), Some("xhigh"));
    assert_eq!(codex_msgs[2].role, "tool");
    assert_eq!(codex_msgs[3].blocks, vec![TranscriptBlock::Text { text: "Tests green".into() }]);

    let dsh = serde_json::json!({
        "version": 5,
        "record": {
            "identity": { "formatVersion": 4, "cwd": "/repo" },
            "rows": {
                "modelSelection": { "ver": 2, "val": { "lastUsed": { "model": "deepseek-v4", "reasoningEffort": "high" } } },
                "turnOutline": { "ver": 2, "val": { "turns": [
                    { "prompt": "Refactor parser", "response": "Done refactoring", "startedAt": 1700000100000i64, "completedAt": 1700000105000i64 }
                ] } },
                "userQuestions": { "ver": 2, "val": { "questions": { "active": [
                    { "state": "open", "prompt": "Approve migration?" }
                ] } } }
            }
        }
    })
    .to_string();
    let dsh_msgs = parsers::parse_dsh_checkpoint(&dsh);
    assert_eq!(dsh_msgs.len(), 3);
    assert_eq!(dsh_msgs[0].role, "user");
    assert_eq!(dsh_msgs[1].model.as_deref(), Some("deepseek-v4"));
    assert_eq!(dsh_msgs[1].effort.as_deref(), Some("high"));
    assert!(matches!(&dsh_msgs[2].blocks[0], TranscriptBlock::Approval { text } if text == "Approve migration?"));

    let wb = [
        r#"{"type":"message","role":"user","timestamp":1700000200000,"content":[{"type":"input_text","text":"<user_query>Build plugin</user_query>"}]}"#,
        r#"{"type":"function_call","name":"run","callId":"w1","arguments":{"cmd":"pnpm check"},"timestamp":1700000201000}"#,
        r#"{"type":"function_call_result","callId":"w1","output":"ok","timestamp":1700000202000}"#,
        r#"{"type":"message","role":"assistant","status":"completed","timestamp":1700000203000,"providerData":{"requestModelName":"Kimi-K3"},"content":[{"type":"output_text","text":"Plugin ready"}]}"#,
    ]
    .join("\n");
    let wb_msgs = parsers::parse_workbuddy_jsonl(&wb);
    assert_eq!(wb_msgs.len(), 4);
    assert_eq!(wb_msgs[0].blocks, vec![TranscriptBlock::Text { text: "Build plugin".into() }]);
    assert_eq!(wb_msgs[3].model.as_deref(), Some("Kimi-K3"));

    let cursor = [
        r#"{"role":"user","message":{"content":"Explain diff"}}"#,
        r#"{"role":"assistant","message":{"content":[{"type":"text","text":"Looking now"},{"type":"tool_use","id":"cu1","name":"grep","input":{"pattern":"foo"}}]}}"#,
        r#"{"type":"turn_ended","status":"error","error":"rate limit"}"#,
    ]
    .join("\n");
    let cursor_msgs = parsers::parse_cursor_jsonl(&cursor);
    assert_eq!(cursor_msgs.len(), 3);
    assert_eq!(cursor_msgs[0].role, "user");
    assert_eq!(cursor_msgs[1].blocks.len(), 2);
    assert!(matches!(&cursor_msgs[2].blocks[0], TranscriptBlock::Error { message } if message == "rate limit"));
}

#[test]
fn tail_supports_locating_all_six_providers_cursor_pagination_and_validation() {
    let root = temp_dir("locate");
    let home = root.join("home");
    let app_dir = root.join("app");
    let claude_proj = home.join(".claude").join("projects").join("proj-a");
    fs::create_dir_all(&claude_proj).unwrap();
    let claude_file = claude_proj.join("sess-1.jsonl");
    fs::write(
        &claude_file,
        [
            r#"{"type":"user","uuid":"u1","message":{"role":"user","content":"one"}}"#,
            r#"{"type":"assistant","uuid":"a1","message":{"role":"assistant","content":[{"type":"text","text":"two"}]}}"#,
            r#"{"type":"user","uuid":"u2","message":{"role":"user","content":"three"}}"#,
        ]
        .join("\n"),
    )
    .unwrap();

    let first = tail_in(&home, &app_dir, &app_dir, "claudeCode", "sess-1", Some(2), None).unwrap();
    assert_eq!(first.mode, "full");
    assert!(first.has_more);
    assert_eq!(first.messages.len(), 2);
    assert_eq!(first.messages[0].seq, 2);
    assert_eq!(first.messages[1].seq, 3);
    assert_eq!(first.next_cursor.as_deref(), Some("3"));

    fs::write(
        &claude_file,
        [
            r#"{"type":"user","uuid":"u1","message":{"role":"user","content":"one"}}"#,
            r#"{"type":"assistant","uuid":"a1","message":{"role":"assistant","content":[{"type":"text","text":"two"}]}}"#,
            r#"{"type":"user","uuid":"u2","message":{"role":"user","content":"three"}}"#,
            r#"{"type":"assistant","uuid":"a2","message":{"role":"assistant","content":[{"type":"text","text":"four"}]}}"#,
        ]
        .join("\n"),
    )
    .unwrap();

    let delta = tail_in(&home, &app_dir, &app_dir, "claudeCode", "sess-1", Some(10), first.next_cursor.as_deref()).unwrap();
    assert_eq!(delta.messages.len(), 1);
    assert_eq!(delta.messages[0].seq, 4);
    assert_eq!(delta.next_cursor.as_deref(), Some("4"));
    assert!(!delta.has_more);

    let err = tail_in(&home, &app_dir, &app_dir, "claudeCode", "../escape", None, None);
    assert!(err.is_err());

    let missing = tail_in(&home, &app_dir, &app_dir, "opencode", "unknown-id", None, None).unwrap();
    assert_eq!(missing.mode, "unavailable");
    assert!(missing.messages.is_empty());

    let _ = fs::remove_dir_all(&root);
}

#[test]
fn redacts_json_secrets_and_truncates_on_utf8_boundary() {
    let raw = r#"{"api_key": "super-secret-value", "nested_token": "tok_999999999999", "normal": "hello"}"#;
    let cleaned = redact_secrets(raw);
    assert!(cleaned.contains(r#""api_key": "[REDACTED]""#));
    assert!(cleaned.contains(r#""nested_token": "[REDACTED]""#));
    assert!(cleaned.contains(r#""normal": "hello""#));

    let (cut, truncated) = truncate_utf8("你好世界测试", 7);
    assert!(truncated);
    assert!(cut.starts_with("你好"));
    assert!(cut.ends_with("...[truncated]"));
}

#[test]
fn watcher_runs_only_with_active_subscriptions_and_emits_appended_delta() {
    let _guard = WATCH_TEST_LOCK.lock().unwrap();
    watch::reset_for_test();
    assert!(!watch::is_watcher_running_for_test());

    let root = temp_dir("watch");
    let home = root.join("home");
    let app_dir = root.join("app");
    let proj = home.join(".claude").join("projects").join("p1");
    fs::create_dir_all(&proj).unwrap();
    let file = proj.join("live-1.jsonl");
    fs::write(&file, r#"{"type":"user","uuid":"u1","message":{"role":"user","content":"first"}}"#).unwrap();

    let (count, needs_hook) = watch::set_subscriptions(
        7,
        vec![TranscriptWatchEntry {
            provider: "claudeCode".to_string(),
            session_id: "live-1".to_string(),
            cursor: Some("1".to_string()),
        }],
    )
    .unwrap();
    assert_eq!(count, 1);
    assert!(needs_hook);
    assert!(watch::is_watcher_running_for_test());

    let first_poll = watch::poll_once(&home, &app_dir);
    assert!(first_poll.is_empty());

    fs::write(
        &file,
        [
            r#"{"type":"user","uuid":"u1","message":{"role":"user","content":"first"}}"#,
            r#"{"type":"assistant","uuid":"a1","message":{"role":"assistant","content":[{"type":"text","text":"second"}]}}"#,
        ]
        .join("\n"),
    )
    .unwrap();

    let second_poll = watch::poll_once(&home, &app_dir);
    assert_eq!(second_poll.len(), 1);
    assert_eq!(second_poll[0].messages.len(), 1);
    assert_eq!(second_poll[0].messages[0].seq, 2);
    assert_eq!(second_poll[0].next_cursor.as_deref(), Some("2"));

    watch::on_connection_gone(7);
    assert!(!watch::is_watcher_running_for_test());

    let _ = fs::remove_dir_all(&root);
}
