mod support;

use std::collections::BTreeMap;

use fuyu_contracts_agents::Status;
use serde_json::{Value, json};
use support::World;

const MINUTE_MS: u64 = 60_000;

fn wrote(world: &World, id: &str, asked_ms: u64, reply: &str) {
    let lines = [
        json!({ "type": "custom-title", "customTitle": "旧名字" }),
        json!({ "type": "user", "timestamp": asked_ms, "cwd": "C:/work/app/src", "message": { "content": "哪 7 个插件？" } }),
        json!({ "type": "assistant", "timestamp": asked_ms + 9_000, "message": { "stop_reason": "end_turn", "content": [{ "type": "text", "text": reply }] } }),
    ];
    let text = lines.map(|line: Value| line.to_string()).join("\n") + "\n";
    world.fs.put(&format!("C:/home/.claude/projects/C--work-app/{id}.jsonl"), text);
}

fn in_the_app(world: &World, local: &str, cli: &str, title: &str, archived: bool) {
    let text = json!({ "sessionId": local, "cliSessionId": cli, "title": title, "isArchived": archived }).to_string();
    world.fs.put(&format!("C:/home/AppData/Roaming/Claude/claude-code-sessions/org/account/{local}.json"), text);
}

fn read_again(world: &mut World) {
    world.fake.change_settings(BTreeMap::new());
}

#[test]
fn a_conversation_the_hooks_never_told_of_is_listed_as_the_app_calls_it() {
    let mut world = World::new(None);
    let now = world.fake.now();
    wrote(&world, "before", now - 60 * MINUTE_MS, "这 7 个。\n\n要改吗？\n\n↩");
    wrote(&world, "archived", now - 60 * MINUTE_MS, "好了\n\n✓");
    wrote(&world, "old", now - 25 * 60 * MINUTE_MS, "好了\n\n✓");
    in_the_app(&world, "local_1", "before", "[发布] 推进与发版", false);
    in_the_app(&world, "local_2", "archived", "收起来的", true);
    read_again(&mut world);
    let ids: Vec<String> = world.sessions().into_iter().map(|one| one.id).collect();
    assert_eq!(ids, ["before"]);
    let one = world.session("before");
    assert_eq!((one.title.as_str(), one.folder.as_str(), one.last_reply.as_str()), ("[发布] 推进与发版", "C:/work/app", "要改吗？"));
    assert_eq!((one.status, one.your_turn, one.updated_ms), (Status::Done, true, now - 60 * MINUTE_MS + 9_000));
    assert_eq!(one.link, "claude://claude.ai/epitaxy/local_1");
    assert!(one.record.ends_with("before.jsonl"));
}

#[test]
fn a_turn_whose_end_was_missed_is_over_once_the_record_says_so() {
    for (later, status) in [(30_000, Status::Working), (54 * MINUTE_MS, Status::Done)] {
        let mut world = World::new(None);
        world.says("UserPromptSubmit", json!({ "prompt": "做" }));
        let asked = world.fake.now();
        wrote(&world, "s", asked, "做完了\n\n✓");
        world.fake.pass(20_000);
        world.says("PreToolUse", json!({ "tool_name": "Read", "tool_input": { "file_path": "a" } }));
        world.fake.pass(later);
        read_again(&mut world);
        let one = world.session("s");
        assert_eq!(one.status, status, "{later}");
        if status == Status::Done {
            assert_eq!((one.last_reply.as_str(), one.updated_ms), ("做完了", asked + 9_000));
        }
    }
}

#[test]
fn the_name_follows_the_app() {
    let mut world = World::new(None);
    in_the_app(&world, "local_1", "s", "[发布] 推 PR", false);
    world.says("UserPromptSubmit", json!({ "prompt": "做" }));
    let record = "C:/home/.claude/projects/C--work-app/s.jsonl";
    wrote(&world, "s", world.fake.now(), "好");
    world.says("Stop", json!({ "transcript_path": record }));
    assert_eq!(world.session("s").title, "[发布] 推 PR");
    in_the_app(&world, "local_1", "s", "[推手] 推 PR", false);
    world.says("UserPromptSubmit", json!({ "prompt": "再做", "transcript_path": record }));
    assert_eq!(world.session("s").title, "[推手] 推 PR");
}

#[test]
fn a_finished_conversation_found_in_the_records_tells_its_model_pace_and_context() {
    let mut world = World::new(None);
    let asked = world.fake.now() - 60 * MINUTE_MS;
    let lines = [
        json!({ "type": "user", "timestamp": asked, "cwd": "C:/work/app", "message": { "content": "做" } }),
        json!({ "type": "assistant", "timestamp": asked + 10_000, "effort": "high", "message": {
            "id": "m", "model": "claude-opus-5-6", "stop_reason": "end_turn", "content": [{ "type": "text", "text": "好了\n\n✓" }],
            "usage": { "input_tokens": 50_000, "output_tokens": 800 },
        } }),
    ];
    world.fs.put("C:/home/.claude/projects/C--work-app/before.jsonl", lines.map(|line: Value| line.to_string()).join("\n") + "\n");
    read_again(&mut world);
    let one = world.session("before");
    assert_eq!((one.status, one.speed, one.context_used), (Status::Done, 80, 50_000));
    assert_eq!(one.facts, ["Opus 5.6 · high"]);
}
