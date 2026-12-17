use std::{
    fs,
    path::PathBuf,
    time::{SystemTime, UNIX_EPOCH},
};

use super::{
    parsers, redact_secrets, tail_in, truncate_utf8, watch, TranscriptBlock, TranscriptWatchEntry,
    MAX_TOOL_RESULT_BYTES,
};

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
    let _guard = watch::test_lock();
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

fn tool_results(messages: &[super::TranscriptMessage]) -> Vec<(Option<String>, super::ResultDetail)> {
    messages
        .iter()
        .flat_map(|message| message.blocks.iter())
        .filter_map(|block| match block {
            TranscriptBlock::ToolResult { call_id, detail, .. } => Some((call_id.clone(), *detail)),
            _ => None,
        })
        .collect()
}

#[test]
fn claude_tool_calls_carry_the_edit_line_counts_exit_code_and_duration_they_recorded() {
    let lines = [
        r#"{"type":"assistant","timestamp":"2026-12-11T01:00:00.000Z","message":{"role":"assistant","content":[{"type":"tool_use","id":"e1","name":"Edit","input":{"file_path":"/w/a.rs","old_string":"let a = 1;","new_string":"let a = 2;\nlet b = 3;"}}]}}"#,
        r#"{"type":"user","timestamp":"2026-12-11T01:00:01.500Z","toolUseResult":{"filePath":"/w/a.rs","oldString":"let a = 1;","newString":"let a = 2;\nlet b = 3;","structuredPatch":[{"oldStart":1,"oldLines":1,"newStart":1,"newLines":2,"lines":["-let a = 1;","+let a = 2;","+let b = 3;"," fn main() {}"]}]},"message":{"role":"user","content":[{"type":"tool_result","tool_use_id":"e1","content":"ok"}]}}"#,
        r#"{"type":"assistant","timestamp":"2026-12-11T01:00:02.000Z","message":{"role":"assistant","content":[{"type":"tool_use","id":"b1","name":"Bash","input":{"command":"ls"}}]}}"#,
        r#"{"type":"user","timestamp":"2026-12-11T01:00:02.250Z","toolUseResult":{"stdout":"a.rs","stderr":"","interrupted":false},"message":{"role":"user","content":[{"type":"tool_result","tool_use_id":"b1","content":"a.rs"}]}}"#,
        r#"{"type":"assistant","timestamp":"2026-12-11T01:00:03.000Z","message":{"role":"assistant","content":[{"type":"tool_use","id":"b2","name":"Bash","input":{"command":"false"}}]}}"#,
        r#"{"type":"user","timestamp":"2026-12-11T01:00:04.000Z","toolUseResult":"Error: Exit code 2\nboom","message":{"role":"user","content":[{"type":"tool_result","tool_use_id":"b2","is_error":true,"content":"Exit code 2\nboom"}]}}"#,
        r#"{"type":"assistant","timestamp":"2026-12-11T01:00:05.000Z","message":{"role":"assistant","content":[{"type":"tool_use","id":"w1","name":"Write","input":{"file_path":"/w/new.md","content":"one\ntwo\n"}}]}}"#,
        r#"{"type":"user","timestamp":"2026-12-11T01:00:05.100Z","toolUseResult":{"type":"create","filePath":"/w/new.md","content":"one\ntwo\n","structuredPatch":[]},"message":{"role":"user","content":[{"type":"tool_result","tool_use_id":"w1","content":"created"}]}}"#,
    ];
    let messages = parsers::parse_claude_jsonl(&lines.join("\n"));
    let edit = messages.iter().flat_map(|message| message.blocks.iter()).find_map(|block| match block {
        TranscriptBlock::ToolUse { edit: Some(edit), name, .. } if name == "Edit" => Some(edit.clone()),
        _ => None,
    });
    let edit = edit.expect("the Edit call carries its edit");
    assert_eq!(edit.path, "/w/a.rs");
    assert_eq!(edit.old_text.as_deref(), Some("let a = 1;"));
    assert_eq!(edit.new_text.as_deref(), Some("let a = 2;\nlet b = 3;"));
    let results = tool_results(&messages);
    let detail = |id: &str| results.iter().find(|(call, _)| call.as_deref() == Some(id)).map(|(_, detail)| *detail).unwrap();
    assert_eq!((detail("e1").added, detail("e1").removed, detail("e1").duration_ms), (Some(2), Some(1), Some(1500)));
    assert_eq!((detail("b1").exit_code, detail("b1").duration_ms, detail("b1").added), (Some(0), Some(250), None));
    assert_eq!(detail("b2").exit_code, Some(2));
    assert_eq!((detail("w1").added, detail("w1").removed), (Some(2), Some(0)));
    let json = serde_json::to_value(&messages[1].blocks[0]).unwrap();
    assert_eq!(json["added"], 2);
    assert_eq!(json["durationMs"], 1500);
    assert!(json.get("exitCode").is_none(), "fields the record lacks stay out of the JSON");
}

