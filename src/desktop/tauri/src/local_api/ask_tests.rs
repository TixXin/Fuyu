use serde_json::{json, Value};
use std::{
    thread,
    time::{Duration, Instant},
};

use super::{
    ask,
    ask_store::{parse, Outcome, Store, DEFAULT_TIMEOUT_SECS, MAX_QUEUED},
};

fn question(extra: Value) -> Value {
    let mut base = json!({ "source": "mcp-claude-code", "name": "Claude Code", "cwd": "/work/fuyu", "title": "Ship it?" });
    if let (Some(base), Some(extra)) = (base.as_object_mut(), extra.as_object()) {
        base.extend(extra.clone());
    }
    base
}

fn status(params: Value) -> u16 {
    parse(&params).err().map_or(0, |error| error.status)
}

#[test]
fn parse_takes_options_or_falls_back_to_yes_no() {
    let plain = parse(&question(json!({}))).unwrap();
    assert!(plain.options.is_empty());
    assert!(!plain.allow_text);
    assert_eq!(plain.timeout, Duration::from_secs(DEFAULT_TIMEOUT_SECS));
    let picked = parse(&question(json!({ "options": [{ "id": "a", "label": "A" }, { "id": "b", "label": "B" }], "allowText": true, "timeoutSeconds": 30 }))).unwrap();
    assert_eq!(picked.options.len(), 2);
    assert!(picked.allow_text);
    assert_eq!(picked.timeout, Duration::from_secs(30));
    assert_eq!(parse(&json!({ "source": "x", "title": "t" })).unwrap().name, "x");
}

#[test]
fn parse_rejects_bad_questions() {
    assert_eq!(status(question(json!({ "title": "" }))), 400);
    assert_eq!(status(json!({ "source": "x" })), 400);
    assert_eq!(status(question(json!({ "source": "Bad Source" }))), 400);
    assert_eq!(status(question(json!({ "options": [{ "id": "a", "label": "A" }] }))), 400);
    assert_eq!(status(question(json!({ "options": [{ "id": "a", "label": "A" }, { "id": "a", "label": "B" }] }))), 400);
    assert_eq!(status(question(json!({ "options": [{ "id": "A!", "label": "A" }, { "id": "b", "label": "B" }] }))), 400);
    assert_eq!(status(question(json!({ "timeoutSeconds": 0 }))), 400);
    assert_eq!(status(question(json!({ "timeoutSeconds": 601 }))), 400);
    assert_eq!(status(question(json!({ "allowText": "yes" }))), 400);
    assert_eq!(status(question(json!({ "colour": "red" }))), 400);
}

#[test]
fn answers_must_match_the_question() {
    let mut store = Store::default();
    let now = Instant::now();
    let yes_no = store.push(parse(&question(json!({}))).unwrap(), now, 0).unwrap();
    assert!(store.answer(yes_no.id, Some("maybe"), None).is_err());
    assert!(store.answer(yes_no.id, None, Some("free text")).is_err(), "a reply needs allowText");
    assert!(store.answer(yes_no.id, None, None).is_err());
    store.answer(yes_no.id, Some("yes"), None).unwrap();
    assert_eq!(store.take(yes_no.id), Some(Outcome::Answered { option: Some("yes".into()), text: None }));
    assert!(store.answer(yes_no.id, Some("yes"), None).is_err(), "an answered question is gone");

    let choices = store.push(parse(&question(json!({ "options": [{ "id": "a", "label": "A" }, { "id": "b", "label": "B" }], "allowText": true }))).unwrap(), now, 0).unwrap();
    assert!(store.answer(choices.id, Some("yes"), None).is_err(), "yes / no only stands in when there are no options");
    store.answer(choices.id, None, Some("  neither  ")).unwrap();
    assert_eq!(store.take(choices.id), Some(Outcome::Answered { option: None, text: Some("neither".into()) }));
}

