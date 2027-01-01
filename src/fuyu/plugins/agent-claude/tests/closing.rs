mod support;

use std::collections::BTreeMap;

use fuyu_contracts_agents::Status;
use serde_json::{Value, json};
use support::World;

const WRAP_UP: &str = "mcp__ccd_turn__wrap_up";
const REPLY: &str = "好，不加。\n\n别的都好。";

fn ended(closing: Value, reply: &str) -> World {
    let mut world = World::new(None);
    world.says("UserPromptSubmit", json!({ "prompt": "做" }));
    world.says("PreToolUse", json!({ "tool_name": WRAP_UP, "tool_input": closing }));
    world.says("Stop", json!({ "last_assistant_message": reply }));
    world
}

#[test]
fn a_turn_comes_down_to_what_the_agent_says_it_does() {
    let yours = format!("{REPLY}\n\n↩");
    for (closing, reply, told) in [
        (json!({ "recap": "已推到 main。付款还没人测过，要你试一笔。" }), yours.as_str(), "付款还没人测过，要你试一笔。"),
        (json!({ "recap": "写好了。", "ask": "要接着做第 3 步吗？" }), yours.as_str(), "要接着做第 3 步吗？"),
        (json!({ "recap": "0.1.4 已公开。没有遗留。" }), REPLY, "0.1.4 已公开。没有遗留。"),
        (json!({}), REPLY, "好，不加。"),
    ] {
        assert_eq!(ended(closing, reply).session("s").last_reply, told);
    }
}

#[test]
fn what_an_earlier_turn_came_down_to_does_not_stay() {
    let mut world = ended(json!({ "recap": "第一轮。" }), REPLY);
    world.says("PreToolUse", json!({ "tool_name": "Read", "tool_input": { "file_path": "a" } }));
    world.says("Stop", json!({ "last_assistant_message": "第二轮好了。" }));
    assert_eq!(world.session("s").last_reply, "第二轮好了。");
}

#[test]
fn a_finished_session_takes_its_summary_from_the_record() {
    let mut world = World::new(None);
    let record = "C:/home/.claude/projects/C--work-app/s.jsonl";
    world.says("UserPromptSubmit", json!({ "prompt": "做", "transcript_path": record }));
    let at = world.fake.now();
    world.says("Stop", json!({ "last_assistant_message": REPLY }));
    assert_eq!(world.session("s").last_reply, "好，不加。");
    let lines = [
        json!({ "type": "user", "timestamp": at, "cwd": "C:/work/app", "message": { "content": "做" } }),
        json!({ "type": "assistant", "timestamp": at, "message": { "stop_reason": "tool_use", "content": [{ "type": "tool_use", "name": WRAP_UP, "input": { "recap": "0.1.4 已公开。" } }] } }),
        json!({ "type": "assistant", "timestamp": at, "message": { "stop_reason": "end_turn", "content": [{ "type": "text", "text": REPLY }] } }),
    ];
    world.fs.put(record, lines.map(|line| line.to_string()).join("\n") + "\n");
    world.fake.change_settings(BTreeMap::new());
    assert_eq!(world.session("s").last_reply, "0.1.4 已公开。");
}

#[test]
fn a_question_stays_readable_when_claude_says_it_needs_leave() {
    let mut world = World::new(None);
    world.says("UserPromptSubmit", json!({ "prompt": "做" }));
    world.says("PreToolUse", json!({ "tool_name": "AskUserQuestion", "tool_input": { "questions": [{ "question": "先修哪条？", "options": [] }] } }));
    world.says("Notification", json!({ "message": "Claude needs your permission to use AskUserQuestion" }));
    let one = world.session("s");
    assert_eq!((one.status, one.detail.as_str()), (Status::Waiting, "AskUserQuestion 先修哪条？"));
}

#[test]
fn a_session_that_only_goes_on_is_told_of_less_often() {
    let mut world = World::new(None);
    world.says("UserPromptSubmit", json!({ "prompt": "做" }));
    world.fake.pass(10_000);
    let read = json!({ "tool_name": "Read", "tool_input": { "file_path": "a" } });
    world.says("PreToolUse", read.clone());
    let puts = |world: &World| world.fake.calls().iter().filter(|call| call.service == "agents.harness/v1" && call.method == "put").count();
    let before = puts(&world);
    world.fake.pass(1_000);
    world.says("PostToolUse", read.clone());
    assert_eq!(puts(&world), before);
    world.fake.pass(5_000);
    world.says("PostToolUse", read);
    assert_eq!((puts(&world), world.session("s").updated_ms), (before + 1, world.fake.now()));
}