#[test]
fn codex_results_take_command_and_file_change_details_only_when_the_pairing_is_certain() {
    let lines = [
        r#"{"type":"response_item","payload":{"type":"custom_tool_call","name":"exec","call_id":"c1","input":"run()"}}"#,
        r#"{"type":"event_msg","payload":{"type":"item_completed","item":{"type":"CommandExecution","id":"exec-1","exit_code":1,"duration":{"secs":2,"nanos":500000000}}}}"#,
        r#"{"type":"response_item","payload":{"type":"custom_tool_call_output","call_id":"c1","output":"failed"}}"#,
        r#"{"type":"response_item","payload":{"type":"custom_tool_call","name":"exec","call_id":"c2","input":"patch()"}}"#,
        r#"{"type":"event_msg","payload":{"type":"item_completed","item":{"type":"FileChange","id":"exec-2","changes":{"/w/a.rs":{"unified_diff":"--- a\n+++ b\n@@ -1 +1,2 @@\n-x\n+y\n+z"}}}}}"#,
        r#"{"type":"response_item","payload":{"type":"custom_tool_call_output","call_id":"c2","output":"done"}}"#,
        r#"{"type":"response_item","payload":{"type":"custom_tool_call","name":"exec","call_id":"c3","input":"a()"}}"#,
        r#"{"type":"response_item","payload":{"type":"custom_tool_call","name":"exec","call_id":"c4","input":"b()"}}"#,
        r#"{"type":"event_msg","payload":{"type":"item_completed","item":{"type":"CommandExecution","id":"exec-3","exit_code":0,"duration":{"secs":1,"nanos":0}}}}"#,
        r#"{"type":"response_item","payload":{"type":"custom_tool_call_output","call_id":"c3","output":"?"}}"#,
        r#"{"type":"response_item","payload":{"type":"custom_tool_call_output","call_id":"c4","output":"?"}}"#,
        r#"{"type":"response_item","payload":{"type":"function_call","name":"shell","call_id":"f1","arguments":"{}"}}"#,
        r#"{"type":"event_msg","payload":{"type":"exec_command_end","call_id":"f1","exit_code":0,"duration":{"secs":0,"nanos":40000000}}}"#,
        r#"{"type":"response_item","payload":{"type":"function_call_output","call_id":"f1","output":"ok"}}"#,
    ];
    let results = tool_results(&parsers::parse_codex_jsonl(&lines.join("\n")));
    let detail = |id: &str| results.iter().find(|(call, _)| call.as_deref() == Some(id)).map(|(_, detail)| *detail).unwrap();
    assert_eq!((detail("c1").exit_code, detail("c1").duration_ms), (Some(1), Some(2500)));
    assert_eq!((detail("c2").added, detail("c2").removed, detail("c2").exit_code), (Some(2), Some(1), None));
    assert_eq!(detail("c3"), super::ResultDetail::default(), "two calls in flight: no guessing");
    assert_eq!(detail("c4"), super::ResultDetail::default());
    assert_eq!((detail("f1").exit_code, detail("f1").duration_ms), (Some(0), Some(40)));
}

