mod support;

use fuyu_contracts_agents::Status;
use fuyu_contracts_agents::approvals::Verdict;
use fuyu_system_relay::Reply;
use serde_json::json;
use support::World;

#[test]
fn an_approval_names_its_agent_and_allow_and_deny_go_back() {
    let mut world = World::new(&[]);
    let body = json!({ "session_id": "s", "hook_event_name": "PermissionRequest", "cwd": "C:/work/app",
        "tool_name": "Bash", "tool_input": { "command": "cargo publish" } });
    world.ask("qwen", "1", body.clone());
    assert_eq!(world.session("s").status, Status::Waiting);
    let card = world.cards().remove(0);
    assert_eq!((card.agent.as_str(), card.tool.as_str()), ("qwen", "Bash"));
    assert!(card.input.contains("cargo publish"), "{card:?}");
    assert!(world.about().agents.iter().any(|one| one.agent == "qwen" && one.name == "Qwen Code"));
    assert!(world.relay.answered().is_empty());
    world.decide("1", Verdict::Allow);
    assert_eq!(world.relay.answered()[0].reply, Reply::Allow);
    world.ask("codebuddy", "2", body);
    assert_eq!(world.cards()[0].agent, "codebuddy");
    world.decide("2", Verdict::Deny);
    assert_eq!(world.relay.answered()[1].reply, Reply::Deny(None));
}
