mod support;

use serde_json::{Value, json};
use support::World;

#[test]
fn hooks_make_the_list_and_ring_when_a_turn_ends() {
    let mut world = World::new(None);
    world.says("UserPromptSubmit", json!({ "prompt": "修一下登录\n细节", "session_title": Value::Null }));
    assert!(world.has("修一下登录"));
    assert_eq!(world.strip(), "Droid 工作中 1");
    world.says("Stop", json!({}));
    assert_eq!(world.strip(), "");
    let notice = world.fake.banner("notice").expect("notice");
    assert_eq!((notice.title.as_str(), notice.body.as_str()), ("Droid 做完了", "修一下登录"));
}

#[test]
fn a_permission_prompt_waits_and_an_interrupted_turn_goes_quiet() {
    let mut world = World::new(None);
    world.says("UserPromptSubmit", json!({ "prompt": "走", "session_title": "登录问题" }));
    assert!(world.has("登录问题"), "{:?}", world.rows());
    world.says("Notification", json!({ "notification_type": "permission_prompt", "message": "要运行 rm x" }));
    assert_eq!(world.fake.banner("notice").expect("notice").title, "Droid 在终端里等你");
    assert!(world.relay.answered().is_empty() && world.fake.banner("approval").is_none());
    world.says("Notification", json!({ "notification_type": "idle_prompt", "message": "" }));
    assert!(world.has("空闲") && world.strip().is_empty(), "{:?}", world.rows());
}
