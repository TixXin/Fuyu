use fuyu_contracts_agents::agents::{AgentsV1, Key};
use fuyu_contracts_agents::approvals::Approval;
use fuyu_contracts_agents::control::{Can, No, Outcome, Via};
use fuyu_contracts_agents::keep_awake::{KeepAwakeV1, Status as Awake};
use fuyu_contracts_agents::transcript::{Entry, Page, Who};
use fuyu_contracts_agents::{Session, Status};
use fuyu_contracts_planner::todos::{Listing, Todo, TodosV1};
use fuyu_system_machine::power::PowerV1;
use mobile_bridge::calls::METHODS;
use serde_json::{Value, json};

use crate::world::phone::Phone;
use crate::world::{NOW, World};

fn paired() -> (World, Phone, u64) {
    let mut world = World::new();
    let mut phone = Phone::new("phone-0001", "A");
    let link = world.paired(&mut phone);
    (world, phone, link)
}

fn session(id: &str, status: Status) -> Session {
    Session::new(id.into())
        .with_title("Fix the build".into())
        .with_folder("C:/work".into())
        .with_status(status)
        .with_agent("claude".into())
        .with_updated_ms(NOW - 5)
        .with_turn_ms(if status == Status::Working { NOW - 9 } else { 0 })
        .with_listed(true)
}

fn entry(pos: u64, text: &str) -> Entry {
    Entry::new().with_pos(pos).with_who(if pos % 2 == 1 { Who::User } else { Who::Agent }).with_text(text.into()).with_at_ms(NOW).with_cut(false)
}

fn key(id: &str) -> Key {
    Key::new("claude".into(), id.into())
}

fn begin(world: &mut World, link: u64, phone: &mut Phone, method: &str, params: Value) -> i64 {
    world.heard(phone);
    let (id, frame) = phone.request(method, params);
    world.message(link, &frame);
    id
}

#[test]
fn about_names_every_method_there_is() {
    let (mut world, mut phone, link) = paired();
    let about = world.ask(link, &mut phone, "desktop.about", json!({}))["r"].clone();
    assert_eq!(about["methods"], json!(METHODS));
    assert_eq!((&about["features"], &about["controlAllowed"], &about["keepAwake"]), (&json!(["transcript.before"]), &json!(false), &json!(true)));
    for method in ["agents.usage", "surfaces.list", "push.register", "agents.newSession", "control.uploadBegin"] {
        let answer = world.ask(link, &mut phone, method, json!({}));
        assert_eq!(answer["e"]["code"], "UNKNOWN_METHOD");
        assert!(!answer["e"]["message"].as_str().unwrap().is_empty());
    }
}

#[test]
fn sessions_come_with_what_waits_in_them() {
    let (mut world, mut phone, link) = paired();
    world.net.net().waiting = vec![Approval::new().with_agent("claude".into()).with_session("s1".into())];
    let id = begin(&mut world, link, &mut phone, "agents.sessions", json!({}));
    let (call, _) = world.pending("sessions").pop().unwrap();
    let archived = session("s3", Status::Done).with_archived(true);
    world.fake.reply(call, &vec![session("s1", Status::Working), session("s2", Status::Waiting), archived]);
    let told = world.answer(&mut phone, id).unwrap()["r"].clone();
    assert_eq!(told["others"], json!([]));
    assert_eq!(told["sessions"].as_array().unwrap().len(), 2);
    assert_eq!(
        told["sessions"][0],
        json!({
            "key": "claude:s1", "provider": "claude", "sessionId": "s1", "title": "Fix the build", "cwd": "C:/work", "phase": "running",
            "light": "working", "updatedAt": NOW - 5, "remoteHost": null, "listed": true, "unseen": false, "turnStartedAt": NOW - 9,
            "pendingApprovals": 1,
        })
    );
    assert_eq!((&told["sessions"][1]["phase"], &told["sessions"][1]["light"]), (&json!("waiting"), &json!("needs")));
}

#[test]
fn a_change_of_the_sessions_is_told_as_counts() {
    let (mut world, mut phone, _) = paired();
    world.fake.emit(AgentsV1::sessions(), &vec![session("s1", Status::Working)]);
    assert!(world.heard(&mut phone).is_empty());
    let later = session("s1", Status::Working).with_updated_ms(NOW);
    world.fake.emit(AgentsV1::sessions(), &vec![later]);
    assert!(world.heard(&mut phone).is_empty());
    world.fake.emit(AgentsV1::sessions(), &vec![session("s1", Status::Waiting), session("s2", Status::Working)]);
    assert_eq!(world.heard(&mut phone), [json!({ "t": "evt", "n": "agents.changed", "d": { "count": 2, "running": 1, "waiting": 1, "failed": 0 } })]);
}

