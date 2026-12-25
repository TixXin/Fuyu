use serde_json::json;

use super::{
    Body, FileEdit, Format, Limits, Reader, Summary, parse,
    time::{parse_iso8601_ms, parse_timestamp_ms},
};

fn join_lines(rows: &[serde_json::Value]) -> String {
    rows.iter()
        .map(serde_json::Value::to_string)
        .collect::<Vec<_>>()
        .join("\n")
}

fn feed_chunked(format: Format, limits: Limits, bytes: &[u8], step: usize) -> Summary {
    let mut reader = Reader::with_limits(format, limits);
    for chunk in bytes.chunks(step) {
        reader.feed(chunk);
    }
    assert_eq!(reader.read(), bytes.len() as u64);
    reader.finish()
}

fn feed_by_lines(format: Format, limits: Limits, text: &str) -> Summary {
    let mut reader = Reader::with_limits(format, limits);
    for line in text.lines() {
        reader.feed_line(line);
    }
    reader.finish()
}

fn claude_normal_sample() -> String {
    join_lines(&[
        json!({
            "type": "user",
            "timestamp": "2026-12-10T01:00:00.000Z",
            "message": {
                "role": "user",
                "content": "<system-reminder>ignored context</system-reminder>\n\n修复解析器的边界问题"
            }
        }),
        json!({
            "type": "assistant",
            "timestamp": "2026-12-10T01:00:01.200Z",
            "message": {
                "role": "assistant",
                "content": [
                    { "type": "thinking", "thinking": "checking files" },
                    { "type": "text", "text": "先检查代码。" },
                    { "type": "tool_use", "id": "e1", "name": "Edit", "input": { "file_path": "/repo/src/a.rs", "old_string": "1", "new_string": "2" } }
                ]
            }
        }),
        json!({
            "type": "user",
            "timestamp": "2026-12-10T01:00:01.500Z",
            "message": {
                "role": "user",
                "content": [{ "type": "tool_result", "tool_use_id": "e1", "content": "ok", "is_error": false }]
            }
        }),
        json!({
            "type": "assistant",
            "timestamp": "2026-12-10T01:00:02.000Z",
            "message": {
                "role": "assistant",
                "content": [
                    { "type": "tool_use", "id": "e2", "name": "Edit", "input": { "file_path": "/repo/src/a.rs", "old_string": "x", "new_string": "y" } },
                    { "type": "tool_use", "id": "e_bad", "name": "Edit", "input": { "file_path": "/repo/src/failed.rs", "old_string": "a", "new_string": "b" } },
                    { "type": "tool_use", "id": "w1", "name": "Write", "input": { "file_path": "/repo/src/new.rs", "content": "fn main() {}" } }
                ]
            }
        }),
        json!({
            "type": "user",
            "timestamp": "2026-12-10T01:00:02.300Z",
            "message": {
                "role": "user",
                "content": [
                    { "type": "tool_result", "tool_use_id": "e2", "content": "ok", "is_error": false },
                    { "type": "tool_result", "tool_use_id": "e_bad", "content": "old_string not found", "is_error": true },
                    { "type": "tool_result", "tool_use_id": "w1", "content": "created", "is_error": false }
                ]
            }
        }),
        json!({
            "type": "assistant",
            "timestamp": "2026-12-10T01:00:04.500Z",
            "message": {
                "role": "assistant",
                "stop_reason": "end_turn",
                "content": [{ "type": "text", "text": "已经修好了。\n\n✓" }]
            }
        }),
        json!({
            "type": "user",
            "isMeta": true,
            "timestamp": "2026-12-10T01:00:05.000Z",
            "message": { "role": "user", "content": "meta ignored" }
        }),
        json!({
            "type": "user",
            "isCompactSummary": true,
            "timestamp": "2026-12-10T01:00:05.100Z",
            "message": { "role": "user", "content": "compact ignored" }
        }),
        json!({
            "type": "assistant",
            "isSidechain": true,
            "timestamp": "2026-12-10T01:00:05.200Z",
            "message": { "role": "assistant", "content": [{ "type": "text", "text": "subagent ignored" }] }
        }),
        json!({
            "type": "user",
            "origin": { "kind": "task-notification" },
            "timestamp": "2026-12-10T01:00:05.300Z",
            "message": { "role": "user", "content": "<task-notification>bg done</task-notification>" }
        }),
        json!({
            "type": "user",
            "timestamp": "2026-12-10T01:01:00.000Z",
            "message": {
                "role": "user",
                "content": "<command-name>/review</command-name><command-args>src/a.rs</command-args>"
            }
        }),
        json!({
            "type": "assistant",
            "timestamp": "2026-12-10T01:01:03.000Z",
            "message": {
                "role": "assistant",
                "content": [
                    { "type": "tool_use", "id": "m1", "name": "MultiEdit", "input": { "file_path": "/repo/src/a.rs", "edits": [] } },
                    { "type": "tool_use", "id": "nb1", "name": "NotebookEdit", "input": { "notebook_path": "/repo/demo.ipynb" } },
                    { "type": "text", "text": "复核通过，Tests ✓\n\n↩\u{FE0F}" }
                ]
            }
        }),
    ])
}

