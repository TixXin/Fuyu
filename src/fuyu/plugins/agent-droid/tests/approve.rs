mod support;

use std::sync::Arc;

use fuyu_plugin::fake::Fake;
use fuyu_system_base::timer::{FakeTimer, TimerV1};
use fuyu_system_data::fs::FsV1;
use fuyu_system_legacy::{FakeLegacy, LegacyV1};
use fuyu_system_relay::{RelayV1, Reply};
use serde_json::json;
use support::{CARGO, World, fakes};

fn request() -> serde_json::Value {
    json!({ "session_id": "s", "hook_event_name": "PreToolUse", "permission_mode": "off", "tool_name": "Execute", "tool_input": { "command": "ls" } })
}

fn replies(world: &World) -> Vec<Reply> {
    world.relay.answered().into_iter().map(|answer| answer.reply).collect()
}

#[test]
fn switching_off_hands_back_the_waiting_card_says_nothing_later_and_touches_no_hook() {
    let mut world = World::new(None);
    world.install();
    let installed = world.file();
    world.ask("1", request());
    assert_eq!(world.cards().len(), 1);
    world.rules(false);
    assert!(world.cards().is_empty());
    world.ask("2", request());
    assert_eq!(replies(&world), [Reply::HandBack, Reply::Silent]);
    assert!(world.cards().is_empty());
    assert_eq!(world.file(), installed);
    world.rules(true);
    world.ask("3", request());
    assert_eq!(world.cards().len(), 1);
}

#[test]
fn a_request_waits_for_the_rules_and_is_given_back_when_none_come() {
    let start = |timer: Option<Arc<FakeTimer>>| {
        let (relay, fs) = fakes(None);
        let mut fake = Fake::new()
            .manifest(CARGO)
            .serve::<RelayV1>(relay.clone())
            .serve::<FsV1>(fs.clone())
            .serve::<LegacyV1>(Arc::new(FakeLegacy::default()));
        if let Some(timer) = timer {
            fake = fake.serve::<TimerV1>(timer);
        }
        World { fake: fake.start(), relay, fs }
    };
    let mut kept = start(None);
    kept.ask("1", request());
    assert!(replies(&kept).is_empty() && kept.cards().is_empty());
    kept.rules(true);
    assert_eq!(kept.cards().len(), 1);

    let timer = Arc::new(FakeTimer::default());
    let mut silent = start(Some(timer.clone()));
    assert!(timer.waits().contains(&5_000), "{:?}", timer.waits());
    silent.ask("1", request());
    assert_eq!(replies(&silent), [Reply::Silent]);
    assert!(silent.cards().is_empty());
}