#[test]
fn a_conversation_is_read_from_its_end_backwards() {
    let (mut world, mut phone, link) = paired();
    world.transcripts.set(key("s1"), 0, Page::new().with_entries(vec![entry(3, "c"), entry(4, "d")]).with_before(3).with_missing(None));
    world.transcripts.set(key("s1"), 3, Page::new().with_entries(vec![entry(1, "a"), entry(2, "b")]).with_before(0).with_missing(None));
    let ask = |more: Value| {
        let mut params = json!({ "provider": "claude", "sessionId": "s1" });
        params.as_object_mut().unwrap().extend(more.as_object().unwrap().clone());
        params
    };
    let mut tail = |more: Value| world.ask(link, &mut phone, "transcript.tail", ask(more));
    let all = tail(json!({}))["r"].clone();
    let texts = |tail: &Value| -> Vec<String> {
        tail["messages"].as_array().unwrap().iter().map(|one| one["blocks"][0]["text"].as_str().unwrap().to_owned()).collect()
    };
    assert_eq!((texts(&all), &all["nextCursor"], &all["hasMore"]), (["a", "b", "c", "d"].map(String::from).to_vec(), &json!("4"), &json!(false)));
    assert_eq!(all["messages"][0], json!({ "id": "e1", "seq": 1, "role": "user", "blocks": [{ "kind": "text", "text": "a" }], "timestamp": NOW }));
    let newest = tail(json!({ "limit": 2 }))["r"].clone();
    assert_eq!((texts(&newest), &newest["hasMore"]), (["c", "d"].map(String::from).to_vec(), &json!(true)));
    let older = tail(json!({ "limit": 2, "before": "3" }))["r"].clone();
    assert_eq!((texts(&older), &older["hasMore"]), (["a", "b"].map(String::from).to_vec(), &json!(false)));
    assert_eq!(texts(&tail(json!({ "cursor": "3" }))["r"]), ["d"]);
    for (more, code) in [
        (json!({ "cursor": "3", "before": "3" }), "BAD_PARAMS"),
        (json!({ "before": "x" }), "BAD_PARAMS"),
        (json!({ "limit": 0 }), "BAD_PARAMS"),
        (json!({ "limit": 201 }), "BAD_PARAMS"),
        (json!({ "sessionId": "other" }), "NOT_FOUND"),
    ] {
        assert_eq!(tail(more)["e"]["code"], code);
    }
}

#[test]
fn a_long_conversation_fits_into_one_frame() {
    let (mut world, mut phone, link) = paired();
    let long = "\u{4f60}\"\n".repeat(12_000);
    let entries = (1..=9).map(|pos| entry(pos, &long)).collect();
    world.transcripts.set(key("s1"), 0, Page::new().with_entries(entries).with_before(0).with_missing(None));
    world.heard(&mut phone);
    let (_, frame) = phone.request("transcript.tail", json!({ "provider": "claude", "sessionId": "s1" }));
    world.message(link, &frame);
    let sent = world.ciphers().pop().unwrap();
    assert!(sent.to_string().len() < 262_144, "{}", sent.to_string().len());
    let told = phone.read(&sent)["r"].clone();
    assert_eq!((&told["hasMore"], &told["nextCursor"]), (&json!(true), &json!("9")));
}

#[test]
fn a_followed_session_sends_only_what_is_new() {
    let (mut world, mut phone, link) = paired();
    let mut other = Phone::new("phone-0002", "B");
    let other_link = world.paired(&mut other);
    let page = |entries: Vec<Entry>| Page::new().with_entries(entries).with_before(0).with_missing(None);
    world.transcripts.set(key("s1"), 0, page(vec![entry(1, "a")]));
    world.fake.emit(AgentsV1::sessions(), &vec![session("s1", Status::Working)]);
    let follow = json!({ "provider": "claude", "sessionId": "s1", "cursor": "1" });
    assert_eq!(world.ask(link, &mut phone, "transcript.subscribe", follow.clone())["r"], json!({ "watching": true }));
    world.heard(&mut other);
    world.transcripts.set(key("s1"), 0, page(vec![entry(1, "a"), entry(2, "b")]));
    let moved = session("s1", Status::Working).with_updated_ms(NOW);
    world.sent();
    world.fake.emit(AgentsV1::sessions(), &vec![moved]);
    let frames = world.ciphers();
    assert_eq!(frames.len(), 1);
    let told = phone.read(&frames[0]);
    assert_eq!(told["n"], "transcript.appended");
    assert_eq!((&told["d"]["messages"][0]["seq"], &told["d"]["nextCursor"]), (&json!(2), &json!("2")));
    assert_eq!(world.ask(link, &mut phone, "transcript.unsubscribe", follow)["r"], json!({ "watching": false }));
    let asked = world.transcripts.asked().len();
    world.fake.emit(AgentsV1::sessions(), &vec![session("s1", Status::Working)]);
    assert_eq!(world.transcripts.asked().len(), asked);
    assert_eq!(world.ask(other_link, &mut other, "desktop.about", json!({}))["ok"], true);
}

