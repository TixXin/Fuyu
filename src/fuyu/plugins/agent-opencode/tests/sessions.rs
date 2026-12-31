mod support;

use fuyu_contracts_agents::Status;
use serde_json::json;
use support::World;

#[test]
fn what_the_plugin_tells_makes_sessions_named_after_their_agent() {
    let mut world = World::new();
    world.says("mimo", "UserPromptSubmit", json!({ "prompt": "修一下登录", "title": "登录问题" }));
    let session = world.session("mimo");
    assert_eq!((session.agent.as_str(), session.title.as_str(), session.status.clone()), ("mimo", "登录问题", Status::Working));
    assert!(world.about().agents.iter().any(|one| one.agent == "mimo" && one.name == "MiMo Code"), "{:?}", world.about());
    world.says("mimo", "Stop", json!({ "last_assistant_message": "好了" }));
    assert_eq!(world.session("mimo").status, Status::Done);
}

#[test]
fn an_interrupted_turn_goes_quiet_and_a_deleted_session_ends() {
    let mut world = World::new();
    world.says("opencode", "UserPromptSubmit", json!({ "prompt": "走" }));
    world.says("opencode", "Interrupt", json!({}));
    assert_eq!(world.session("opencode").status, Status::Idle);
    world.says("opencode", "SessionEnd", json!({}));
    assert!(world.session("opencode").ended);
}