#[test]
fn queue_is_capped_and_clear_leaves_every_waiter_unanswered() {
    let mut store = Store::default();
    let now = Instant::now();
    let ids: Vec<u64> = (0..MAX_QUEUED).map(|_| store.push(parse(&question(json!({}))).unwrap(), now, 0).unwrap().id).collect();
    assert_eq!(store.push(parse(&question(json!({}))).unwrap(), now, 0).err().map(|error| error.status), Some(429));
    store.decline(ids[0]).unwrap();
    assert_eq!(store.take(ids[0]), Some(Outcome::Declined));
    assert!(store.clear());
    assert!(store.list().is_empty());
    for id in &ids[1..] {
        assert_eq!(store.take(*id), Some(Outcome::Unanswered));
    }
    assert!(!store.clear());
}

#[test]
fn the_reply_never_picks_for_the_user() {
    assert_eq!(ask::reply(Outcome::Unanswered, "X").unwrap(), json!({ "status": "unanswered" }));
    assert_eq!(ask::reply(Outcome::Answered { option: Some("no".into()), text: None }, "X").unwrap(), json!({ "status": "answered", "option": "no", "text": null }));
    let declined = ask::reply(Outcome::Declined, "Claude Code").unwrap_err();
    assert_eq!(declined.status, 403);
    assert!(declined.message.contains("Claude Code"));
}

fn waiting_id(title: &str) -> Option<u64> {
    ask::island_list()["asks"].as_array().cloned().unwrap_or_default().iter().find(|ask| ask["title"] == title).and_then(|ask| ask["id"].as_u64())
}

fn ask_in_background(title: &str, timeout: u64) -> (thread::JoinHandle<Value>, u64) {
    let params = question(json!({ "title": title, "timeoutSeconds": timeout }));
    let handle = thread::spawn(move || ask::handle(&params).unwrap_or_else(|error| json!({ "error": error.status })));
    let deadline = Instant::now() + Duration::from_secs(5);
    loop {
        if let Some(id) = waiting_id(title) {
            return (handle, id);
        }
        assert!(Instant::now() < deadline, "the question never showed up");
        thread::sleep(Duration::from_millis(5));
    }
}

#[test]
fn a_held_request_returns_the_answer_given_on_the_island() {
    let (handle, id) = ask_in_background("held: answered", 30);
    ask::answer(id, Some("no"), None).unwrap();
    assert_eq!(handle.join().unwrap(), json!({ "status": "answered", "option": "no", "text": null }));
    assert!(!ask::waiting(id));

    let (handle, id) = ask_in_background("held: declined", 30);
    ask::decline(id).unwrap();
    assert_eq!(handle.join().unwrap(), json!({ "error": 403 }));
}

#[test]
fn a_held_request_times_out_unanswered_and_leaves_the_island() {
    let (handle, id) = ask_in_background("held: timeout", 1);
    assert_eq!(handle.join().unwrap(), json!({ "status": "unanswered" }));
    assert!(!ask::waiting(id));
    assert!(ask::answer(id, Some("yes"), None).is_err(), "a late answer is refused, not kept");
}

#[test]
fn a_question_goes_back_unanswered_at_once_when_the_island_closes() {
    let closed = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
    let watched = closed.clone();
    let params = question(json!({ "title": "held: island closes", "timeoutSeconds": 60 }));
    let asking = thread::spawn(move || ask::ask_unless(&params, move || watched.load(std::sync::atomic::Ordering::SeqCst)).unwrap());
    let started = Instant::now();
    let id = loop {
        if let Some(id) = waiting_id("held: island closes") {
            break id;
        }
        assert!(started.elapsed() < Duration::from_secs(5));
        thread::sleep(Duration::from_millis(10));
    };
    closed.store(true, std::sync::atomic::Ordering::SeqCst);
    assert_eq!(asking.join().unwrap(), json!({ "status": "unanswered" }));
    assert!(started.elapsed() < Duration::from_secs(20));
    assert!(ask::answer(id, Some("yes"), None).is_err());
}