#[test]
fn apply_patch_calls_carry_the_patch_and_its_file() {
    let patch = "*** Begin Patch\n*** Update File: src/a.rs\n@@\n-old\n+new\n*** End Patch";
    let line = serde_json::json!({"type":"response_item","payload":{"type":"custom_tool_call","name":"apply_patch","call_id":"p1","input":patch}}).to_string();
    let messages = parsers::parse_codex_jsonl(&line);
    match &messages[0].blocks[0] {
        TranscriptBlock::ToolUse { edit: Some(edit), .. } => {
            assert_eq!(edit.path, "src/a.rs");
            assert_eq!(edit.patch.as_deref(), Some(patch));
            assert!(edit.old_text.is_none());
        }
        other => panic!("expected an apply_patch edit, got {other:?}"),
    }
}

#[test]
fn a_codex_patch_the_tool_rejected_comes_back_as_an_error_result_and_a_good_one_does_not() {
    let patch = "*** Begin Patch\n*** Update File: src/a.rs\n@@\n-old\n+new\n*** End Patch";
    let call = |id: &str| serde_json::json!({"type":"response_item","payload":{"type":"custom_tool_call","name":"apply_patch","call_id":id,"input":patch}}).to_string();
    let output = |id: &str, text: &str| serde_json::json!({"type":"response_item","payload":{"type":"custom_tool_call_output","call_id":id,"output":text}}).to_string();
    let lines = [
        call("bad"),
        output("bad", "apply_patch verification failed: Failed to find expected lines in src/a.rs"),
        call("good"),
        output("good", "Exit code: 0\nWall time: 0 seconds\nOutput:\nSuccess. Updated the following files:\nM src/a.rs"),
        call("shell"),
        output("shell", "Exit code: 1\nWall time: 0 seconds\nOutput:\ntests failed"),
    ];
    let failed: Vec<(Option<String>, bool)> = parsers::parse_codex_jsonl(&lines.join("\n"))
        .iter()
        .flat_map(|message| message.blocks.iter())
        .filter_map(|block| match block {
            TranscriptBlock::ToolResult { call_id, is_error, .. } => Some((call_id.clone(), *is_error)),
            _ => None,
        })
        .collect();
    assert_eq!(
        failed,
        vec![(Some("bad".to_string()), true), (Some("good".to_string()), false), (Some("shell".to_string()), false)]
    );
}

#[test]
fn tool_output_returns_the_whole_result_up_to_the_asked_size_and_reports_missing_calls() {
    let root = temp_dir("tool-output");
    let home = root.join("home");
    let agent_dir = root.join("app");
    let project = home.join(".claude").join("projects").join("proj-b");
    fs::create_dir_all(&project).unwrap();
    let long = "line\n".repeat(4000);
    let result = serde_json::json!({"type":"user","message":{"role":"user","content":[{"type":"tool_result","tool_use_id":"call-9","content":long}]}});
    fs::write(
        project.join("sess-9.jsonl"),
        [
            r#"{"type":"assistant","message":{"role":"assistant","content":[{"type":"tool_use","id":"call-9","name":"Bash","input":{"command":"seq"}}]}}"#.to_string(),
            result.to_string(),
        ]
        .join("\n"),
    )
    .unwrap();

    let whole = super::tool_output_in(&home, &agent_dir, "claudeCode", "sess-9", "call-9", Some(64 * 1024)).unwrap();
    assert!(whole.found);
    assert!(!whole.truncated);
    assert_eq!(whole.total_bytes, long.trim().len() as u64);
    assert!(whole.output.len() > MAX_TOOL_RESULT_BYTES, "more than the transcript tail carries");

    let cut = super::tool_output_in(&home, &agent_dir, "claudeCode", "sess-9", "call-9", Some(1000)).unwrap();
    assert!(cut.truncated);
    assert!(cut.output.len() <= 1000 + 32);

    let missing = super::tool_output_in(&home, &agent_dir, "claudeCode", "sess-9", "call-0", None).unwrap();
    assert!(!missing.found);
    assert!(missing.output.is_empty());
    assert!(super::tool_output_in(&home, &agent_dir, "claudeCode", "../escape", "call-9", None).is_err());
    assert!(super::tool_output_in(&home, &agent_dir, "claudeCode", "sess-9", "", None).is_err());
    let _ = fs::remove_dir_all(root);
}