fn codex_normal_sample() -> String {
    let patch_multi = "*** Begin Patch\n*** Update File: src/lib.rs\n@@\n-a\n+b\n*** Add File: src/extra.rs\n+pub fn x() {}\n*** End Patch";
    let patch_bad = "*** Begin Patch\n*** Update File: src/rejected.rs\n@@\n-x\n+y\n*** End Patch";
    let patch_second = "*** Begin Patch\n*** Update File: src/lib.rs\n@@\n-b\n+c\n*** Move to: src/renamed.rs\n*** End Patch";
    join_lines(&[
        json!({
            "type": "session_meta",
            "timestamp": "2026-12-15T08:00:00.000Z",
            "payload": { "id": "codex-demo", "cwd": "/repo" }
        }),
        json!({
            "type": "response_item",
            "timestamp": "2026-12-15T08:00:00.100Z",
            "payload": { "type": "message", "role": "developer", "content": [{ "type": "input_text", "text": "system rules" }] }
        }),
        json!({
            "type": "response_item",
            "timestamp": "2026-12-15T08:00:00.200Z",
            "payload": {
                "type": "message",
                "role": "user",
                "content": [
                    { "type": "input_text", "text": "# AGENTS.md instructions for /repo\n<INSTRUCTIONS>\nrules\n</INSTRUCTIONS>" },
                    { "type": "input_text", "text": "<environment_context>\n<cwd>/repo</cwd>\n</environment_context>" }
                ]
            }
        }),
        json!({
            "type": "turn_context",
            "timestamp": "2026-12-15T08:00:00.300Z",
            "payload": { "model": "gpt-5.4-codex", "effort": "high" }
        }),
        json!({
            "type": "event_msg",
            "timestamp": "2026-12-15T08:00:01.000Z",
            "payload": { "type": "task_started" }
        }),
        json!({
            "type": "response_item",
            "timestamp": "2026-12-15T08:00:02.000Z",
            "payload": { "type": "message", "id": "u1", "role": "user", "content": [{ "type": "input_text", "text": "检查并修改模块" }] }
        }),
        json!({
            "type": "event_msg",
            "timestamp": "2026-12-15T08:00:02.010Z",
            "payload": { "type": "item_completed", "item": { "type": "UserMessage", "content": [{ "type": "text", "text": "检查并修改模块" }] } }
        }),
        json!({
            "type": "event_msg",
            "timestamp": "2026-12-15T08:00:03.000Z",
            "payload": { "type": "item_completed", "item": { "type": "AgentMessage", "content": [{ "type": "Text", "text": "正在修改文件。" }] } }
        }),
        json!({
            "type": "response_item",
            "timestamp": "2026-12-15T08:00:03.010Z",
            "payload": { "type": "message", "id": "a1", "role": "assistant", "content": [{ "type": "output_text", "text": "正在修改文件。" }] }
        }),
        json!({
            "type": "response_item",
            "timestamp": "2026-12-15T08:00:04.000Z",
            "payload": { "type": "custom_tool_call", "call_id": "p1", "name": "apply_patch", "input": patch_multi }
        }),
        json!({
            "type": "event_msg",
            "timestamp": "2026-12-15T08:00:04.050Z",
            "payload": {
                "type": "item_completed",
                "item": {
                    "type": "FileChange",
                    "changes": {
                        "src/lib.rs": { "unified_diff": "+b" },
                        "src/extra.rs": { "unified_diff": "+pub fn x() {}" }
                    }
                }
            }
        }),
        json!({
            "type": "response_item",
            "timestamp": "2026-12-15T08:00:04.100Z",
            "payload": { "type": "custom_tool_call_output", "call_id": "p1", "output": "Success." }
        }),
        json!({
            "type": "response_item",
            "timestamp": "2026-12-15T08:00:04.200Z",
            "payload": { "type": "custom_tool_call", "call_id": "p_bad", "name": "apply_patch", "input": patch_bad }
        }),
        json!({
            "type": "response_item",
            "timestamp": "2026-12-15T08:00:04.300Z",
            "payload": { "type": "custom_tool_call_output", "call_id": "p_bad", "output": "apply_patch verification failed: no match" }
        }),
        json!({
            "type": "event_msg",
            "timestamp": "2026-12-15T08:00:04.500Z",
            "payload": {
                "type": "item_completed",
                "item": {
                    "type": "FileChange",
                    "changes": {
                        "src/standalone.rs": { "unified_diff": "+ok" }
                    }
                }
            }
        }),
        json!({
            "type": "event_msg",
            "timestamp": "2026-12-15T08:00:05.000Z",
            "payload": { "type": "agent_message", "message": "已完成修改。\n\n✓" }
        }),
        json!({
            "type": "response_item",
            "timestamp": "2026-12-15T08:00:05.010Z",
            "payload": { "type": "message", "id": "a2", "role": "assistant", "phase": "final_answer", "content": [{ "type": "output_text", "text": "已完成修改。\n\n✓" }] }
        }),
        json!({
            "type": "event_msg",
            "timestamp": "2026-12-15T08:00:05.500Z",
            "payload": { "type": "task_complete", "last_agent_message": "已完成修改。\n\n✓" }
        }),
        json!({
            "type": "event_msg",
            "timestamp": "2026-12-15T08:01:00.000Z",
            "payload": { "type": "user_message", "message": "检查并修改模块" }
        }),
        json!({
            "type": "response_item",
            "timestamp": "2026-12-15T08:01:00.010Z",
            "payload": { "type": "message", "id": "u2", "role": "user", "content": [{ "type": "input_text", "text": "检查并修改模块" }] }
        }),
        json!({
            "type": "response_item",
            "timestamp": "2026-12-15T08:01:01.000Z",
            "payload": {
                "type": "function_call",
                "call_id": "p2",
                "name": "apply_patch",
                "arguments": serde_json::json!({ "patch": patch_second }).to_string()
            }
        }),
        json!({
            "type": "event_msg",
            "timestamp": "2026-12-15T08:01:02.000Z",
            "payload": { "type": "task_complete", "last_agent_message": "第二次也完成了。" }
        }),
    ])
}

