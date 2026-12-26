mod support;

use fuyu_system_relay::Reply;
use serde_json::json;
use support::World;

#[test]
fn an_approval_names_its_agent_and_allow_and_deny_go_back() {
    let mut world = World::new(&[]);
    let body = json!({ "session_id": "s", "hook_event_name": "PermissionRequest", "cwd": "C:/work/app",
        "tool_name": "Bash", "tool_input": { "command": "cargo publish" } });
    world.ask("qwen", "1", body.clone());
    assert_eq!(world.strip(), "Qwen Code 等你确认");
    assert!(world.shows("Qwen Code 想运行 Bash") && world.shows("cargo publish"), "{:?}", world.texts());
    assert!(world.relay.answered().is_empty());
    world.click("允许");
    assert_eq!(world.relay.answered()[0].reply, Reply::Allow);
    world.ask("codebuddy", "2", body);
    assert!(world.shows("CodeBuddy 想运行 Bash"));
    world.click("拒绝");
    assert_eq!(world.relay.answered()[1].reply, Reply::Deny(None));
}
