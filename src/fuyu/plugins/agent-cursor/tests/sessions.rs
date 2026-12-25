mod support;

use serde_json::json;
use support::World;

#[test]
fn hooks_make_the_list_and_ring_when_a_turn_ends() {
    let mut world = World::new(None);
    world.says("sessionStart", json!({ "session_id": "s" }));
    world.says("beforeSubmitPrompt", json!({ "prompt": "<user_query>\n修一下登录\n细节\n</user_query>" }));
    assert!(world.has("修一下登录") && world.has("app"), "{:?}", world.rows());
    assert_eq!(world.strip(), "Cursor 工作中 1");
    world.says("stop", json!({ "status": "completed", "loop_count": 0 }));
    assert_eq!(world.strip(), "");
    let notice = world.fake.banner("notice").expect("notice");
    assert_eq!((notice.title.as_str(), notice.body.as_str()), ("Cursor 做完了", "修一下登录"));
    world.says("sessionEnd", json!({ "session_id": "s", "reason": "completed" }));
    assert!(world.has("已结束"));
}

#[test]
fn a_stopped_turn_rings_no_bell_and_a_broken_one_says_so() {
    let mut world = World::new(None);
    world.says("beforeSubmitPrompt", json!({ "prompt": "跑测试" }));
    world.says("stop", json!({ "status": "aborted" }));
    assert!(world.has("空闲") && world.fake.banner("notice").is_none(), "{:?}", world.rows());
    world.says("beforeSubmitPrompt", json!({ "prompt": "再跑一次" }));
    world.says("stop", json!({ "status": "error" }));
    assert!(world.has("出错了"), "{:?}", world.rows());
    assert_eq!(world.fake.banner("notice").expect("notice").title, "Cursor 出错了");
}

#[test]
fn an_event_nobody_asked_for_changes_nothing() {
    let mut world = World::new(None);
    world.says("afterFileEdit", json!({}));
    assert!(world.shows("还没有会话"), "{:?}", world.rows());
}