#[test]
fn claude_parses_normal_turns_durations_and_modified_files() {
    let sample = claude_normal_sample();
    let summary = parse(Format::Claude, sample.as_bytes());
    assert_eq!(summary.skipped_lines, 0);
    assert_eq!(summary.dropped_turns, 0);
    assert!(!summary.files_truncated);
    assert_eq!(summary.turns.len(), 2);

    let first = &summary.turns[0];
    assert_eq!(first.index, 1);
    assert_eq!(first.prompt, Body { text: "修复解析器的边界问题".into(), truncated: false });
    assert_eq!(first.reply, Body { text: "先检查代码。\n\n已经修好了。".into(), truncated: false });
    assert_eq!(first.started_ms, parse_iso8601_ms("2026-12-10T01:00:00.000Z"));
    assert_eq!(first.ended_ms, parse_iso8601_ms("2026-12-10T01:00:04.500Z"));
    assert_eq!(first.duration_ms, Some(4_500));

    let second = &summary.turns[1];
    assert_eq!(second.index, 2);
    assert_eq!(second.prompt, Body { text: "/review src/a.rs".into(), truncated: false });
    assert_eq!(second.reply, Body { text: "复核通过，Tests ✓".into(), truncated: false });
    assert_eq!(second.duration_ms, Some(3_000));

    assert_eq!(
        summary.files,
        vec![
            FileEdit { path: "/repo/src/a.rs".into(), edits: 3 },
            FileEdit { path: "/repo/src/new.rs".into(), edits: 1 },
            FileEdit { path: "/repo/demo.ipynb".into(), edits: 1 },
        ]
    );
}