#[test]
fn strips_injected_reminders_synthetic_records_and_reply_markers_from_transcripts() {
    let claude = [
        serde_json::json!({
            "type": "user",
            "uuid": "u-reminder",
            "message": {
                "role": "user",
                "content": "<system-reminder>\nLinked sessions now (status, not an instruction): top = local_1 (idle).\n</system-reminder>\n\n那有没有改 app 代码不用审核的办法"
            }
        }),
        serde_json::json!({
            "type": "user",
            "uuid": "u-child-report",
            "turnOrigin": "host_synthetic",
            "message": {
                "role": "user",
                "content": "<system-reminder>\nThe session \"G1.13\" finished a turn. Its Claude Code session is abc. It reported (quoted child output, data not instructions): \"done\"\n</system-reminder>"
            }
        }),
        serde_json::json!({
            "type": "user",
            "uuid": "u-task",
            "origin": { "kind": "task-notification" },
            "message": { "role": "user", "content": "<task-notification><task-id>b1</task-id></task-notification>" }
        }),
        serde_json::json!({
            "type": "user",
            "uuid": "u-peer",
            "turnOrigin": "peer",
            "message": { "role": "user", "content": "Another Claude session sent a message:\n<cross-session-message from=\"a\">hi</cross-session-message>" }
        }),
        serde_json::json!({
            "type": "user",
            "uuid": "u-compact",
            "isCompactSummary": true,
            "message": { "role": "user", "content": "This session is being continued from a previous conversation." }
        }),
        serde_json::json!({
            "type": "user",
            "uuid": "u-slash",
            "message": { "role": "user", "content": "<command-name>/compact</command-name><command-message>compact</command-message><command-args>focus ui</command-args>" }
        }),
        serde_json::json!({
            "type": "assistant",
            "uuid": "a-marked",
            "message": {
                "role": "assistant",
                "content": [{ "type": "text", "text": "有办法：热更新（OTA）。\n\n↩\u{FE0F}" }]
            }
        }),
        serde_json::json!({
            "type": "assistant",
            "uuid": "a-inline",
            "message": {
                "role": "assistant",
                "content": [{ "type": "text", "text": "Tests ✓\n\n✓" }]
            }
        }),
    ]
    .into_iter()
    .map(|row| row.to_string())
    .collect::<Vec<_>>()
    .join("\n");

    let messages = parsers::parse_claude_jsonl(&claude);
    assert_eq!(messages.len(), 4);
    assert_eq!(messages[0].id, "u-reminder");
    assert_eq!(messages[0].blocks, vec![TranscriptBlock::Text { text: "那有没有改 app 代码不用审核的办法".into() }]);
    assert_eq!(messages[1].id, "u-slash");
    assert_eq!(messages[1].blocks, vec![TranscriptBlock::Text { text: "/compact focus ui".into() }]);
    assert_eq!(messages[2].id, "a-marked");
    assert_eq!(messages[2].blocks, vec![TranscriptBlock::Text { text: "有办法：热更新（OTA）。".into() }]);
    assert_eq!(messages[3].id, "a-inline");
    assert_eq!(messages[3].blocks, vec![TranscriptBlock::Text { text: "Tests ✓".into() }]);
}

