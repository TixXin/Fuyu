mod support;

use serde_json::json;
use support::World;

#[test]
fn what_the_plugin_tells_makes_rows_named_after_their_agent() {
    let mut world = World::new();
    world.says("mimo", "UserPromptSubmit", json!({ "prompt": "修一下登录", "title": "登录问题" }));
    assert!(world.has("登录问题") && world.has("MiMo Code"), "{:?}", world.rows());
    assert_eq!(world.strip(), "代理工作中 1");
    world.says("mimo", "Stop", json!({ "last_assistant_message": "好了" }));
    assert_eq!(world.strip(), "");
    let notice = world.fake.banner("notice").expect("notice");
    assert_eq!((notice.title.as_str(), notice.body.as_str()), ("MiMo Code 做完了", "登录问题"));
}

#[test]
fn an_interrupted_turn_goes_quiet_and_a_deleted_session_ends() {
    let mut world = World::new();
    world.says("opencode", "UserPromptSubmit", json!({ "prompt": "走" }));
    world.says("opencode", "Interrupt", json!({}));
    assert!(world.has("空闲") && world.strip().is_empty(), "{:?}", world.rows());
    world.says("opencode", "SessionEnd", json!({}));
    assert!(world.has("已结束") && world.shows("清掉已结束的"), "{:?}", world.rows());
}
