mod support;

use std::collections::BTreeMap;

use fuyu_contracts_agents::{Session, Status, approvals::Verdict, harness::HarnessV1};
use fuyu_system_relay::{Gone, RelayV1, Shown};
use serde_json::{Value, json};
use support::{World, tool};

fn puts(world: &World) -> Vec<(u64, Vec<Session>)> {
    let calls = world.fake.calls().iter().filter(|call| call.service == "agents.harness/v1" && call.method == "put");
    calls.map(|call| (call.id, serde_json::from_value(call.body["sessions"].clone()).expect("sessions"))).collect()
}

fn reported(world: &World) -> Session {
    let (_, sessions) = puts(world).pop().expect("a list was handed over");
    sessions.into_iter().find(|one| one.id == "s").expect("session")
}

fn asks(world: &mut World, id: &str, channel: &str) {
    let body = match channel {
        "ask" => {
            let input = json!({ "questions": [{ "question": "好吗？", "options": [{ "label": "好" }] }] });
            tool("s", "PreToolUse", "AskUserQuestion", input)
        }
        _ => tool("s", "PermissionRequest", "Bash", json!({ "command": "ls" })),
    };
    world.ask(id, channel, body);
}

fn waits(world: &World, after: &str) {
    let session = reported(world);
    let held = session.status == Status::Waiting && !session.stale && !session.ended;
    assert!(held, "after {after}: {session:?}");
}

fn noise(world: &mut World) {
    let other = |extra: Value| {
        let mut body = json!({ "agent_id": "helper", "tool_name": "Read", "tool_input": { "file_path": "a" } });
        body.as_object_mut().expect("body").extend(extra.as_object().expect("extra").clone());
        body
    };
    let hooks = [
        ("PreToolUse", other(json!({}))),
        ("PostToolUse", other(json!({}))),
        ("PreCompact", json!({})),
        ("SessionStart", json!({ "source": "compact" })),
        ("Notification", json!({ "message": "needs you" })),
        ("SubagentStop", other(json!({}))),
        ("SessionEnd", other(json!({}))),
    ];
    for (event, extra) in hooks {
        world.says(event, extra);
        waits(world, event);
    }
}

#[test]
fn the_whole_list_is_handed_over_when_it_changes_or_is_asked_for() {
    let mut world = World::new(None);
    assert!(puts(&world).pop().is_some_and(|(_, sessions)| sessions.is_empty()));
    world.says("UserPromptSubmit", json!({ "prompt": "做" }));
    let session = reported(&world);
    assert_eq!((session.agent.as_str(), session.title.as_str(), session.status.clone()), ("claudeCode", "做", Status::Working));
    assert!(!session.listed && !session.unseen);
    let before = puts(&world).len();
    world.fake.change_settings(BTreeMap::new());
    assert_eq!(puts(&world).len(), before, "nothing changed");
    assert_eq!(world.fake.emit(HarnessV1::wanted(), &()), 1);
    assert_eq!(puts(&world).len(), before + 1);
    world.says("SessionEnd", json!({}));
    assert!(reported(&world).ended);
}

#[test]
fn what_is_compacted_while_nobody_is_there_does_not_start_to_work() {
    let compact = |world: &mut World| {
        world.says("PreCompact", json!({ "trigger": "auto" }));
        world.says("SessionStart", json!({ "source": "compact" }));
        world.says("PostCompact", json!({}));
    };
    let mut world = World::new(None);
    compact(&mut world);
    assert!(world.sessions().is_empty(), "a compaction alone is no conversation");
    world.says("UserPromptSubmit", json!({ "prompt": "做" }));
    compact(&mut world);
    assert_eq!(reported(&world).status, Status::Working);
    world.says("Stop", json!({ "last_assistant_message": "要哪个？\n\n↩" }));
    let before = reported(&world);
    world.fake.pass(3_240_000);
    compact(&mut world);
    let after = reported(&world);
    assert_eq!((after.status, after.your_turn, after.updated_ms), (Status::Done, true, before.updated_ms));
}

#[test]
fn a_session_says_which_notices_are_off_and_whether_a_card_is_up() {
    let mut world = World::new(None);
    world.says("UserPromptSubmit", json!({ "prompt": "做" }));
    let session = reported(&world);
    assert!(!session.quiet_done && !session.quiet_waiting && !session.carded);

    asks(&mut world, "1", "approval");
    assert!(reported(&world).carded);

    world.fake.change_settings(BTreeMap::from([("doneNotice".to_owned(), Value::Bool(false))]));
    let session = reported(&world);
    assert!(session.quiet_done && !session.quiet_waiting);

    world.fake.change_settings(BTreeMap::from([("waitingNotice".to_owned(), Value::Bool(false))]));
    assert!(reported(&world).quiet_waiting);
}

