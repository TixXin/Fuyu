mod support;

use fuyu_contracts_agents::Status;
use serde_json::{Value, json};
use support::World;

#[test]
fn hooks_make_the_list_and_a_turn_ends() {
    let mut world = World::new(None);
    world.says("UserPromptSubmit", json!({ "prompt": "修一下登录\n细节", "session_title": Value::Null }));
    let session = world.session("s");
    assert_eq!((session.agent.as_str(), session.title.as_str(), session.status.clone()), ("droid", "修一下登录", Status::Working));
    assert_eq!(world.about().agents[0].name, "Droid");
    world.says("Stop", json!({}));
    assert_eq!(world.session("s").status, Status::Done);
}

#[test]
fn a_permission_prompt_waits_and_an_interrupted_turn_goes_quiet() {
    let mut world = World::new(None);
    world.says("UserPromptSubmit", json!({ "prompt": "走", "session_title": "登录问题" }));
    assert_eq!(world.session("s").title, "登录问题");
    world.says("Notification", json!({ "notification_type": "permission_prompt", "message": "要运行 rm x" }));
    assert!(world.relay.answered().is_empty() && world.cards().is_empty());
    world.says("Notification", json!({ "notification_type": "idle_prompt", "message": "" }));
    assert_eq!(world.session("s").status, Status::Idle);
}
