#![cfg(windows)]

use std::path::PathBuf;
use std::sync::mpsc::{Receiver, channel};
use std::thread;
use std::time::{Duration, Instant};

use fuyu_relay::{
    Card, Client, Decision, Desk, Endpoint, Event, Outcome, Refusal, Request, VERSION, drain, new_id, store,
};

const STUCK: Duration = Duration::from_secs(120);
const NEVER: Duration = Duration::from_secs(3600);

struct Home(PathBuf);

impl Home {
    fn new() -> Self {
        let path = std::env::temp_dir().join(format!("fuyu-relay-test-{}", new_id().unwrap()));
        std::fs::create_dir_all(&path).unwrap();
        Self(path)
    }

    fn endpoint(&self) -> Endpoint {
        let endpoint = Endpoint::new(&self.0);
        endpoint.record_program(&std::env::current_exe().unwrap()).unwrap();
        endpoint
    }
}

impl Drop for Home {
    fn drop(&mut self) {
        std::fs::remove_dir_all(&self.0).ok();
    }
}

fn request(command: &str, wait: bool) -> Request {
    Request {
        version: VERSION,
        id: new_id().unwrap(),
        channel: "approval".to_owned(),
        args: vec!["claudeCode".to_owned()],
        wait,
        body: format!(r#"{{"session_id":"s-1","tool_input":{{"command":"{command}"}}}}"#).into_bytes(),
        ..Request::default()
    }
}

fn send(endpoint: &Endpoint, request: &Request) -> Receiver<Outcome> {
    let (done, outcome) = channel();
    let mut client = Client::new(endpoint.clone());
    client.wait = NEVER;
    client.reconnect = Duration::from_secs(60);
    let request = request.clone();
    thread::spawn(move || done.send(client.send(&request)));
    outcome
}

fn end(outcome: &Receiver<Outcome>) -> Outcome {
    outcome.recv_timeout(STUCK).unwrap()
}

fn hand_back(desk: &Desk, card: &Card) {
    desk.decide(&card.request.id, &card.digest, Decision::HandBack)
        .unwrap();
}

fn card(events: &Receiver<Event>) -> Card {
    match events.recv_timeout(STUCK).unwrap() {
        Event::Card(card) => *card,
        other => panic!("expected a card, got {other:?}"),
    }
}

fn allow(desk: &Desk, card: &Card) -> Result<(), Refusal> {
    desk.decide(&card.request.id, &card.digest, Decision::Answer(b"allow".to_vec()))
}

#[test]
fn allowing_the_second_card_of_one_session_leaves_the_first_waiting() {
    let home = Home::new();
    let endpoint = home.endpoint();
    let (desk, events) = Desk::open(&endpoint, NEVER).unwrap();
    let first = send(&endpoint, &request("rm -rf build", true));
    let first_card = card(&events);
    let second = send(&endpoint, &request("cargo test", true));
    let second_card = card(&events);
    allow(&desk, &second_card).unwrap();
    assert_eq!(end(&second), Outcome::Answer(b"allow".to_vec()));
    hand_back(&desk, &first_card);
    assert_eq!(end(&first), Outcome::HandBack);
}

#[test]
fn the_same_command_twice_is_two_cards() {
    let home = Home::new();
    let endpoint = home.endpoint();
    let (desk, events) = Desk::open(&endpoint, NEVER).unwrap();
    let first = send(&endpoint, &request("git push", true));
    let first_card = card(&events);
    let second = send(&endpoint, &request("git push", true));
    let second_card = card(&events);
    assert_ne!(first_card.request.id, second_card.request.id);
    allow(&desk, &first_card).unwrap();
    assert_eq!(end(&first), Outcome::Answer(b"allow".to_vec()));
    assert_eq!(allow(&desk, &first_card), Err(Refusal::Settled));
    hand_back(&desk, &second_card);
    assert_eq!(end(&second), Outcome::HandBack);
}

#[test]
fn an_answer_for_other_content_is_not_given() {
    let home = Home::new();
    let endpoint = home.endpoint();
    let (desk, events) = Desk::open(&endpoint, NEVER).unwrap();
    let first = send(&endpoint, &request("ls", true));
    let first_card = card(&events);
    let second = send(&endpoint, &request("format c:", true));
    let second_card = card(&events);
    let mixed = desk.decide(&second_card.request.id, &first_card.digest, Decision::Answer(b"allow".to_vec()));
    assert_eq!(mixed, Err(Refusal::OtherContent));
    for (card, outcome) in [(&second_card, &second), (&first_card, &first)] {
        hand_back(&desk, card);
        assert_eq!(end(outcome), Outcome::HandBack);
    }
}

#[test]
fn an_unanswered_card_is_handed_back_and_closed() {
    let home = Home::new();
    let endpoint = home.endpoint();
    let (desk, events) = Desk::open(&endpoint, Duration::from_millis(700)).unwrap();
    for _ in 0..2 {
        thread::sleep(Duration::from_millis(300));
        let outcome = send(&endpoint, &request("ls", true));
        let waiting = card(&events);
        assert_eq!(end(&outcome), Outcome::HandBack);
        match events.recv_timeout(STUCK).unwrap() {
            Event::Closed(id) => assert_eq!(id, waiting.request.id),
            other => panic!("expected the card to close, got {other:?}"),
        }
        assert!(allow(&desk, &waiting).is_err());
    }
}

#[test]
fn quitting_hands_every_waiting_request_back_at_once() {
    let home = Home::new();
    let endpoint = home.endpoint();
    let (desk, events) = Desk::open(&endpoint, NEVER).unwrap();
    let first = send(&endpoint, &request("ls", true));
    let waiting = card(&events);
    let second = send(&endpoint, &request("pwd", true));
    card(&events);
    desk.hand_back_all(STUCK);
    assert_eq!(end(&first), Outcome::HandBack);
    assert_eq!(end(&second), Outcome::HandBack);
    assert_eq!(allow(&desk, &waiting), Err(Refusal::Settled));
    assert_eq!(
        end(&send(&endpoint, &request("ls", true))),
        Outcome::HandBack
    );
}

#[test]
fn a_report_reaches_the_app_without_waiting() {
    let home = Home::new();
    let endpoint = home.endpoint();
    let (_desk, events) = Desk::open(&endpoint, NEVER).unwrap();
    let report = request("ls", false);
    let outcome = send(&endpoint, &report);
    match events.recv_timeout(STUCK).unwrap() {
        Event::Note(note) => assert_eq!(*note, report),
        other => panic!("expected a note, got {other:?}"),
    }
    assert_eq!(end(&outcome), Outcome::HandBack);
}

#[test]
fn a_closed_app_means_no_waiting_and_reports_are_kept() {
    let home = Home::new();
    let endpoint = home.endpoint();
    assert_eq!(
        end(&send(&endpoint, &request("ls", true))),
        Outcome::NotListening
    );
    let report = request("ls", false);
    store(&home.0, &report).unwrap();
    assert_eq!(drain(&home.0), vec![report]);
    assert!(drain(&home.0).is_empty());
}

#[test]
fn another_program_holding_the_name_gets_nothing() {
    let home = Home::new();
    let endpoint = home.endpoint();
    let (desk, events) = Desk::open(&endpoint, NEVER).unwrap();
    assert!(Desk::open(&endpoint, NEVER).is_err());
    let stranger = serde_json::json!({ "program": std::env::temp_dir().join("not-fuyu.exe") }).to_string();
    std::fs::write(home.0.join("relay.json"), stranger).unwrap();
    assert_eq!(end(&send(&endpoint, &request("ls", true))), Outcome::Stranger);
    let known = request("pwd", true);
    let outcome = send(&home.endpoint(), &known);
    let first_card = card(&events);
    assert_eq!(first_card.request.id, known.id);
    hand_back(&desk, &first_card);
    assert_eq!(end(&outcome), Outcome::HandBack);
}

#[test]
fn a_short_path_or_an_alias_reaches_the_same_desk() {
    let root = Home::new();
    let spaced = root.0.join("fuyu space home");
    std::fs::create_dir_all(spaced.join("sub")).unwrap();
    let endpoint = Endpoint::new(&spaced);
    endpoint.record_program(&std::env::current_exe().unwrap()).unwrap();
    let (desk, events) = Desk::open(&endpoint, NEVER).unwrap();
    let mut aliases = vec![spaced.join("sub").join("..")];
    if let Some(short) = fuyu_relay::short_path(&spaced) {
        aliases.push(PathBuf::from(short));
    }
    for alias in aliases {
        let outcome = send(&Endpoint::new(alias), &request("ls", true));
        let waiting = card(&events);
        allow(&desk, &waiting).unwrap();
        assert_eq!(end(&outcome), Outcome::Answer(b"allow".to_vec()));
    }
}

#[test]
fn the_app_stays_trusted_after_its_executable_is_renamed_while_running() {
    let home = Home::new();
    let endpoint = home.endpoint();
    let (desk, events) = Desk::open(&endpoint, NEVER).unwrap();
    let moved = home.0.join("moved-fuyu.exe");
    endpoint.record_program(&moved).unwrap();
    let outcome = send(&endpoint, &request("ls", true));
    let waiting = card(&events);
    allow(&desk, &waiting).unwrap();
    assert_eq!(end(&outcome), Outcome::Answer(b"allow".to_vec()));
    let mut record: serde_json::Value =
        serde_json::from_str(&std::fs::read_to_string(home.0.join("relay.json")).unwrap()).unwrap();
    record["started"] = serde_json::Value::from(record["started"].as_u64().unwrap() + 1);
    std::fs::write(home.0.join("relay.json"), record.to_string()).unwrap();
    assert_eq!(end(&send(&endpoint, &request("ls", true))), Outcome::Stranger);
}

#[test]
fn only_so_many_questions_wait_at_once() {
    let home = Home::new();
    let endpoint = home.endpoint();
    let (desk, events) = Desk::open(&endpoint, NEVER).unwrap();
    let mut waiting: Vec<(Card, Receiver<Outcome>)> = (0..64)
        .map(|_| {
            let outcome = send(&endpoint, &request("ls", true));
            (card(&events), outcome)
        })
        .collect();
    let refused = request("ls", true);
    assert_eq!(end(&send(&endpoint, &refused)), Outcome::HandBack);
    let (first_card, first) = waiting.swap_remove(0);
    hand_back(&desk, &first_card);
    assert_eq!(end(&first), Outcome::HandBack);
    let next = once_there_is_room(&endpoint, &events, &refused.id);
    desk.hand_back_all(STUCK);
    for one in waiting.iter().map(|(_, one)| one).chain([&next]) {
        assert_eq!(end(one), Outcome::HandBack);
    }
}

fn once_there_is_room(
    endpoint: &Endpoint,
    events: &Receiver<Event>,
    refused: &str,
) -> Receiver<Outcome> {
    let begun = Instant::now();
    while begun.elapsed() < STUCK {
        let asked = request("ls", true);
        let outcome = send(endpoint, &asked);
        loop {
            match events.recv_timeout(Duration::from_millis(20)) {
                Ok(Event::Card(card)) => {
                    assert_ne!(card.request.id, refused);
                    assert_eq!(card.request.id, asked.id);
                    return outcome;
                }
                Ok(other) => panic!("expected a card, got {other:?}"),
                Err(_) if outcome.try_recv().is_ok() => break,
                Err(_) => assert!(begun.elapsed() < STUCK, "no answer and no card"),
            }
        }
    }
    panic!("no place became free");
}
