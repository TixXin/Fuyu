mod support;

use fuyu_contracts_agents::{Session, Status, approvals::Verdict, harness::HarnessV1};
use fuyu_system_relay::{Gone, RelayV1};
use serde_json::{Value, json};
use support::{World, request};

fn puts(world: &World) -> Vec<Vec<Session>> {
    let calls = world.fake.calls().iter().filter(|call| call.service == "agents.harness/v1" && call.method == "put");
    calls.map(|call| serde_json::from_value(call.body["sessions"].clone()).expect("sessions")).collect()
}

fn reported(world: &World) -> Session {
    let sessions = puts(world).pop().expect("a list was handed over");
    sessions.into_iter().find(|one| one.id == "s").expect("session")
}

fn waits(world: &World, after: &str) {
    let session = reported(world);
    let held = session.status == Status::Waiting && !session.stale && !session.ended;
    assert!(held, "after {after}: {session:?}");
}

#[test]
fn the_whole_list_is_handed_over_when_it_changes_or_is_asked_for() {
    let mut world = World::new(None);
    world.says("UserPromptSubmit", json!({ "prompt": "走" }));
    let session = reported(&world);
    assert_eq!((session.agent.as_str(), session.title.as_str(), session.status.clone()), ("codex", "走", Status::Working));
    let before = puts(&world).len();
    assert_eq!(world.fake.emit(HarnessV1::wanted(), &()), 1);
    assert_eq!(puts(&world).len(), before + 1);
}

#[test]
fn a_session_with_a_card_is_handed_over_as_waiting_until_the_card_is_over() {
    let other = |extra: Value| {
        let mut body = json!({ "agent_id": "helper", "tool_name": "Read", "tool_input": { "path": "a" } });
        body.as_object_mut().expect("body").extend(extra.as_object().expect("extra").clone());
        body
    };
    let mut world = World::new(None);
    world.says("UserPromptSubmit", json!({ "prompt": "走" }));
    world.ask("1", request("Bash", json!({ "command": "ls" })));
    waits(&world, "asked");
    let hooks = [
        ("PostToolUse", other(json!({}))),
        ("SessionStart", json!({ "source": "compact" })),
        ("SubagentStop", other(json!({}))),
        ("SessionEnd", other(json!({}))),
    ];
    for (event, extra) in hooks {
        world.says(event, extra);
        waits(&world, event);
    }
    world.decide("1", Verdict::Allow);
    assert_eq!(reported(&world).status, Status::Working);
    world.ask("2", request("Bash", json!({ "command": "ls" })));
    waits(&world, "asked again");
    assert_eq!(world.fake.emit(RelayV1::gone(), &Gone::new("2".to_owned())), 1);
    world.says("Stop", json!({}));
    assert_eq!(reported(&world).status, Status::Done);
}

#[test]
fn the_record_file_goes_along_and_a_turn_without_one_or_without_a_reply_still_counts() {
    let mut world = World::new(None);
    world.says("UserPromptSubmit", json!({ "prompt": "走", "transcript_path": null }));
    assert_eq!((reported(&world).status, reported(&world).record.as_str()), (Status::Working, ""));
    world.says("Stop", json!({ "transcript_path": null, "last_assistant_message": null }));
    assert_eq!(reported(&world).status, Status::Done);
    let path = "C:\\u\\.codex\\sessions\\rollout-1.jsonl";
    world.says("UserPromptSubmit", json!({ "prompt": "再走", "transcript_path": path }));
    assert_eq!(reported(&world).record, "C:/u/.codex/sessions/rollout-1.jsonl");
}
