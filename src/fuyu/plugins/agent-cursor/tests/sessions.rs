mod support;

use fuyu_contracts_agents::Status;
use serde_json::json;
use support::World;

#[test]
fn hooks_make_the_list_and_a_turn_ends() {
    let mut world = World::new(None);
    world.says("sessionStart", json!({ "session_id": "s" }));
    world.says("beforeSubmitPrompt", json!({ "prompt": "<user_query>\n修一下登录\n细节\n</user_query>" }));
    let session = world.session("s");
    assert_eq!((session.agent.as_str(), session.title.as_str(), session.status.clone()), ("cursor", "修一下登录", Status::Working));
    assert!(session.folder.ends_with("app"), "{session:?}");
    world.says("stop", json!({ "status": "completed", "loop_count": 0 }));
    assert_eq!(world.session("s").status, Status::Done);
    world.says("sessionEnd", json!({ "session_id": "s", "reason": "completed" }));
    assert!(world.session("s").ended);
}

#[test]
fn a_stopped_turn_goes_quiet_and_a_broken_one_says_so() {
    let mut world = World::new(None);
    world.says("beforeSubmitPrompt", json!({ "prompt": "跑测试" }));
    world.says("stop", json!({ "status": "aborted" }));
    assert_eq!(world.session("s").status, Status::Idle);
    world.says("beforeSubmitPrompt", json!({ "prompt": "再跑一次" }));
    world.says("stop", json!({ "status": "error" }));
    assert_eq!(world.session("s").status, Status::Failed);
}

#[test]
fn an_event_nobody_asked_for_changes_nothing() {
    let mut world = World::new(None);
    world.says("afterFileEdit", json!({}));
    assert!(world.sessions().is_empty(), "{:?}", world.sessions());
}
