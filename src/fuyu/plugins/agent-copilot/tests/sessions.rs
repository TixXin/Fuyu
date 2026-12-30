mod support;

use fuyu_contracts_agents::Status;
use serde_json::json;
use support::World;

#[test]
fn hooks_make_the_list_and_a_turn_ends() {
    let mut world = World::new(None);
    world.says("SessionStart", json!({ "source": "startup" }));
    world.says("UserPromptSubmit", json!({ "prompt": "修一下登录\n细节" }));
    let session = world.session("s");
    assert_eq!((session.agent.as_str(), session.title.as_str(), session.status.clone()), ("copilot", "修一下登录", Status::Working));
    assert_eq!(world.about().agents[0].name, "GitHub Copilot CLI");
    world.says("Stop", json!({ "stop_reason": "end_turn" }));
    assert_eq!(world.session("s").status, Status::Done);
    world.says("SessionEnd", json!({}));
    assert!(world.session("s").ended);
}
