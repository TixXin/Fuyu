mod support;

use fuyu_system_relay::Reply;
use serde_json::{Value, json};
use support::World;

fn request(tool: &str, input: Value) -> Value {
    json!({ "session_id": "s", "hook_event_name": "PermissionRequest", "cwd": "C:/work/app", "tool_name": tool, "tool_input": input })
}

#[test]
fn an_approval_shows_the_command_and_allow_goes_back() {
    let mut world = World::new(None);
    world.ask("1", request("bash", json!({ "command": "cargo publish" })));
    assert_eq!(world.strip(), "Copilot CLI 等你确认");
    assert!(world.shows("想运行 bash") && world.shows("cargo publish") && !world.shows("总是允许"));
    assert!(world.relay.answered().is_empty());
    world.click("允许");
    let answered = world.relay.answered();
    assert_eq!((answered[0].reply.clone(), answered[0].digest.as_str()), (Reply::Allow, "digest-1"));
    assert!(world.fake.banner("approval").is_none());
}

#[test]
fn arguments_written_as_text_and_other_names_are_read_and_deny_goes_back() {
    let mut world = World::new(None);
    let body = json!({ "sessionId": "s", "toolName": "Edit", "toolArgs": "{\"file_path\":\"a.rs\",\"old_str\":\"one\",\"new_str\":\"two\"}" });
    world.ask("1", body);
    assert!(world.shows("想运行 Edit") && world.shows("old_str"), "{:?}", world.texts());
    world.click("拒绝");
    assert_eq!(world.relay.answered()[0].reply, Reply::Deny(None));
}

#[test]
fn a_request_that_cannot_be_drawn_is_handed_back() {
    let mut world = World::new(None);
    world.ask("1", request("AskUserQuestion", json!({})));
    assert_eq!(world.relay.answered()[0].reply, Reply::HandBack);
    assert!(world.fake.banner("approval").is_none());
}