#[test]
fn claude_chunked_mid_line_utf8_crlf_and_bom_matches_whole() {
    let raw = format!("\u{feff}{}\r\n", claude_normal_sample().replace('\n', "\r\n"));
    let whole = parse(Format::Claude, raw.as_bytes());
    let by_lines = feed_by_lines(Format::Claude, Limits::default(), &raw);
    assert_eq!(by_lines, whole);
    for step in [1, 2, 3, 7, 19, 64, 257] {
        let chunked = feed_chunked(Format::Claude, Limits::default(), raw.as_bytes(), step);
        assert_eq!(chunked, whole, "step={step}");
    }
}

#[test]
fn claude_skips_bad_lines_invalid_utf8_unknown_types_and_half_lines() {
    let mut bytes = Vec::new();
    bytes.extend_from_slice(br#"not json at all"#);
    bytes.push(b'\n');
    bytes.extend_from_slice(b"{\"type\":\"user\",\"message\":{\"content\":\"bad \xFF\xFE utf8\"}}\n");
    bytes.extend_from_slice(b"12345\n[]\n\"text\"\nnull\n\n");
    bytes.extend_from_slice(br#"{"type":"progress","data":{"step":1}}"#);
    bytes.push(b'\n');
    bytes.extend_from_slice(r#"{"type":"user","timestamp":"2026-12-10T02:00:00Z","message":{"role":"user","content":"正常提问"}}"#.as_bytes());
    bytes.push(b'\n');
    bytes.extend_from_slice(r#"{"type":"assistant","timestamp":"2026-12-10T02:00:02Z","message":{"role":"assistant","content":[{"type":"text","text":"正常回复"}]}}"#.as_bytes());
    bytes.push(b'\n');
    bytes.extend_from_slice(br#"{"type":"user","message":{"content":"truncated half line"#);

    let summary = feed_chunked(Format::Claude, Limits::default(), &bytes, 11);
    assert_eq!(summary.turns.len(), 1);
    assert_eq!(summary.turns[0].prompt.text, "正常提问");
    assert_eq!(summary.turns[0].reply.text, "正常回复");
    assert_eq!(summary.turns[0].duration_ms, Some(2_000));
    assert_eq!(summary.skipped_lines, 7);
}

#[test]
fn claude_enforces_line_text_turn_and_file_limits() {
    let limits = Limits {
        max_line_bytes: 512,
        max_text_bytes: 16,
        max_turns: 2,
        max_files: 2,
    };
    let huge_line = format!(
        "{{\"type\":\"user\",\"message\":{{\"content\":\"{}\"}}}}",
        "x".repeat(2_000)
    );
    let mut rows = vec![
        json!({
            "type": "user",
            "timestamp": 1000,
            "message": { "role": "user", "content": "第一轮" }
        })
        .to_string(),
        json!({
            "type": "assistant",
            "timestamp": 2000,
            "message": {
                "role": "assistant",
                "content": [
                    { "type": "tool_use", "id": "t1", "name": "Edit", "input": { "file_path": "f1.rs" } },
                    { "type": "tool_use", "id": "t2", "name": "Write", "input": { "file_path": "f2.rs" } },
                    { "type": "tool_use", "id": "t3", "name": "Edit", "input": { "file_path": "f3.rs" } },
                    { "type": "text", "text": "一二三四五六七八九十" }
                ]
            }
        })
        .to_string(),
        huge_line,
        json!({
            "type": "user",
            "timestamp": 3000,
            "message": { "role": "user", "content": "你好世界你好世界" }
        })
        .to_string(),
        json!({
            "type": "assistant",
            "timestamp": 4500,
            "message": {
                "role": "assistant",
                "content": [
                    { "type": "tool_use", "id": "t4", "name": "Edit", "input": { "file_path": "f1.rs" } },
                    { "type": "text", "text": "前半段" }
                ]
            }
        })
        .to_string(),
        json!({
            "type": "assistant",
            "timestamp": 5000,
            "message": { "role": "assistant", "content": [{ "type": "text", "text": "后半段超长内容很多字" }] }
        })
        .to_string(),
        json!({
            "type": "user",
            "timestamp": 6000,
            "message": { "role": "user", "content": "第三轮" }
        })
        .to_string(),
        json!({
            "type": "assistant",
            "timestamp": 6250,
            "message": { "role": "assistant", "content": [{ "type": "text", "text": "短回复" }] }
        })
        .to_string(),
    ];
    rows.push(format!("{{\"type\":\"user\",\"content\":\"{}\"", "z".repeat(700)));
    let payload = rows.join("\n");

    let summary = feed_chunked(Format::Claude, limits, payload.as_bytes(), 37);
    assert_eq!(summary.skipped_lines, 2);
    assert_eq!(summary.dropped_turns, 1);
    assert_eq!(summary.turns.len(), 2);

    assert_eq!(summary.turns[0].index, 2);
    assert!(summary.turns[0].prompt.truncated);
    assert!(summary.turns[0].prompt.text.len() <= limits.max_text_bytes);
    assert_eq!(summary.turns[0].prompt.text, "你好世界你");
    assert!(summary.turns[0].reply.truncated);
    assert!(summary.turns[0].reply.text.len() <= limits.max_text_bytes);
    assert_eq!(summary.turns[0].reply.text, "前半段\n\n后");
    assert_eq!(summary.turns[0].duration_ms, Some(2_000));

    assert_eq!(summary.turns[1].index, 3);
    assert_eq!(summary.turns[1].prompt, Body { text: "第三轮".into(), truncated: false });
    assert_eq!(summary.turns[1].reply, Body { text: "短回复".into(), truncated: false });
    assert_eq!(summary.turns[1].duration_ms, Some(250));

    assert!(summary.files_truncated);
    assert_eq!(
        summary.files,
        vec![
            FileEdit { path: "f1.rs".into(), edits: 2 },
            FileEdit { path: "f2.rs".into(), edits: 1 },
        ]
    );
}

#[test]
fn claude_handles_missing_timestamps_and_turn_duration_fallback() {
    let lines = join_lines(&[
        json!({
            "type": "user",
            "message": { "role": "user", "content": "没有时间戳的问题" }
        }),
        json!({
            "type": "assistant",
            "message": {
                "role": "assistant",
                "content": [
                    { "type": "tool_use", "id": "c1", "name": "Edit", "input": { "file_path": "src/main.rs" } },
                    { "type": "text", "text": "没有时间戳的回答" }
                ]
            }
        }),
        json!({
            "type": "user",
            "message": { "role": "user", "content": "用 system 记录时长" }
        }),
        json!({
            "type": "assistant",
            "message": { "role": "assistant", "content": [{ "type": "text", "text": "完成" }] }
        }),
        json!({
            "type": "system",
            "subtype": "turn_duration",
            "durationMs": 1750
        }),
    ]);

    let summary = parse(Format::Claude, lines.as_bytes());
    assert_eq!(summary.turns.len(), 2);
    assert_eq!(summary.turns[0].started_ms, None);
    assert_eq!(summary.turns[0].ended_ms, None);
    assert_eq!(summary.turns[0].duration_ms, None);
    assert_eq!(summary.turns[0].prompt.text, "没有时间戳的问题");
    assert_eq!(summary.turns[0].reply.text, "没有时间戳的回答");
    assert_eq!(summary.turns[1].started_ms, None);
    assert_eq!(summary.turns[1].ended_ms, None);
    assert_eq!(summary.turns[1].duration_ms, Some(1_750));
    assert_eq!(summary.files, vec![FileEdit { path: "src/main.rs".into(), edits: 1 }]);
}

#[test]
fn claude_interrupt_bash_input_and_snapshot_work() {
    let lines = [
        json!({
            "type": "user",
            "timestamp": 1000,
            "message": { "role": "user", "content": "<bash-input>cargo test</bash-input><bash-stdout>ok</bash-stdout>" }
        }),
        json!({
            "type": "user",
            "timestamp": 1500,
            "message": { "role": "user", "content": "[Request interrupted by user for tool use]" }
        }),
        json!({
            "type": "user",
            "timestamp": 2000,
            "message": { "role": "user", "content": "继续" }
        }),
        json!({
            "type": "assistant",
            "timestamp": 1800,
            "message": { "role": "assistant", "content": [{ "type": "text", "text": "时钟倒退测试" }] }
        }),
    ];
    let mut reader = Reader::new(Format::Claude);
    assert_eq!(reader.format(), Format::Claude);
    assert_eq!(reader.limits(), Limits::default());
    reader.feed_line(&lines[0].to_string());
    let mid = reader.snapshot();
    assert_eq!(mid.turns.len(), 1);
    assert_eq!(mid.turns[0].prompt.text, "cargo test");
    assert_eq!(mid.turns[0].duration_ms, None);
    for row in &lines[1..] {
        reader.feed_line(&row.to_string());
    }
    let summary = reader.finish();
    assert_eq!(summary.turns.len(), 2);
    assert_eq!(summary.turns[0].duration_ms, Some(500));
    assert_eq!(summary.turns[1].prompt.text, "继续");
    assert_eq!(summary.turns[1].reply.text, "时钟倒退测试");
    assert_eq!(summary.turns[1].duration_ms, None);
}

#[test]
fn codex_parses_normal_mixed_formats_dedup_durations_and_files() {
    let sample = codex_normal_sample();
    let summary = parse(Format::Codex, sample.as_bytes());
    assert_eq!(summary.skipped_lines, 0);
    assert_eq!(summary.dropped_turns, 0);
    assert!(!summary.files_truncated);
    assert_eq!(summary.turns.len(), 2);

    let first = &summary.turns[0];
    assert_eq!(first.index, 1);
    assert_eq!(first.prompt, Body { text: "检查并修改模块".into(), truncated: false });
    assert_eq!(first.reply, Body { text: "正在修改文件。\n\n已完成修改。".into(), truncated: false });
    assert_eq!(first.started_ms, parse_iso8601_ms("2026-12-15T08:00:02.000Z"));
    assert_eq!(first.ended_ms, parse_iso8601_ms("2026-12-15T08:00:05.500Z"));
    assert_eq!(first.duration_ms, Some(3_500));

    let second = &summary.turns[1];
    assert_eq!(second.index, 2);
    assert_eq!(second.prompt, Body { text: "检查并修改模块".into(), truncated: false });
    assert_eq!(second.reply, Body { text: "第二次也完成了。".into(), truncated: false });
    assert_eq!(second.duration_ms, Some(2_000));

    assert_eq!(
        summary.files,
        vec![
            FileEdit { path: "src/lib.rs".into(), edits: 2 },
            FileEdit { path: "src/extra.rs".into(), edits: 1 },
            FileEdit { path: "src/standalone.rs".into(), edits: 1 },
            FileEdit { path: "src/renamed.rs".into(), edits: 1 },
        ]
    );
}

#[test]
fn codex_chunked_mid_line_utf8_and_crlf_matches_whole() {
    let raw = format!("\u{feff}{}\r\n", codex_normal_sample().replace('\n', "\r\n"));
    let whole = parse(Format::Codex, raw.as_bytes());
    let by_lines = feed_by_lines(Format::Codex, Limits::default(), &raw);
    assert_eq!(by_lines, whole);
    for step in [1, 2, 5, 13, 41, 128] {
        let chunked = feed_chunked(Format::Codex, Limits::default(), raw.as_bytes(), step);
        assert_eq!(chunked, whole, "step={step}");
    }
}

#[test]
fn codex_skips_bad_lines_invalid_utf8_unknown_types_and_half_lines() {
    let mut bytes = Vec::new();
    bytes.extend_from_slice(b"{broken json\n");
    bytes.extend_from_slice(b"{\"type\":\"event_msg\",\"payload\":{\"type\":\"user_message\",\"message\":\"\x80\x81\"}}\n");
    bytes.extend_from_slice(b"42\n");
    bytes.extend_from_slice(br#"{"type":"unknown_top","payload":{"type":"something"}}"#);
    bytes.push(b'\n');
    bytes.extend_from_slice(br#"{"type":"event_msg","payload":{"type":"rate_limits","left":99}}"#);
    bytes.push(b'\n');
    bytes.extend_from_slice(r#"{"type":"event_msg","timestamp":"2026-12-15T09:00:00Z","payload":{"type":"user_message","message":"跑测试"}}"#.as_bytes());
    bytes.push(b'\n');
    bytes.extend_from_slice(r#"{"type":"event_msg","timestamp":"2026-12-15T09:00:01.250Z","payload":{"type":"agent_message","message":"全部通过"}}"#.as_bytes());
    bytes.push(b'\n');
    bytes.extend_from_slice(br#"{"type":"event_msg","payload":{"type":"task_comp"#);

    let summary = feed_chunked(Format::Codex, Limits::default(), &bytes, 9);
    assert_eq!(summary.turns.len(), 1);
    assert_eq!(summary.turns[0].prompt.text, "跑测试");
    assert_eq!(summary.turns[0].reply.text, "全部通过");
    assert_eq!(summary.turns[0].duration_ms, Some(1_250));
    assert_eq!(summary.skipped_lines, 4);
}

#[test]
fn codex_enforces_line_text_turn_and_file_limits() {
    let limits = Limits {
        max_line_bytes: 512,
        max_text_bytes: 12,
        max_turns: 2,
        max_files: 2,
    };
    let huge = format!(
        "{{\"type\":\"event_msg\",\"payload\":{{\"type\":\"agent_message\",\"message\":\"{}\"}}}}",
        "a".repeat(1_500)
    );
    let patch_a = "*** Begin Patch\n*** Update File: a.rs\n@@\n-1\n+2\n*** Update File: b.rs\n@@\n-1\n+2\n*** Update File: c.rs\n@@\n-1\n+2\n*** End Patch";
    let patch_b = "*** Begin Patch\n*** Update File: a.rs\n@@\n-2\n+3\n*** End Patch";
    let payload = [
        json!({ "type": "event_msg", "timestamp": 100, "payload": { "type": "user_message", "message": "t1" } }).to_string(),
        json!({ "type": "response_item", "timestamp": 200, "payload": { "type": "custom_tool_call", "call_id": "1", "name": "apply_patch", "input": patch_a } }).to_string(),
        json!({ "type": "event_msg", "timestamp": 300, "payload": { "type": "task_complete" } }).to_string(),
        huge,
        json!({ "type": "event_msg", "timestamp": 400, "payload": { "type": "user_message", "message": "🙂🙂🙂🙂" } }).to_string(),
        json!({ "type": "event_msg", "timestamp": 500, "payload": { "type": "agent_message", "message": "abcdefghijklmno" } }).to_string(),
        json!({ "type": "response_item", "timestamp": 600, "payload": { "type": "custom_tool_call", "call_id": "2", "name": "apply_patch", "input": patch_b } }).to_string(),
        json!({ "type": "event_msg", "timestamp": 700, "payload": { "type": "task_complete" } }).to_string(),
        json!({ "type": "event_msg", "timestamp": 800, "payload": { "type": "user_message", "message": "t3" } }).to_string(),
        json!({ "type": "event_msg", "timestamp": 950, "payload": { "type": "agent_message", "message": "ok" } }).to_string(),
    ]
    .join("\n");

    let summary = feed_chunked(Format::Codex, limits, payload.as_bytes(), 23);
    assert_eq!(summary.skipped_lines, 1);
    assert_eq!(summary.dropped_turns, 1);
    assert_eq!(summary.turns.len(), 2);

    assert_eq!(summary.turns[0].index, 2);
    assert_eq!(summary.turns[0].prompt, Body { text: "🙂🙂🙂".into(), truncated: true });
    assert_eq!(summary.turns[0].reply, Body { text: "abcdefghijkl".into(), truncated: true });
    assert_eq!(summary.turns[0].duration_ms, Some(300));

    assert_eq!(summary.turns[1].index, 3);
    assert_eq!(summary.turns[1].prompt, Body { text: "t3".into(), truncated: false });
    assert_eq!(summary.turns[1].reply, Body { text: "ok".into(), truncated: false });
    assert_eq!(summary.turns[1].duration_ms, Some(150));

    assert!(summary.files_truncated);
    assert_eq!(
        summary.files,
        vec![
            FileEdit { path: "a.rs".into(), edits: 2 },
            FileEdit { path: "b.rs".into(), edits: 1 },
        ]
    );
}

#[test]
fn codex_handles_missing_timestamps_and_task_started_fallback() {
    let lines = join_lines(&[
        json!({
            "type": "event_msg",
            "payload": { "type": "user_message", "message": "无时间戳提问" }
        }),
        json!({
            "type": "response_item",
            "payload": {
                "type": "custom_tool_call",
                "call_id": "u1",
                "name": "apply_patch",
                "input": "--- a/src/u.rs\n+++ b/src/u.rs\n@@ -1 +1 @@\n-a\n+b"
            }
        }),
        json!({
            "type": "event_msg",
            "payload": { "type": "agent_message", "message": "无时间戳回复" }
        }),
        json!({
            "type": "event_msg",
            "payload": { "type": "task_complete" }
        }),
        json!({
            "type": "event_msg",
            "timestamp": "2026-12-15T10:00:00+08:00",
            "payload": { "type": "task_started" }
        }),
        json!({
            "type": "event_msg",
            "payload": { "type": "user_message", "message": "仅 task_started 有时间" }
        }),
        json!({
            "type": "event_msg",
            "timestamp": "2026-12-15T10:00:05+08:00",
            "payload": { "type": "agent_message", "message": "完成" }
        }),
    ]);

    let summary = parse(Format::Codex, lines.as_bytes());
    assert_eq!(summary.turns.len(), 2);
    assert_eq!(summary.turns[0].started_ms, None);
    assert_eq!(summary.turns[0].ended_ms, None);
    assert_eq!(summary.turns[0].duration_ms, None);
    assert_eq!(summary.turns[0].prompt.text, "无时间戳提问");
    assert_eq!(summary.turns[0].reply.text, "无时间戳回复");

    assert_eq!(summary.turns[1].duration_ms, Some(5_000));
    assert_eq!(summary.files, vec![FileEdit { path: "src/u.rs".into(), edits: 1 }]);
}

#[test]
fn timestamp_parser_validates_calendar_offsets_and_fractions() {
    assert_eq!(parse_iso8601_ms("1970-01-01T00:00:00Z"), Some(0));
    assert_eq!(parse_iso8601_ms("1970-01-01T00:00:01.5Z"), Some(1_500));
    assert_eq!(parse_iso8601_ms("1970-01-01T00:00:01.05Z"), Some(1_050));
    assert_eq!(parse_iso8601_ms("1970-01-01T00:00:01.123999Z"), Some(1_123));
    assert_eq!(parse_iso8601_ms("1970-01-01T08:00:00+08:00"), Some(0));
    assert_eq!(parse_iso8601_ms("1970-01-01 08:00:00+0800"), Some(0));
    assert!(parse_iso8601_ms("2024-02-29T12:00:00Z").is_some());
    assert_eq!(parse_iso8601_ms("2025-02-29T12:00:00Z"), None);
    assert_eq!(parse_iso8601_ms("2026-12-10T01:00:00Zextra"), None);
    assert_eq!(parse_iso8601_ms("2026-12-10T01:00:00.Z"), None);
    assert_eq!(parse_iso8601_ms("1969-12-31T23:59:59Z"), None);
    assert_eq!(parse_timestamp_ms(&json!(1_700_000_000_000u64)), Some(1_700_000_000_000));
    assert_eq!(parse_timestamp_ms(&json!(-5)), None);
    assert_eq!(parse_timestamp_ms(&json!(null)), None);
}

#[test]
fn zero_limits_do_not_panic_and_track_drops() {
    let limits = Limits {
        max_line_bytes: 4096,
        max_text_bytes: 0,
        max_turns: 0,
        max_files: 0,
    };
    let summary = feed_chunked(Format::Claude, limits, claude_normal_sample().as_bytes(), 17);
    assert!(summary.turns.is_empty());
    assert_eq!(summary.dropped_turns, 2);
    assert!(summary.files.is_empty());
    assert!(summary.files_truncated);
}

#[test]
fn words_that_only_mention_a_tag_or_an_interrupt_are_kept() {
    let asked = "这个 <system-reminder> 标签和 [Request interrupted by user] 是怎么来的";
    let said = "`<system-reminder>` 由客户端插入。\n\n后面的话还在。";
    let lines = [
        serde_json::json!({ "type": "user", "message": { "role": "user", "content": asked } }),
        serde_json::json!({ "type": "assistant", "message": { "role": "assistant", "content": said } }),
    ];
    let bytes: String = lines.iter().map(|line| format!("{line}\n")).collect();
    let summary = super::parse(super::Format::Claude, bytes.as_bytes());
    assert_eq!(summary.turns.len(), 1);
    assert_eq!(summary.turns[0].prompt.text, asked);
    assert_eq!(summary.turns[0].reply.text, said);
}