#[test]
fn nothing_is_said_when_nobody_takes_the_list() {
    let mut world = World::new(None);
    world.says("UserPromptSubmit", json!({ "prompt": "做" }));
    for (id, _) in puts(&world) {
        world.fake.fail(id, "unavailable", "no AI sessions plugin");
    }
    world.says("Stop", json!({}));
    assert_eq!(reported(&world).status, Status::Done);
}

#[test]
fn a_session_with_a_card_is_handed_over_as_waiting_until_the_card_is_answered() {
    for channel in ["approval", "ask"] {
        let mut world = World::new(None);
        world.says("UserPromptSubmit", json!({ "prompt": "做" }));
        asks(&mut world, "1", channel);
        waits(&world, "asked");
        noise(&mut world);
        if channel == "approval" {
            world.decide("1", Verdict::Allow);
        } else {
            world.relay.press(Shown::new("1".into(), "digest-1".into()));
            world.decide_with("1", Verdict::Answers, |said| {
                said.answers.insert("好吗？".into(), "好".into());
            });
        }
        assert_eq!(reported(&world).status, Status::Working, "{channel}");
    }
}

#[test]
fn a_card_that_is_given_back_or_runs_out_lets_the_hooks_say_again() {
    let mut handed = World::new(None);
    asks(&mut handed, "1", "approval");
    asks(&mut handed, "2", "approval");
    handed.decide("1", Verdict::HandBack);
    noise(&mut handed);
    handed.decide("2", Verdict::HandBack);
    waits(&handed, "given back");
    handed.says("PreToolUse", json!({ "tool_name": "Read", "tool_input": {} }));
    assert_eq!(reported(&handed).status, Status::Working);
    let mut late = World::new(None);
    asks(&mut late, "1", "approval");
    assert_eq!(late.fake.emit(RelayV1::gone(), &Gone::new("1".to_owned())), 1);
    waits(&late, "ran out");
    late.says("SessionEnd", json!({}));
    let ended = reported(&late);
    assert!(ended.ended && ended.status == Status::Idle, "{ended:?}");
}

#[test]
fn the_record_file_the_hooks_name_goes_along_and_a_subagent_does_not_change_it() {
    let mut world = World::new(None);
    world.says("UserPromptSubmit", json!({ "prompt": "做", "transcript_path": "C:\\c\\projects\\p\\s.jsonl" }));
    assert_eq!(reported(&world).record, "C:/c/projects/p/s.jsonl");
    world.says("PreToolUse", json!({ "agent_id": "helper", "transcript_path": "C:/c/other.jsonl", "tool_name": "Read" }));
    world.says("Stop", json!({}));
    assert_eq!(reported(&world).record, "C:/c/projects/p/s.jsonl");
}

#[test]
fn subagent_hooks_report_a_child_session_under_its_parent() {
    let mut world = World::new(None);
    world.says("UserPromptSubmit", json!({ "prompt": "主任务" }));
    world.says(
        "PreToolUse",
        json!({
            "agent_id": "sub-1",
            "agent_type": "Explore",
            "tool_name": "Read",
            "tool_input": { "file_path": "src/lib.rs" },
        }),
    );
    let (_, list) = puts(&world).pop().expect("sessions");
    let parent = list.iter().find(|one| one.id == "s").expect("parent");
    let child = list.iter().find(|one| one.id == "sub-1").expect("child");
    assert_eq!((parent.parent_id.as_str(), parent.status.clone()), ("", Status::Working));
    assert_eq!(
        (child.parent_id.as_str(), child.title.as_str(), child.status.clone(), child.ended),
        ("s", "Explore", Status::Working, false)
    );
    assert_eq!(child.detail, "Read src/lib.rs");

    world.says("SubagentStop", json!({ "agent_id": "sub-1" }));
    let (_, list) = puts(&world).pop().expect("sessions");
    let stopped = list.iter().find(|one| one.id == "sub-1").expect("child");
    assert_eq!((stopped.status.clone(), stopped.ended), (Status::Done, true));

    world.says(
        "PreToolUse",
        json!({ "agent_id": "sub-2", "tool_name": "Bash", "tool_input": { "command": "ls" } }),
    );
    world.says("SessionEnd", json!({}));
    let (_, list) = puts(&world).pop().expect("sessions");
    let sub2 = list.iter().find(|one| one.id == "sub-2").expect("sub-2");
    assert!(sub2.ended && sub2.status == Status::Idle);
}

#[test]
fn old_state_keeps_future_statuses_and_skips_only_broken_sessions() {
    let saved = json!({"sessions":[
        {"id":"one","status":"working"},
        {"id":"broken","status":17},
        {"id":"two","status":"paused","title":"保留"}
    ]});
    let desk: agent_claude::Claude = serde_json::from_value(saved).unwrap();
    let written = serde_json::to_value(desk).unwrap();
    assert_eq!(written["version"], 1);
    assert_eq!(written["sessions"].as_array().unwrap().len(), 2);
    assert_eq!(written["sessions"][1]["status"], "paused");
    assert_eq!(written["sessions"][1]["title"], "保留");
}
