mod support;

use serde_json::{Value, json};
use support::World;

fn typed(text: &str) -> Value {
    json!({ "prompt": [{ "type": "text", "text": text }], "isSteer": false })
}

fn tool() -> Value {
    json!({ "tool_name": "Bash", "tool_input": { "command": "rm x" } })
}

#[test]
fn hooks_make_the_list_and_ring_when_a_turn_ends() {
    let mut world = World::new(None);
    world.says("SessionStart", json!({ "source": "startup" }));
    world.says("UserPromptSubmit", typed("修一下登录\n细节"));
    assert!(world.has("修一下登录"));
    assert_eq!(world.strip(), "Kimi Code 工作中 1");
    world.says("Stop", json!({ "response_text": "好了" }));
    assert_eq!(world.strip(), "");
    let notice = world.fake.banner("notice").expect("notice");
    assert_eq!((notice.title.as_str(), notice.body.as_str()), ("Kimi Code 做完了", "修一下登录"));
    assert!(world.has("做完了"));
}

#[test]
fn a_permission_request_waits_until_it_is_answered_in_the_terminal() {
    let mut world = World::new(None);
    world.says("UserPromptSubmit", typed("走"));
    world.says("PermissionRequest", tool());
    assert_eq!(world.strip(), "Kimi Code 在等你");
    assert!(world.has("等你") && world.has("Bash rm x"), "{:?}", world.rows());
    assert_eq!(world.fake.banner("notice").expect("notice").title, "Kimi Code 在终端里等你");
    assert!(world.fake.banner("approval").is_none() && world.relay.answered().is_empty());
    world.says("PermissionResult", tool());
    assert_eq!(world.strip(), "Kimi Code 工作中 1");
}

#[test]
fn a_failed_turn_rings_and_an_interrupted_one_goes_quiet() {
    let mut world = World::new(None);
    world.says("UserPromptSubmit", typed("走"));
    world.says("StopFailure", json!({ "error_type": "APIError", "error_message": "secret" }));
    assert!(world.has("出错了") && world.strip().is_empty());
    assert_eq!(world.fake.banner("notice").expect("notice").title, "Kimi Code 出错了");
    world.says("UserPromptSubmit", typed("再走"));
    world.says("Interrupt", json!({ "reason": "cancelled" }));
    assert!(world.has("空闲") && world.strip().is_empty());
}

#[test]
fn a_reply_that_says_it_still_waits_keeps_the_turn_at_work() {
    let mut world = World::new(None);
    world.says("UserPromptSubmit", typed("走"));
    world.says("Stop", json!({ "response_text": "后台还在跑\n⋯" }));
    assert_eq!(world.strip(), "Kimi Code 工作中 1");
}

#[test]
fn the_name_kimi_gives_a_session_is_shown() {
    let mut world = World::new(None);
    let mut body = typed("走");
    body["session_title"] = json!("登录修复");
    world.says("UserPromptSubmit", body);
    assert!(world.has("登录修复"), "{:?}", world.rows());
}
