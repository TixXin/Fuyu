mod support;

use fuyu_contracts_agents::Status;
use fuyu_contracts_agents::approvals::Verdict;
use fuyu_system_relay::Reply;
use serde_json::{Value, json};
use support::World;

fn request(tool: &str, input: Value) -> Value {
    json!({ "session_id": "s", "hook_event_name": "PreToolUse", "cwd": "C:/work/app", "permission_mode": "off", "tool_name": tool, "tool_input": input })
}

#[test]
fn an_approval_hands_over_the_command_and_allow_goes_back() {
    let mut world = World::new(None);
    world.ask("1", request("Execute", json!({ "command": "cargo publish" })));
    assert_eq!(world.session("s").status, Status::Waiting);
    let card = world.cards().remove(0);
    assert_eq!((card.agent.as_str(), card.tool.as_str()), ("droid", "Execute"));
    assert!(card.input.contains("cargo publish") && card.always.is_empty(), "{card:?}");
    assert!(world.relay.answered().is_empty());
    world.decide("1", Verdict::Allow);
    let answered = world.relay.answered();
    assert_eq!((answered[0].reply.clone(), answered[0].digest.as_str()), (Reply::Allow, "digest-1"));
    assert!(world.cards().is_empty());
}

#[test]
fn a_new_file_is_handed_over_whole_and_deny_goes_back() {
    let mut world = World::new(None);
    world.ask("1", request("Write", json!({ "file_path": "a.rs", "content": "fn main() {}" })));
    let card = world.cards().remove(0);
    assert!(card.input.contains("fn main() {}"), "{card:?}");
    world.decide("1", Verdict::Deny);
    assert_eq!(world.relay.answered()[0].reply, Reply::Deny(None));
}

#[test]
fn a_tool_that_ran_without_an_answer_takes_its_card_away() {
    let mut world = World::new(None);
    let input = json!({ "command": "ls" });
    world.ask("1", request("Execute", input.clone()));
    world.says("PostToolUse", json!({ "tool_name": "Execute", "tool_input": input }));
    assert_eq!(world.relay.answered()[0].reply, Reply::HandBack);
    assert!(world.cards().is_empty());
}
