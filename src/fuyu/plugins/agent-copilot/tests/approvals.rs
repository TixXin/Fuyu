mod support;

use fuyu_contracts_agents::Status;
use fuyu_contracts_agents::approvals::Verdict;
use fuyu_system_relay::Reply;
use serde_json::{Value, json};
use support::World;

fn request(tool: &str, input: Value) -> Value {
    json!({ "session_id": "s", "hook_event_name": "PermissionRequest", "cwd": "C:/work/app", "tool_name": tool, "tool_input": input })
}

#[test]
fn an_approval_hands_over_the_command_and_allow_goes_back() {
    let mut world = World::new(None);
    world.ask("1", request("bash", json!({ "command": "cargo publish" })));
    assert_eq!(world.session("s").status, Status::Waiting);
    let card = world.cards().remove(0);
    assert_eq!((card.agent.as_str(), card.tool.as_str()), ("copilot", "bash"));
    assert!(card.input.contains("cargo publish") && card.always.is_empty(), "{card:?}");
    assert!(world.relay.answered().is_empty());
    world.decide("1", Verdict::Allow);
    let answered = world.relay.answered();
    assert_eq!((answered[0].reply.clone(), answered[0].digest.as_str()), (Reply::Allow, "digest-1"));
    assert!(world.cards().is_empty());
}

#[test]
fn arguments_written_as_text_and_other_names_are_read_and_deny_goes_back() {
    let mut world = World::new(None);
    let body = json!({ "sessionId": "s", "toolName": "Edit", "toolArgs": "{\"file_path\":\"a.rs\",\"old_str\":\"one\",\"new_str\":\"two\"}" });
    world.ask("1", body);
    let card = world.cards().remove(0);
    assert!(card.tool == "Edit" && card.input.contains("old_str"), "{card:?}");
    world.decide("1", Verdict::Deny);
    assert_eq!(world.relay.answered()[0].reply, Reply::Deny(None));
}

#[test]
fn a_request_that_cannot_be_drawn_gets_no_word() {
    let mut world = World::new(None);
    world.ask("1", request("AskUserQuestion", json!({})));
    assert_eq!(world.relay.answered()[0].reply, Reply::Silent);
    assert!(world.cards().is_empty());
}