#[test]
fn a_phone_follows_eight_sessions_and_none_once_it_is_gone() {
    let (mut world, mut phone, link) = paired();
    for at in 0..9 {
        world.transcripts.set(key(&format!("s{at}")), 0, Page::default());
        world.ask(link, &mut phone, "transcript.subscribe", json!({ "provider": "claude", "sessionId": format!("s{at}") }));
    }
    let all: Vec<Session> = (0..9).map(|at| session(&format!("s{at}"), Status::Working)).collect();
    let asked = world.transcripts.asked().len();
    world.fake.emit(AgentsV1::sessions(), &all);
    let read: Vec<String> = world.transcripts.asked().split_off(asked).into_iter().map(|ask| ask.id).collect();
    assert_eq!(read, (1..9).map(|at| format!("s{at}")).collect::<Vec<_>>());
    world.drops(link);
    assert_eq!(world.fake.emit(AgentsV1::sessions(), &Vec::<Session>::new()), 0);
}

#[test]
fn what_a_session_can_do_is_told_with_a_reason() {
    let (mut world, mut phone, link) = paired();
    let params = json!({ "provider": "claude", "sessionId": "s1" });
    world.control.set_can(Can::new().with_send(Some(Via::Editor)).with_no_send(None).with_no_interrupt(Some(No::Idle)));
    let can = world.ask(link, &mut phone, "control.capabilities", params.clone())["r"].clone();
    assert_eq!((&can["canSendPrompt"], &can["controlTier"], &can["canInterrupt"], &can["canApprove"]), (&json!(true), &json!("L1"), &json!(false), &json!(false)));
    assert!(can.get("reasonCode").is_none());
    world.control.set_can(Can::new().with_send(None).with_no_send(Some(No::NoExtension)).with_no_interrupt(None));
    let can = world.ask(link, &mut phone, "control.capabilities", params.clone())["r"].clone();
    assert_eq!((&can["canSendPrompt"], &can["controlTier"], &can["reasonCode"]), (&json!(false), &json!("L3"), &json!("NEEDS_IDE_EXTENSION")));
    world.control.answer(Outcome::new().with_via(Some(Via::Tmux)).with_no(None));
    assert_eq!(world.ask(link, &mut phone, "control.interrupt", params.clone())["r"], json!({ "stopped": true, "mode": "tmux" }));
    assert_eq!(world.control.stopped(), [key("s1")]);
    assert_eq!(world.ask(link, &mut phone, "control.slashCommands", params)["r"]["commands"], json!([]));
}

#[test]
fn todos_go_both_ways() {
    let (mut world, mut phone, link) = paired();
    let todo = Todo::new("t1".into(), "Buy milk".into()).with_date("2027-01-15".into());
    let id = begin(&mut world, link, &mut phone, "todos.list", json!({ "date": "2027-01-15" }));
    let (call, asked) = world.pending("list").pop().unwrap();
    assert_eq!(asked["date"], "2027-01-15");
    world.fake.reply(call, &Listing::new().with_date("2027-01-15".into()).with_todos(vec![todo.clone()]));
    let day = world.answer(&mut phone, id).unwrap()["r"].clone();
    assert_eq!(day["todos"], json!([{ "id": "t1", "title": "Buy milk", "completed": false, "createdAt": 0, "date": "2027-01-15" }]));
    assert_eq!((&day["scheduled"], &day["activeTodoId"]), (&json!([]), &json!(null)));
    let id = begin(&mut world, link, &mut phone, "todos.update", json!({ "id": "t1", "completed": true }));
    let (call, asked) = world.pending("update").pop().unwrap();
    assert_eq!((&asked["id"], &asked["completed"]), (&json!("t1"), &json!(true)));
    world.fake.reply(call, &todo.with_completed(true));
    assert_eq!(world.answer(&mut phone, id).unwrap()["r"]["completed"], true);
    let id = begin(&mut world, link, &mut phone, "todos.remove", json!({ "id": "t1" }));
    let (call, _) = world.pending("remove").pop().unwrap();
    world.fake.fail(call, "not-found", "no such todo");
    assert_eq!(world.answer(&mut phone, id).unwrap()["e"]["code"], "NOT_FOUND");
    for (method, params) in [("todos.list", json!({ "date": "15/01/2027" })), ("todos.add", json!({})), ("todos.update", json!({ "completed": true }))] {
        assert_eq!(world.ask(link, &mut phone, method, params)["e"]["code"], "BAD_PARAMS");
    }
    world.fake.emit(TodosV1::changed(), &Default::default());
    assert_eq!(world.heard(&mut phone)[0]["n"], "todos.changed");
}

#[test]
fn locking_and_staying_awake_are_told() {
    let (mut world, mut phone, _) = paired();
    world.fake.emit(PowerV1::lock(), &());
    world.fake.emit(PowerV1::unlock(), &());
    world.fake.emit(KeepAwakeV1::status(), &Awake::default());
    world.fake.emit(KeepAwakeV1::status(), &Awake::new().with_active(true).with_manual(true));
    assert_eq!(
        world.heard(&mut phone),
        [
            json!({ "t": "evt", "n": "desktop.lock", "d": { "locked": true } }),
            json!({ "t": "evt", "n": "desktop.lock", "d": { "locked": false } }),
            json!({ "t": "evt", "n": "desktop.keepAwake", "d": { "active": true, "agentActive": false, "manualActive": true } }),
        ]
    );
}
