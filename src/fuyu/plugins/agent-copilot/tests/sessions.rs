mod support;

use serde_json::json;
use support::World;

#[test]
fn hooks_make_the_list_and_a_turn_ends() {
    let mut world = World::new(None);
    world.says("SessionStart", json!({ "source": "startup" }));
    world.says("UserPromptSubmit", json!({ "prompt": "修一下登录\n细节" }));
    assert!(world.has("修一下登录"));
    assert_eq!(world.strip(), "Copilot CLI 工作中 1");
    world.says("Stop", json!({ "stop_reason": "end_turn" }));
    assert_eq!(world.strip(), "");
    world.says("SessionEnd", json!({}));
    assert!(world.has("已结束"));
}
