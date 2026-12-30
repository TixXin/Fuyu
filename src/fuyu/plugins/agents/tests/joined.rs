mod common;

use std::collections::BTreeMap;
use std::sync::Arc;

use agents::PLUGIN_ID;
use common::{CLAUDE, CODEX, NOW, Set, World, buttons, installed, session};
use fuyu_contracts_agents::Status;
use fuyu_contracts_agents::harness::{About, Hooks, Joined};
use fuyu_plugin::api::{Inbound, Point, Surface};
use fuyu_system_legacy::FakeLegacy;
use serde_json::{Value, json};

fn about(agent: &str, name: &str, hooks: Hooks) -> About {
    About::new(vec![Joined::new(agent.into(), name.into())]).with_hooks(hooks)
}

fn describe(world: &mut World, plugin: &str, about: &About) {
    world.call_from(&[plugin], "agents.harness/v1", "describe", about).unwrap();
}

fn settings_page(world: &mut World) -> Value {
    world.tree(Surface::new(Point::Settings, "agents"))
}

fn labels(tree: &Value) -> Vec<&str> {
    buttons(tree).into_iter().filter_map(|button| button["label"].as_str()).collect()
}

fn press(world: &mut World, label: &str) {
    let tree = settings_page(world);
    world.press(Surface::new(Point::Settings, "agents"), &tree, label);
}

#[test]
fn described_agents_are_listed_with_how_their_hooks_stand() {
    let mut world = World::new();
    describe(&mut world, CLAUDE, &about("claudeCode", "Claude Code", Hooks::Missing).with_note("先看这里".into()));
    describe(&mut world, CODEX, &about("codex", "Codex", Hooks::Ours).with_trouble("钩子没改成".into()));
    let drawn = settings_page(&mut world).to_string();
    for words in ["Claude Code", "还没接上", "先看这里", "Codex", "已接上", "钩子没改成"] {
        assert!(drawn.contains(words), "{words}: {drawn}");
    }
}

#[test]
fn the_buttons_of_an_agent_ask_its_plugin_to_set_up_the_hooks() {
    for (hooks, label, wish, asks_twice) in [
        (Hooks::Missing, "接上", "install", false),
        (Hooks::Partial, "修复", "install", false),
        (Hooks::Old, "接管", "install", true),
        (Hooks::Ours, "断开", "uninstall", true),
        (Hooks::Broken, "重新看", "check", false),
    ] {
        let mut world = World::new();
        describe(&mut world, CLAUDE, &about("claudeCode", "Claude Code", hooks));
        world.told("setup");
        let tree = settings_page(&mut world);
        let button = buttons(&tree).into_iter().find(|one| one["label"] == label).expect("button");
        assert_eq!(button["confirm"].as_str().is_some_and(|words| !words.is_empty()), asks_twice, "{label}");
        press(&mut world, label);
        assert_eq!(world.told("setup"), [json!({ "agent": "claudeCode", "wish": wish })], "{label}");
    }
}

#[test]
fn hooks_another_plugin_takes_offer_no_button() {
    let mut world = World::new();
    describe(&mut world, CLAUDE, &about("claudeCode", "Claude Code", Hooks::Missing).with_taken(true));
    let tree = settings_page(&mut world);
    assert!(tree.to_string().contains("由另一个插件接"));
    assert!(labels(&tree).is_empty(), "{:?}", labels(&tree));
}

#[test]
fn an_agent_of_somebody_else_is_named_as_it_says_in_the_session_list() {
    let mut world = World::new();
    describe(&mut world, CLAUDE, &about("thirdy", "Third Agent", Hooks::Unneeded));
    world.put(CLAUDE, vec![session("thirdy", "a", Status::Working, NOW)]);
    assert_eq!(world.sessions()[0].agent_name, "Third Agent");
}

#[test]
fn the_order_does_not_depend_on_who_speaks_first() {
    let mut world = World::new();
    describe(&mut world, CODEX, &about("codex", "Codex", Hooks::Missing));
    describe(&mut world, CLAUDE, &about("claudeCode", "Claude Code", Hooks::Missing));
    let drawn = settings_page(&mut world).to_string();
    assert!(drawn.find("Claude Code") < drawn.find("Codex"), "{drawn}");
}