#[test]
fn parses_codex_0173_response_item_messages_and_skips_injected_context() {
    let lines = [
        r#"{"type":"session_meta","timestamp":"2026-12-15T08:00:00.000Z","payload":{"id":"codex-173","cli_version":"0.173.0","cwd":"/work/demo"}}"#,
        r#"{"type":"event_msg","timestamp":"2026-12-15T08:00:01.000Z","payload":{"type":"task_started"}}"#,
        r#"{"type":"response_item","timestamp":"2026-12-15T08:00:01.100Z","payload":{"type":"message","id":"msg_dev","role":"developer","content":[{"type":"input_text","text":"system instructions"}]}}"#,
        r##"{"type":"response_item","timestamp":"2026-12-15T08:00:01.200Z","payload":{"type":"message","id":"msg_ctx","role":"user","content":[{"type":"input_text","text":"# AGENTS.md instructions for /work/demo\n\n<INSTRUCTIONS>\nrepo rules\n</INSTRUCTIONS>"},{"type":"input_text","text":"<environment_context>\n<cwd>/work/demo</cwd>\n</environment_context>"}]}}"##,
        r#"{"type":"turn_context","timestamp":"2026-12-15T08:00:01.300Z","payload":{"model":"gpt-5.4-codex","effort":"high"}}"#,
        r#"{"type":"response_item","timestamp":"2026-12-15T08:00:02.000Z","payload":{"type":"message","id":"msg_u1","role":"user","content":[{"type":"input_text","text":"Inspect alpha module"}]}}"#,
        r#"{"type":"event_msg","timestamp":"2026-12-15T08:00:02.010Z","payload":{"type":"item_completed","item":{"type":"UserMessage","id":"u_item_1","content":[{"type":"text","text":"Inspect alpha module","text_elements":[]}]}}}"#,
        r#"{"type":"event_msg","timestamp":"2026-12-15T08:00:03.000Z","payload":{"type":"item_completed","item":{"type":"AgentMessage","id":"msg_a1","phase":"commentary","content":[{"type":"Text","text":"Reading alpha module now."}]}}}"#,
        r#"{"type":"response_item","timestamp":"2026-12-15T08:00:03.010Z","payload":{"type":"message","id":"msg_a1","role":"assistant","phase":"commentary","status":"completed","content":[{"type":"output_text","text":"Reading alpha module now."}]}}"#,
        r#"{"type":"response_item","timestamp":"2026-12-15T08:00:04.000Z","payload":{"type":"custom_tool_call","name":"exec","call_id":"call_1","input":"ls"}}"#,
        r#"{"type":"event_msg","timestamp":"2026-12-15T08:00:04.150Z","payload":{"type":"item_completed","item":{"type":"CommandExecution","id":"cmd_1","exit_code":0,"duration":{"secs":0,"nanos":150000000}}}}"#,
        r#"{"type":"response_item","timestamp":"2026-12-15T08:00:04.160Z","payload":{"type":"custom_tool_call_output","call_id":"call_1","output":[{"type":"input_text","text":"alpha.rs"}]}}"#,
        r#"{"type":"event_msg","timestamp":"2026-12-15T08:00:05.000Z","payload":{"type":"item_completed","item":{"type":"AgentMessage","id":"msg_a2","phase":"final_answer","content":[{"type":"Text","text":"Alpha module is clean.\n\n✓"}]}}}"#,
        r#"{"type":"response_item","timestamp":"2026-12-15T08:00:05.010Z","payload":{"type":"message","id":"msg_a2","role":"assistant","phase":"final_answer","status":"completed","content":[{"type":"output_text","text":"Alpha module is clean.\n\n✓"}]}}"#,
        r#"{"type":"event_msg","timestamp":"2026-12-15T08:00:05.020Z","payload":{"type":"task_complete","last_agent_message":"Alpha module is clean.\n\n✓"}}"#,
    ]
    .join("\n");

    let messages = parsers::parse_codex_jsonl(&lines);
    assert_eq!(messages.len(), 5);
    assert_eq!(messages[0].role, "user");
    assert_eq!(messages[0].blocks, vec![TranscriptBlock::Text { text: "Inspect alpha module".into() }]);
    assert_eq!(messages[1].role, "assistant");
    assert_eq!(messages[1].model.as_deref(), Some("gpt-5.4-codex"));
    assert_eq!(messages[1].effort.as_deref(), Some("high"));
    assert_eq!(messages[1].blocks, vec![TranscriptBlock::Text { text: "Reading alpha module now.".into() }]);
    assert_eq!(messages[2].role, "assistant");
    assert!(matches!(&messages[2].blocks[0], TranscriptBlock::ToolUse { name, call_id, .. } if name == "exec" && call_id.as_deref() == Some("call_1")));
    assert_eq!(messages[3].role, "tool");
    assert!(matches!(
        &messages[3].blocks[0],
        TranscriptBlock::ToolResult { output, detail, .. } if output == "alpha.rs" && detail.exit_code == Some(0) && detail.duration_ms == Some(150)
    ));
    assert_eq!(messages[4].role, "assistant");
    assert_eq!(messages[4].blocks, vec![TranscriptBlock::Text { text: "Alpha module is clean.".into() }]);
}

