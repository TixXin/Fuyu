mod support;

use fuyu_contracts_agents::Status;
use serde_json::json;
use support::World;

#[test]
fn hooks_make_the_list_and_a_turn_ends() {
    let mut world = World::new(None);
    world.says("UserPromptSubmit", json!({ "prompt": "修一下登录\n细节" }));
    let session = world.session("s");
    assert_eq!((session.agent.as_str(), session.title.as_str(), session.status.clone()), ("grok", "修一下登录", Status::Working));
    assert_eq!(world.about().agents[0].name, "Grok CLI");
    world.says("Stop", json!({ "lastAssistantMessage": "好了" }));
    assert_eq!(world.session("s").status, Status::Done);
}

#[test]
fn a_permission_prompt_waits_until_the_tool_runs() {
    let mut world = World::new(None);
    world.says("UserPromptSubmit", json!({ "prompt": "走" }));
    world.says("Notification", json!({ "notificationType": "permission_prompt", "message": "要运行 rm x" }));
    assert_eq!(world.session("s").status, Status::Waiting);
    assert!(world.cards().is_empty() && world.relay.answered().is_empty());
    world.says("PostToolUse", json!({ "toolName": "run_terminal_command" }));
    assert_eq!(world.session("s").status, Status::Working);
}

#[test]
fn a_cancelled_turn_goes_quiet_and_a_failed_one_is_marked() {
    let mut world = World::new(None);
    world.says("UserPromptSubmit", json!({ "prompt": "走" }));
    world.says("StopCancelled", json!({ "reason": "user_interrupt" }));
    assert_eq!(world.session("s").status, Status::Idle);
    world.says("UserPromptSubmit", json!({ "prompt": "再走" }));
    world.says("StopFailure", json!({ "error": "rate_limit" }));
    assert_eq!(world.session("s").status, Status::Failed);
}
