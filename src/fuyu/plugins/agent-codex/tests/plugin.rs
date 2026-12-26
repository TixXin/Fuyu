mod support;

use fuyu_plugin::fake::assert_texts;
use fuyu_plugin::{Closed, Texts};
use fuyu_system_relay::{Reply, code};
use serde_json::json;
use support::{World, fakes, request};

#[test]
fn texts_match() {
    assert_texts(Texts { zh: include_str!("../text/zh.toml"), en: include_str!("../text/en.toml") });
}

#[test]
fn hooks_make_the_session_list_and_a_turn_ends() {
    let mut world = World::new(None);
    world.says("SessionStart", json!({ "source": "startup" }));
    world.says("UserPromptSubmit", json!({ "prompt": "修一下登录\n细节" }));
    assert!(world.rows().contains(&"修一下登录".to_owned()));
    assert_eq!(world.fake.trail("status").expect("trail").text, "Codex 工作中 1");
    world.says("Stop", json!({ "last_assistant_message": "好了" }));
    assert!(world.fake.trail("status").is_none());
    assert!(world.rows().iter().any(|words| words == "做完了"));
}

#[test]
fn a_tool_result_that_arrives_late_does_not_reopen_a_finished_turn() {
    let mut world = World::new(None);
    world.says("UserPromptSubmit", json!({ "prompt": "走" }));
    world.says("Stop", json!({}));
    world.says("PostToolUse", json!({ "tool_name": "Bash", "tool_input": { "command": "ls" } }));
    assert!(world.fake.trail("status").is_none());
    assert!(world.rows().iter().any(|words| words == "做完了"));
}

#[test]
fn an_interrupted_turn_stops_working_and_hands_its_card_back() {
    let mut world = World::new(None);
    world.says("UserPromptSubmit", json!({ "prompt": "走" }));
    world.ask("1", request("Bash", json!({ "command": "rm x" })));
    world.says("Interrupt", json!({}));
    assert_eq!(world.relay.answered()[0].reply, Reply::HandBack);
    assert!(world.fake.banner("approval").is_none() && world.fake.trail("status").is_none());
    assert!(world.rows().iter().any(|words| words == "空闲"));
}

#[test]
fn an_approval_shows_the_command_and_why_and_allow_goes_back() {
    let mut world = World::new(None);
    world.ask("1", request("Bash", json!({ "command": "cargo publish", "description": "需要联网" })));
    let banner = world.card();
    assert_eq!(banner.body, "cargo publish");
    assert_eq!(world.fake.trail("status").expect("trail").text, "Codex 等你确认");
    assert!(world.shows("想运行 Bash") && world.shows("需要联网") && !world.shows("总是允许"));
    world.click("允许");
    let answered = world.relay.answered();
    assert_eq!((answered[0].reply.clone(), answered[0].digest.as_str()), (Reply::Allow, "digest-1"));
    assert!(world.fake.banner("approval").is_none());
}

#[test]
fn a_patch_is_shown_as_a_diff() {
    let mut world = World::new(None);
    let patch = "*** Begin Patch\n*** Update File: a.rs\n-one\n+two\n*** End Patch";
    world.ask("1", request("apply_patch", json!({ "command": patch })));
    let page = world.page();
    let drawn = serde_json::to_string(&world.fake.render(&page)).expect("json");
    assert!(drawn.contains("*** Update File: a.rs") && drawn.contains(r#""language":"diff""#), "{drawn}");
}

#[test]
fn only_allow_needs_the_users_own_press_and_a_read_card() {
    let mut world = World::new(None);
    world.ask("1", request("Bash", json!({ "command": "ls" })));
    for button in world.card().buttons {
        let allows = button.label == "允许";
        assert_eq!((!button.seal.is_empty(), button.after_reading), (allows, allows), "{}", button.label);
    }
    let keys: Vec<String> = world.card().buttons.into_iter().map(|button| button.shortcut).collect();
    assert_eq!(keys, ["Ctrl+Alt+N", "Ctrl+Alt+Y", "Ctrl+Alt+E"]);
    world.press("拒绝");
    assert_eq!(world.relay.answered()[0].reply, Reply::Deny(None));
}

#[test]
fn an_allow_that_is_not_taken_keeps_the_card() {
    let mut world = World::new(None);
    world.ask("1", request("Bash", json!({ "command": "ls" })));
    world.relay.refuse(Some(code::NOT_USER));
    world.click("允许");
    assert!(world.shows("刚才点的和卡上现在的对不上"));
    assert!(world.fake.banner("approval").is_some());
}

#[test]
fn closing_the_card_on_the_island_hands_it_back_and_brings_the_next() {
    let mut world = World::new(None);
    for id in ["1", "2"] {
        world.ask(id, request("Bash", json!({ "command": format!("run {id}") })));
    }
    world.fake.close_banner("approval", Closed::Dismissed);
    world.fake.close_banner("approval-next", Closed::HandedBack);
    let answered: Vec<_> = world.relay.answered().into_iter().map(|one| (one.id, one.reply)).collect();
    assert_eq!(answered, [("1".to_owned(), Reply::HandBack), ("2".to_owned(), Reply::HandBack)]);
    assert!(world.fake.banner("approval").is_none() && world.fake.banner("approval-next").is_none());
}

#[test]
fn what_is_cut_cannot_be_allowed() {
    let mut world = World::new(None);
    world.ask("1", request("apply_patch", json!({ "command": "+a\n".repeat(500) })));
    let labels: Vec<String> = world.card().buttons.into_iter().map(|button| button.label).collect();
    assert_eq!(labels, ["拒绝", "回终端处理"]);
}

#[test]
fn hooks_another_plugin_holds_are_said_out_loud() {
    let (relay, fs) = fakes(None);
    relay.hold_elsewhere();
    let mut world = World::on(relay, fs, None);
    assert!(world.shows("另一个插件"));
}

#[test]
fn reply_markers_set_your_turn_or_keep_working() {
    let mut world = World::new(None);
    let saved = |world: &World| -> fuyu_contracts_agents::Session {
        let list = world.fake.saved().expect("state")["sessions"].clone();
        let sessions: Vec<fuyu_contracts_agents::Session> = serde_json::from_value(list).expect("sessions");
        sessions.into_iter().find(|one| one.id == "s").expect("session")
    };
    world.says("UserPromptSubmit", json!({ "prompt": "走" }));
    world.says("Stop", json!({ "last_assistant_message": "后台构建中\r\n⋯\u{FE0E}\r\n" }));
    assert_eq!(saved(&world).status, fuyu_contracts_agents::Status::Working);
    assert!(!saved(&world).your_turn);

    world.says("Stop", json!({ "last_assistant_message": "要继续吗？\n\n↩" }));
    assert_eq!(saved(&world).status, fuyu_contracts_agents::Status::Done);
    assert!(saved(&world).your_turn);
    assert!(world.rows().iter().any(|words| words == "轮到你"), "{:?}", world.rows());

    world.says("UserPromptSubmit", json!({ "prompt": "继续" }));
    assert!(!saved(&world).your_turn);
    world.says("Stop", json!({ "last_assistant_message": "完工\n✓" }));
    assert_eq!(saved(&world).status, fuyu_contracts_agents::Status::Done);
    assert!(!saved(&world).your_turn);
    assert!(world.rows().iter().any(|words| words == "做完了"), "{:?}", world.rows());
}