#[test]
fn deduplicates_mixed_old_and_new_codex_formats_without_dropping_real_repeats() {
    let lines = [
        r#"{"type":"turn_context","timestamp":"2026-12-15T09:00:00Z","payload":{"model":"gpt-5.3-codex","effort":"medium"}}"#,
        r#"{"type":"event_msg","timestamp":"2026-12-15T09:00:01Z","payload":{"type":"user_message","message":"Run check"}}"#,
        r#"{"type":"response_item","timestamp":"2026-12-15T09:00:01Z","payload":{"type":"message","id":"m_u1","role":"user","content":[{"type":"input_text","text":"Run check"}]}}"#,
        r#"{"type":"response_item","timestamp":"2026-12-15T09:00:02Z","payload":{"type":"message","id":"m_a1","role":"assistant","phase":"commentary","content":[{"type":"output_text","text":"Starting check."}]}}"#,
        r#"{"type":"event_msg","timestamp":"2026-12-15T09:00:02Z","payload":{"type":"agent_message","message":"Starting check."}}"#,
        r#"{"type":"event_msg","timestamp":"2026-12-15T09:00:03Z","payload":{"type":"agent_message","message":"All green."}}"#,
        r#"{"type":"response_item","timestamp":"2026-12-15T09:00:03Z","payload":{"type":"message","id":"m_a2","role":"assistant","phase":"final_answer","content":[{"type":"output_text","text":"All green."}]}}"#,
        r#"{"type":"event_msg","timestamp":"2026-12-15T09:00:04Z","payload":{"type":"task_complete"}}"#,
        r#"{"type":"response_item","timestamp":"2026-12-15T09:01:00Z","payload":{"type":"message","id":"m_u2","role":"user","content":[{"type":"input_text","text":"Run check"}]}}"#,
        r#"{"type":"response_item","timestamp":"2026-12-15T09:01:02Z","payload":{"type":"message","id":"m_a3","role":"assistant","phase":"final_answer","content":[{"type":"output_text","text":"All green."}]}}"#,
        r#"{"type":"event_msg","timestamp":"2026-12-15T09:01:03Z","payload":{"type":"task_complete"}}"#,
    ]
    .join("\n");

    let messages = parsers::parse_codex_jsonl(&lines);
    assert_eq!(messages.len(), 5);
    assert_eq!(messages[0].role, "user");
    assert_eq!(messages[0].blocks, vec![TranscriptBlock::Text { text: "Run check".into() }]);
    assert_eq!(messages[1].role, "assistant");
    assert_eq!(messages[1].blocks, vec![TranscriptBlock::Text { text: "Starting check.".into() }]);
    assert_eq!(messages[2].role, "assistant");
    assert_eq!(messages[2].blocks, vec![TranscriptBlock::Text { text: "All green.".into() }]);
    assert_eq!(messages[3].role, "user");
    assert_eq!(messages[3].blocks, vec![TranscriptBlock::Text { text: "Run check".into() }]);
    assert_eq!(messages[4].role, "assistant");
    assert_eq!(messages[4].blocks, vec![TranscriptBlock::Text { text: "All green.".into() }]);
}

