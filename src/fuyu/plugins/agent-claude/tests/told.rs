mod support;

use serde_json::{Value, json};
use support::World;

const RECORD: &str = "C:/home/.claude/projects/app/s.jsonl";
const PEER: &str = "<cross-session-message from=\"local_7efb45f5\" from-name=\"[推手] 推 PR\">\n合入了\n</cross-session-message>\n\nThis came from another Claude session — not typed by your user.";

fn detail(name: &str, input: Value) -> String {
    let mut world = World::new(None);
    world.says("UserPromptSubmit", json!({ "prompt": "看一下" }));
    world.says("PreToolUse", json!({ "tool_name": name, "tool_input": input }));
    world.session("s").detail
}

#[test]
fn a_message_of_another_session_names_nothing_and_the_record_gives_the_name() {
    let mut world = World::new(None);
    world.says("UserPromptSubmit", json!({ "prompt": PEER }));
    let session = world.session("s");
    assert_eq!((session.title.as_str(), session.last_prompt.as_str(), session.detail.as_str()), ("", "", ""));
    let record = [
        json!({ "type": "custom-title", "customTitle": "[设计] 会话总插件" }),
        json!({ "type": "assistant", "effort": "high", "message": { "model": "claude-opus-5-6", "usage": { "input_tokens": 10, "cache_read_input_tokens": 399_990 } } }),
    ];
    world.fs.put(RECORD, record.map(|line| line.to_string()).join("\n"));
    world.says("UserPromptSubmit", json!({ "prompt": PEER, "transcript_path": RECORD }));
    let session = world.session("s");
    assert_eq!(session.title, "[设计] 会话总插件");
    assert_eq!(session.facts, ["Opus 5.6 · high"]);
    assert_eq!((session.context_used, session.context_window), (400_000, 1_000_000));
}

#[test]
fn an_answer_that_asks_is_told_by_its_question_and_another_by_its_summary() {
    for (reply, said, asks) in [
        ("## 做完了 **两件**事\n\n细节\n\n要现在发吗？\n\n↩", "要现在发吗？", true),
        ("## 做完了 **两件**事\n\n细节\n\n✓", "好了", false),
        ("↩", "好了", true),
    ] {
        let mut world = World::new(None);
        world.says("UserPromptSubmit", json!({ "prompt": "看一下" }));
        world.says("PreToolUse", json!({ "tool_name": "mcp__ccd_turn__wrap_up", "tool_input": { "recap": "好了" } }));
        world.says("Stop", json!({ "last_assistant_message": reply }));
        let session = world.session("s");
        assert_eq!((session.last_reply.as_str(), session.your_turn), (said, asks));
    }
}

#[test]
fn a_tool_is_told_in_words_and_never_as_json() {
    assert_eq!(detail("Bash", json!({ "command": "cd /a; git log | cat", "description": "看提交记录" })), "Bash 看提交记录");
    assert_eq!(detail("Bash", json!({ "command": "cd /a\ngit log" })), "Bash cd /a; git log");
    assert_eq!(detail("mcp__ccd_turn__update_plan", json!({ "intro": "先看代码", "items": [] })), "update_plan 先看代码");
    assert_eq!(detail("mcp__ccd_turn__update_plan", json!({ "advance": true })), "update_plan");
    assert_eq!(detail("mcp__ccd_turn__wrap_up", json!({ "recap": "**已定**：见 [方案](a.md)" })), "已定：见 方案");
    assert_eq!(detail("SendMessage", json!({ "to": "a", "message": "编好了" })), "编好了");
    assert_eq!(detail("Agent", json!({ "description": "查资料", "prompt": "…" })), "Agent 查资料");
    assert_eq!(detail("Read", json!({ "file_path": "/a/b.rs" })), "Read /a/b.rs");
}

#[test]
fn the_context_and_model_are_read_again_while_it_works_but_not_after_every_tool() {
    let mut world = World::new(None);
    let record = |used: u64| json!({ "type": "assistant", "message": { "model": "claude-opus-5-6", "usage": { "input_tokens": used } } }).to_string();
    world.fs.put(RECORD, record(10_000));
    world.says("UserPromptSubmit", json!({ "prompt": "做", "transcript_path": RECORD }));
    world.fs.put(RECORD, record(20_000));
    for (passes, used) in [(5_000, 10_000), (30_000, 20_000)] {
        world.fake.pass(passes);
        world.says("PostToolUse", json!({ "tool_name": "Read", "tool_input": { "file_path": "a" }, "transcript_path": RECORD }));
        assert_eq!(world.session("s").context_used, used);
    }
}
