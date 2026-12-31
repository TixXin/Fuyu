mod support;

use fuyu_contracts_agents::Status;
use serde_json::{Value, json};
use support::World;

fn typed(text: &str) -> Value {
    json!({ "prompt": [{ "type": "text", "text": text }], "isSteer": false })
}

fn tool() -> Value {
    json!({ "tool_name": "Bash", "tool_input": { "command": "rm x" } })
}

#[test]
fn hooks_make_the_list_and_a_turn_ends() {
    let mut world = World::new(None);
    world.says("SessionStart", json!({ "source": "startup" }));
    world.says("UserPromptSubmit", typed("修一下登录\n细节"));
    let session = world.session("s");
    assert_eq!((session.agent.as_str(), session.title.as_str(), session.status.clone()), ("kimiCode", "修一下登录", Status::Working));
    assert_eq!(world.about().agents[0].name, "Kimi Code");
    world.says("Stop", json!({ "response_text": "好了" }));
    assert_eq!(world.session("s").status, Status::Done);
}

#[test]
fn a_permission_request_waits_until_it_is_answered_in_the_terminal() {
    let mut world = World::new(None);
    world.says("UserPromptSubmit", typed("走"));
    world.says("PermissionRequest", tool());
    let session = world.session("s");
    assert_eq!((session.status, session.detail.as_str()), (Status::Waiting, "Bash rm x"));
    assert!(world.cards().is_empty() && world.relay.answered().is_empty());
    world.says("PermissionResult", tool());
    assert_eq!(world.session("s").status, Status::Working);
}

#[test]
fn a_failed_turn_is_marked_and_an_interrupted_one_goes_quiet() {
    let mut world = World::new(None);
    world.says("UserPromptSubmit", typed("走"));
    world.says("StopFailure", json!({ "error_type": "APIError", "error_message": "secret" }));
    assert_eq!(world.session("s").status, Status::Failed);
    world.says("UserPromptSubmit", typed("再走"));
    world.says("Interrupt", json!({ "reason": "cancelled" }));
    assert_eq!(world.session("s").status, Status::Idle);
}

#[test]
fn a_reply_that_says_it_still_waits_keeps_the_turn_at_work() {
    let mut world = World::new(None);
    world.says("UserPromptSubmit", typed("走"));
    world.says("Stop", json!({ "response_text": "后台还在跑\n⋯" }));
    assert_eq!(world.session("s").status, Status::Working);
}

#[test]
fn the_name_kimi_gives_a_session_is_shown() {
    let mut world = World::new(None);
    let mut body = typed("走");
    body["session_title"] = json!("登录修复");
    world.says("UserPromptSubmit", body);
    assert_eq!(world.session("s").title, "登录修复");
}
