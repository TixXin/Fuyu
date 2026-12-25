mod support;

use fuyu_system_relay::Reply;
use serde_json::{Value, json};
use support::World;

fn request(tool: &str, input: Value) -> Value {
    json!({ "session_id": "s", "hook_event_name": "PreToolUse", "cwd": "C:/work/app", "permission_mode": "off", "tool_name": tool, "tool_input": input })
}

#[test]
fn an_approval_shows_the_command_and_allow_goes_back() {
    let mut world = World::new(None);
    world.ask("1", request("Execute", json!({ "command": "cargo publish" })));
    assert_eq!(world.strip(), "Droid 等你确认");
    assert!(world.shows("想运行 Execute") && world.shows("cargo publish") && !world.shows("总是允许"));
    assert!(world.relay.answered().is_empty());
    world.click("允许");
    let answered = world.relay.answered();
    assert_eq!((answered[0].reply.clone(), answered[0].digest.as_str()), (Reply::Allow, "digest-1"));
    assert!(world.fake.banner("approval").is_none());
}

#[test]
fn a_new_file_is_shown_whole_and_deny_goes_back() {
    let mut world = World::new(None);
    world.ask("1", request("Create", json!({ "file_path": "a.rs", "content": "fn main() {}" })));
    assert!(world.shows("fn main() {}"), "{:?}", world.texts());
    world.click("拒绝");
    assert_eq!(world.relay.answered()[0].reply, Reply::Deny(None));
}

#[test]
fn a_tool_that_ran_without_an_answer_takes_its_card_away() {
    let mut world = World::new(None);
    let input = json!({ "command": "ls" });
    world.ask("1", request("Execute", input.clone()));
    world.says("PostToolUse", json!({ "tool_name": "Execute", "tool_input": input }));
    assert_eq!(world.relay.answered()[0].reply, Reply::HandBack);
    assert!(world.fake.banner("approval").is_none());
}
