mod support;

use fuyu_contracts_agents::jump::{Landed, Reach, Why};
use serde_json::json;
use support::{World, request};

#[test]
fn the_list_goes_to_the_session_and_so_does_giving_a_card_back() {
    let mut world = World::new(None);
    world.says("UserPromptSubmit", json!({ "prompt": "走" }));
    world.terminals.answer(Landed { reach: Reach::Nowhere, why: Some(Why::Hidden), ..Landed::default() });
    world.click("跳过去");
    let goto = world.terminals.jumped().pop().expect("jumped");
    assert_eq!((goto.agent.as_str(), goto.session.as_str(), goto.title.as_str()), ("codex", "s", "走"));
    let page = world.page();
    let said = world.fake.toast(&page, "jump-1").map(|toast| toast.text);
    assert_eq!(said.as_deref(), Some("没找到窗口：应用收在托盘里"));
    world.ask("1", request("Bash", json!({ "command": "ls" })));
    world.press("回终端处理");
    assert_eq!(world.terminals.jumped().len(), 2);
    assert_eq!(world.relay.answered().len(), 1);
}

#[test]
fn a_finished_turn_is_marked_until_it_is_seen() {
    let mut world = World::new(None);
    world.says("UserPromptSubmit", json!({ "prompt": "走" }));
    world.says("Stop", json!({}));
    assert!(world.fake.banner("notice").is_some());
    assert!(world.rows().iter().any(|text| text.contains("没看")));
    world.terminals.set_front(vec!["s".to_owned()]);
    world.says("UserPromptSubmit", json!({ "prompt": "再走" }));
    world.fake.close_banner("notice", fuyu_plugin::Closed::Dismissed);
    world.says("Stop", json!({}));
    assert!(!world.rows().iter().any(|text| text.contains("没看")));
}