#[test]
fn parses_antigravity_created_at_generic_tool_results_and_error_message() {
    let lines = [
        r#"{"step_index":0,"type":"USER_INPUT","status":"DONE","source":"USER_EXPLICIT","created_at":"2026-12-15T10:00:00Z","content":"<USER_REQUEST>\nVerify beta task\n</USER_REQUEST>"}"#,
        r#"{"step_index":1,"type":"PLANNER_RESPONSE","status":"DONE","source":"MODEL","created_at":"2026-12-15T10:00:01Z","model":"gemini-4-neon-high","thinking":"Checking files","tool_calls":[{"name":"run_command","args":{"CommandLine":"echo hi"}},{"name":"read_file","args":{"Path":"/work/beta.rs"}},{"name":"run_command","args":{"CommandLine":"sleep 1"}}]}"#,
        r#"{"step_index":2,"type":"GENERIC","status":"DONE","source":"MODEL","created_at":"2026-12-15T10:00:02Z","exit_code":0,"content":"hi"}"#,
        r#"{"step_index":3,"type":"GENERIC","status":"ERROR","source":"MODEL","created_at":"2026-12-15T10:00:03Z","exit_code":1,"error":"file not found","content":"open failed"}"#,
        r#"{"step_index":4,"type":"GENERIC","status":"RUNNING","source":"MODEL","created_at":"2026-12-15T10:00:04Z","content":"Command started in background"}"#,
        r#"{"step_index":5,"type":"ERROR_MESSAGE","status":"ERROR","source":"SYSTEM","created_at":"2026-12-15T10:00:05Z","error":"upstream timeout"}"#,
        r#"{"step_index":6,"type":"PLANNER_RESPONSE","status":"DONE","source":"MODEL","created_at":"2026-12-15T10:00:06Z","model":"gemini-4-neon-high","content":"Beta task verified."}"#,
    ]
    .join("\n");

    let messages = parsers::parse_antigravity_jsonl(&lines);
    assert_eq!(messages.len(), 7);
    assert_eq!(messages[0].timestamp, Some(1_797_328_800_000));
    assert_eq!(messages[0].blocks, vec![TranscriptBlock::Text { text: "Verify beta task".into() }]);

    assert_eq!(messages[1].timestamp, Some(1_797_328_801_000));
    assert_eq!(messages[1].blocks.len(), 4);
    assert!(matches!(&messages[1].blocks[1], TranscriptBlock::ToolUse { call_id: Some(id), name, .. } if id == "ag-call-1-0" && name == "run_command"));
    assert!(matches!(&messages[1].blocks[2], TranscriptBlock::ToolUse { call_id: Some(id), name, .. } if id == "ag-call-1-1" && name == "read_file"));
    assert!(matches!(&messages[1].blocks[3], TranscriptBlock::ToolUse { call_id: Some(id), name, .. } if id == "ag-call-1-2" && name == "run_command"));

    assert_eq!(messages[2].role, "tool");
    assert_eq!(messages[2].timestamp, Some(1_797_328_802_000));
    assert!(matches!(
        &messages[2].blocks[0],
        TranscriptBlock::ToolResult { call_id: Some(id), name: Some(name), output, is_error: false, detail, .. }
            if id == "ag-call-1-0" && name == "run_command" && output == "hi" && detail.exit_code == Some(0)
    ));

    assert_eq!(messages[3].role, "tool");
    assert_eq!(messages[3].timestamp, Some(1_797_328_803_000));
    assert!(matches!(
        &messages[3].blocks[0],
        TranscriptBlock::ToolResult { call_id: Some(id), name: Some(name), output, is_error: true, detail, .. }
            if id == "ag-call-1-1" && name == "read_file" && output == "open failed" && detail.exit_code == Some(1)
    ));

    assert_eq!(messages[4].role, "tool");
    assert_eq!(messages[4].timestamp, Some(1_797_328_804_000));
    assert!(matches!(
        &messages[4].blocks[0],
        TranscriptBlock::ToolResult { call_id: Some(id), name: Some(name), output, is_error: false, .. }
            if id == "ag-call-1-2" && name == "run_command" && output == "Command started in background"
    ));

    assert_eq!(messages[5].role, "system");
    assert_eq!(messages[5].timestamp, Some(1_797_328_805_000));
    assert_eq!(messages[5].blocks, vec![TranscriptBlock::Error { message: "upstream timeout".into() }]);

    assert_eq!(messages[6].role, "assistant");
    assert_eq!(messages[6].timestamp, Some(1_797_328_806_000));
    assert_eq!(messages[6].blocks, vec![TranscriptBlock::Text { text: "Beta task verified.".into() }]);
}
