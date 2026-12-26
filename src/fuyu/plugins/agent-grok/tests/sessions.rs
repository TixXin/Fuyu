mod support;

use serde_json::json;
use support::World;

#[test]
fn hooks_make_the_list_and_a_turn_ends() {
    let mut world = World::new(None);
    world.says("UserPromptSubmit", json!({ "prompt": "修一下登录\n细节" }));
    assert!(world.has("修一下登录"));
    assert_eq!(world.strip(), "Grok CLI 工作中 1");
    world.says("Stop", json!({ "lastAssistantMessage": "好了" }));
    assert_eq!(world.strip(), "");
}

#[test]
fn a_permission_prompt_waits_until_the_tool_runs() {
    let mut world = World::new(None);
    world.says("UserPromptSubmit", json!({ "prompt": "走" }));
    world.says("Notification", json!({ "notificationType": "permission_prompt", "message": "要运行 rm x" }));
    assert_eq!(world.strip(), "Grok CLI 在等你");
    assert!(world.fake.banner("approval").is_none() && world.relay.answered().is_empty());
    world.says("PostToolUse", json!({ "toolName": "run_terminal_command" }));
    assert_eq!(world.strip(), "Grok CLI 工作中 1");
}

#[test]
fn a_cancelled_turn_goes_quiet_and_a_failed_one_is_marked() {
    let mut world = World::new(None);
    world.says("UserPromptSubmit", json!({ "prompt": "走" }));
    world.says("StopCancelled", json!({ "reason": "user_interrupt" }));
    assert!(world.has("空闲") && world.strip().is_empty(), "{:?}", world.rows());
    world.says("UserPromptSubmit", json!({ "prompt": "再走" }));
    world.says("StopFailure", json!({ "error": "rate_limit" }));
    assert!(world.has("出错了"));
}