#[test]
fn only_a_part_whose_program_is_not_here_is_named_as_absent() {
    let set = Set::default();
    let mut plugins = installed(&[(PLUGIN_ID, true), (CLAUDE, true), (CODEX, true), ("@fuyu/agent-notices", true)]);
    for plugin in &mut plugins[1..] {
        plugin.part_of = PLUGIN_ID.into();
        plugin.absent = plugin.id == CODEX;
    }
    set.commands.set_plugins(plugins);
    let mut world = World::start(set);
    describe(&mut world, CLAUDE, &about("claudeCode", "Claude Code", Hooks::Ours));
    let drawn = settings_page(&mut world).to_string();
    assert!(drawn.contains(&format!("这台电脑上没找到：{CODEX}\"")), "{drawn}");
}

fn carrying(legacy: FakeLegacy, state: Option<Value>, settings: BTreeMap<String, Value>) -> (World, Arc<FakeLegacy>) {
    let legacy = Arc::new(legacy);
    let set = Set { state, settings, old: Some(legacy.clone()), ..Set::default() };
    (World::start(set), legacy)
}

fn approves(world: &mut World) -> Vec<Value> {
    world.told("rules").into_iter().map(|body| body["approve"].clone()).collect()
}

fn switch(world: &mut World, on: bool) {
    let values = BTreeMap::from([("approveOnIsland".to_owned(), Value::Bool(on))]);
    world.send(Inbound::Settings { values });
}

#[test]
fn a_new_computer_starts_with_approving_on_and_the_switch_is_told_to_every_part() {
    let (mut world, _) = carrying(FakeLegacy::default(), None, BTreeMap::new());
    assert_eq!(approves(&mut world), [true]);
    switch(&mut world, false);
    assert_eq!(approves(&mut world), [false]);
    switch(&mut world, true);
    assert_eq!(approves(&mut world), [true]);
}

#[test]
fn what_the_old_fuyu_had_is_carried_and_never_turned_on_for_the_user() {
    let had = |values: &[(&str, &str)], incomplete: bool| {
        let legacy = FakeLegacy::default();
        legacy.set_home("C:/old");
        for (key, value) in values {
            legacy.put(key, value);
        }
        legacy.set_incomplete(incomplete);
        let (mut world, legacy) = carrying(legacy, None, BTreeMap::new());
        (approves(&mut world).last().cloned(), legacy.carried().get("approveOnIsland").cloned())
    };
    let (on, off) = (Some(Value::Bool(true)), Some(Value::Bool(false)));
    let on = (on.clone(), on);
    let unread = (off.clone(), None);
    let off = (off.clone(), off);
    assert_eq!(had(&[("fuyu-agent-approval", r#"{"onIsland":true,"whenInFront":false}"#)], false), on);
    assert_eq!(had(&[("fuyu-agent-approval", r#"{"onIsland":false}"#)], false), off);
    assert_eq!(had(&[("fuyu-agent-approval", "broken")], false), off);
    assert_eq!(had(&[("fuyu-settings", "{}")], false), off);
    assert_eq!(had(&[], false), off);
    assert_eq!(had(&[], true), unread);
}

#[test]
fn a_choice_already_made_here_wins_over_the_old_one() {
    let legacy = FakeLegacy::default();
    legacy.set_home("C:/old");
    legacy.put("fuyu-agent-approval", r#"{"onIsland":false}"#);
    legacy.choose("approveOnIsland");
    let chosen = BTreeMap::from([("approveOnIsland".to_owned(), Value::Bool(true))]);
    let (mut world, _) = carrying(legacy, None, chosen);
    assert_eq!(approves(&mut world), [true]);
}

#[test]
fn the_old_switch_is_carried_once() {
    let legacy = FakeLegacy::default();
    legacy.set_home("C:/old");
    legacy.put("fuyu-agent-approval", r#"{"onIsland":true}"#);
    let (world, _) = carrying(legacy, None, BTreeMap::new());
    let state = world.state.clone().expect("state");
    let off = BTreeMap::from([("approveOnIsland".to_owned(), Value::Bool(false))]);
    let (mut again, legacy) = carrying(FakeLegacy::default(), Some(state), off);
    assert!(!again.called.iter().any(|call| call.starts_with("legacy/v1")), "{:?}", again.called);
    assert_eq!(approves(&mut again), [false]);
    assert!(legacy.carried().is_empty());
}
