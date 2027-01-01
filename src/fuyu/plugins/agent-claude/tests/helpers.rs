mod support;

use std::collections::BTreeMap;

use fuyu_contracts_agents::Status;
use fuyu_system_base::timer::{Due, TimerV1};
use serde_json::{Value, json};
use support::World;

const MINUTE_MS: u64 = 60_000;
const RECORD: &str = "C:/home/.claude/projects/C--work-app/s.jsonl";

fn helper_file(world: &World, folder: &str, about: Value, last: Value) {
    let path = format!("C:/home/.claude/projects/C--work-app/s/subagents/{folder}agent-h1");
    let tool = last["tool"].as_str().unwrap_or("Read");
    let lines = [
        json!({ "type": "assistant", "isSidechain": true, "message": { "stop_reason": "tool_use", "content": [{ "type": "tool_use", "name": tool }] } }),
        json!({ "type": "user", "isSidechain": true, "message": { "content": [{ "type": "tool_result", "content": "ok" }] } }),
        json!({ "type": "attachment" }),
    ];
    world.fs.put(&format!("{path}.meta.json"), about.to_string());
    world.fs.put(&format!("{path}.jsonl"), lines.map(|line| line.to_string()).join("\n") + "\n");
}

fn started() -> World {
    let mut world = World::new(None);
    world.says("UserPromptSubmit", json!({ "prompt": "查一下", "transcript_path": RECORD }));
    world.says("SubagentStart", json!({ "agent_id": "h1", "agent_type": "web-fetch" }));
    world.says("PreToolUse", json!({ "agent_id": "h1", "agent_type": "web-fetch", "tool_name": "Read", "tool_input": { "file_path": "a" } }));
    world
}

fn ring(world: &mut World) {
    let due = Due::new("stale".to_owned(), 1, 0, 0).with_missed(false);
    assert_eq!(world.fake.emit(TimerV1::due(), &due), 1);
}

#[test]
fn a_helper_is_called_what_it_was_sent_to_do() {
    let mut world = started();
    helper_file(&world, "", json!({ "agentType": "web-fetch", "description": "读手册热键章节" }), json!({}));
    world.says("PostToolUse", json!({ "agent_id": "h1", "agent_type": "web-fetch", "tool_name": "Read" }));
    let helper = world.session("h1");
    assert_eq!((helper.title.as_str(), helper.status, helper.ended), ("读手册热键章节", Status::Working, false));
}

#[test]
fn a_helper_whose_end_was_missed_is_over_once_its_files_say_so() {
    let done = [
        ("", json!({ "description": "读", "finished": true }), json!({})),
        ("workflows/wf_1/", json!({ "description": "查" }), json!({ "tool": "StructuredOutput" })),
    ];
    for (folder, about, last) in done {
        let mut world = started();
        helper_file(&world, folder, about, last);
        world.fake.pass(2 * MINUTE_MS);
        world.fake.change_settings(BTreeMap::new());
        let helper = world.session("h1");
        assert_eq!((helper.status, helper.ended), (Status::Done, true), "{folder}");
    }
}

#[test]
fn a_helper_that_ended_before_it_had_a_name_gets_one() {
    let mut world = started();
    world.says("SubagentStop", json!({ "agent_id": "h1", "agent_type": "web-fetch" }));
    assert_eq!(world.session("h1").title, "web-fetch");
    helper_file(&world, "", json!({ "description": "读手册" }), json!({}));
    world.fake.change_settings(BTreeMap::new());
    let helper = world.session("h1");
    assert_eq!((helper.title.as_str(), helper.status, helper.ended), ("读手册", Status::Done, true));
}

#[test]
fn a_helper_that_still_works_goes_on_then_counts_as_silent_and_at_last_as_lost() {
    let mut world = started();
    helper_file(&world, "", json!({ "description": "读" }), json!({}));
    world.fake.pass(9 * MINUTE_MS);
    ring(&mut world);
    assert!(!world.session("h1").stale && !world.session("s").stale);
    world.fake.pass(2 * MINUTE_MS);
    ring(&mut world);
    assert!(world.session("h1").stale && world.session("h1").status == Status::Working);
    world.fake.pass(50 * MINUTE_MS);
    ring(&mut world);
    assert!(world.session("h1").ended && !world.session("h1").stale);
}

#[test]
fn a_session_is_silent_after_ten_minutes_unless_it_waits_for_its_own_work() {
    for (reply, stale) in [("", true), ("在后台编译\n\n⋯", false)] {
        let mut world = World::new(None);
        world.says("UserPromptSubmit", json!({ "prompt": "做" }));
        if !reply.is_empty() {
            world.says("Stop", json!({ "last_assistant_message": reply }));
        }
        world.fake.pass(11 * MINUTE_MS);
        ring(&mut world);
        let one = world.session("s");
        assert_eq!((one.status, one.stale), (Status::Working, stale), "{reply}");
    }
}

#[test]
fn a_turn_whose_start_was_missed_is_timed_from_when_it_was_noticed_and_then_from_its_record() {
    let mut world = World::new(None);
    world.says("UserPromptSubmit", json!({ "prompt": "第二步", "transcript_path": RECORD }));
    world.says("Stop", json!({ "last_assistant_message": "好了\n\n✓" }));
    world.fake.pass(60 * MINUTE_MS);
    let asked = world.fake.now();
    let line = |kind: &str, at: u64, message: Value| json!({ "type": kind, "timestamp": at, "cwd": "C:/work/app", "message": message }).to_string();
    let text = [
        line("user", asked, json!({ "content": "第三步" })),
        line("assistant", asked + 3 * MINUTE_MS, json!({ "stop_reason": "tool_use", "content": [{ "type": "tool_use", "name": "Bash", "input": { "command": "ls" } }] })),
    ];
    world.fake.pass(3 * MINUTE_MS);
    world.says("PreToolUse", json!({ "tool_name": "Bash", "tool_input": { "command": "ls" } }));
    assert_eq!(world.session("s").turn_ms, asked + 3 * MINUTE_MS);
    world.fs.put(RECORD, text.join("\n") + "\n");
    world.fake.change_settings(BTreeMap::new());
    assert_eq!((world.session("s").status, world.session("s").turn_ms), (Status::Working, asked));
}
