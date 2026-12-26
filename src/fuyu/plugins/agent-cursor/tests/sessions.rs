mod support;

use serde_json::json;
use support::World;

#[test]
fn hooks_make_the_list_and_a_turn_ends() {
    let mut world = World::new(None);
    world.says("sessionStart", json!({ "session_id": "s" }));
    world.says("beforeSubmitPrompt", json!({ "prompt": "<user_query>\n修一下登录\n细节\n</user_query>" }));
    assert!(world.has("修一下登录") && world.has("app"), "{:?}", world.rows());
    assert_eq!(world.strip(), "Cursor 工作中 1");
    world.says("stop", json!({ "status": "completed", "loop_count": 0 }));
    assert_eq!(world.strip(), "");
    world.says("sessionEnd", json!({ "session_id": "s", "reason": "completed" }));
    assert!(world.has("已结束"));
}

#[test]
fn a_stopped_turn_goes_quiet_and_a_broken_one_says_so() {
    let mut world = World::new(None);
    world.says("beforeSubmitPrompt", json!({ "prompt": "跑测试" }));
    world.says("stop", json!({ "status": "aborted" }));
    assert!(world.has("空闲"), "{:?}", world.rows());
    world.says("beforeSubmitPrompt", json!({ "prompt": "再跑一次" }));
    world.says("stop", json!({ "status": "error" }));
    assert!(world.has("出错了"), "{:?}", world.rows());
}

#[test]
fn an_event_nobody_asked_for_changes_nothing() {
    let mut world = World::new(None);
    world.says("afterFileEdit", json!({}));
    assert!(world.shows("还没有会话"), "{:?}", world.rows());
}
