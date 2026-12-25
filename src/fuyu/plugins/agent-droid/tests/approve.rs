mod support;

use std::sync::Arc;

use fuyu_contracts_agents::agents::AgentsV1;
use fuyu_contracts_agents::jump::{FakeTerminals, TerminalsV1};
use fuyu_plugin::fake::Fake;
use fuyu_system_base::timer::{FakeTimer, TimerV1};
use fuyu_system_data::fs::FsV1;
use fuyu_system_legacy::{FakeLegacy, LegacyV1};
use fuyu_system_relay::{RelayV1, Reply};
use serde_json::json;
use support::{CARGO, Others, World, fakes};

const SWITCH: &str = "在岛上批准";

fn request() -> serde_json::Value {
    json!({ "session_id": "s", "hook_event_name": "PreToolUse", "permission_mode": "off", "tool_name": "Execute", "tool_input": { "command": "ls" } })
}

fn after(legacy: FakeLegacy) -> World {
    let (relay, fs) = fakes(None);
    let fake = Fake::new()
        .manifest(CARGO)
        .serve::<RelayV1>(relay.clone())
        .serve::<FsV1>(fs.clone())
        .serve::<LegacyV1>(Arc::new(legacy))
        .serve::<TimerV1>(Arc::new(FakeTimer::default()))
        .serve::<TerminalsV1>(Arc::new(FakeTerminals::default()))
        .serve::<AgentsV1>(Arc::new(Others::default()))
        .start();
    World { fake, relay, fs }
}

fn on_island(world: &mut World) -> bool {
    world.ask("probe", request());
    world.relay.answered().is_empty()
}

#[test]
fn switching_off_hands_back_the_shown_card_and_every_later_request_and_touches_no_hook() {
    let mut world = World::new(None);
    world.click("安装钩子");
    let installed = world.file();
    world.ask("1", request());
    assert!(world.fake.banner("approval").is_some());
    let page = world.page();
    world.fake.toggle(&page, SWITCH, false);
    assert!(world.fake.banner("approval").is_none());
    world.ask("2", request());
    let replies: Vec<Reply> = world.relay.answered().into_iter().map(|answer| answer.reply).collect();
    assert_eq!(replies, [Reply::HandBack, Reply::HandBack]);
    assert!(world.fake.banner("approval").is_none() && world.shows("自动放行时本来不问的也会问"), "{:?}", world.texts());
    assert_eq!(world.file(), installed);

    let mut again = World::on(Arc::new(Default::default()), world.fs.clone(), Fake::new());
    assert!(!on_island(&mut again));
    again.fake.toggle(&page, SWITCH, true);
    again.ask("3", request());
    assert!(again.fake.banner("approval").is_some());
}

#[test]
fn a_new_computer_starts_with_it_on() {
    assert!(on_island(&mut after(FakeLegacy::default())));
}

#[test]
fn what_the_old_fuyu_had_is_kept_and_never_turned_on_for_the_user() {
    let had = |values: &[(&str, &str)], incomplete: bool| {
        let legacy = FakeLegacy::default();
        legacy.set_home("C:/old");
        for (key, value) in values {
            legacy.put(key, value);
        }
        legacy.set_incomplete(incomplete);
        let mut world = after(legacy);
        (on_island(&mut world), world.fs.file("data/test-plugin/approve.json").is_some())
    };
    assert!(had(&[("fuyu-agent-approval", r#"{"onIsland":true,"whenInFront":false}"#)], false).0);
    assert!(!had(&[("fuyu-agent-approval", r#"{"onIsland":false}"#)], false).0);
    assert!(!had(&[("fuyu-agent-approval", "broken")], false).0);
    assert!(!had(&[("fuyu-settings", "{}")], false).0);
    assert!(!had(&[], false).0);
    assert_eq!(had(&[], true), (false, false));
}

#[test]
fn a_switch_that_cannot_be_read_is_off() {
    let (relay, fs) = fakes(None);
    fs.put("data/test-plugin/approve.json", vec![0xff, 0xfe]);
    let mut world = World::on(relay, fs, Fake::new());
    assert!(!on_island(&mut world));
}
