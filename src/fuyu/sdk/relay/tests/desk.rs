#![cfg(windows)]

use std::path::PathBuf;
use std::sync::mpsc::{Receiver, channel};
use std::thread;
use std::time::Duration;

use fuyu_relay::{
    Card, Client, Decision, Desk, Endpoint, Event, Outcome, Refusal, Request, VERSION, drain, new_id, store,
};

const SOON: Duration = Duration::from_secs(5);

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
    client.wait = Duration::from_secs(20);
    client.reconnect = Duration::from_secs(1);
    let request = request.clone();
    thread::spawn(move || done.send(client.send(&request)));
    outcome
}

fn card(events: &Receiver<Event>) -> Card {
    match events.recv_timeout(SOON).unwrap() {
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
    let (desk, events) = Desk::open(&endpoint, Duration::from_secs(120)).unwrap();
    let first = send(&endpoint, &request("rm -rf build", true));
    let first_card = card(&events);
    let second = send(&endpoint, &request("cargo test", true));
    let second_card = card(&events);
    allow(&desk, &second_card).unwrap();
    assert_eq!(second.recv_timeout(SOON).unwrap(), Outcome::Answer(b"allow".to_vec()));
    assert!(first.recv_timeout(Duration::from_millis(600)).is_err());
    desk.decide(&first_card.request.id, &first_card.digest, Decision::HandBack).unwrap();
    assert_eq!(first.recv_timeout(SOON).unwrap(), Outcome::HandBack);
}

#[test]
fn the_same_command_twice_is_two_cards() {
    let home = Home::new();
    let endpoint = home.endpoint();
    let (desk, events) = Desk::open(&endpoint, Duration::from_secs(120)).unwrap();
    let first = send(&endpoint, &request("git push", true));
    let first_card = card(&events);
    let second = send(&endpoint, &request("git push", true));
    let second_card = card(&events);
    assert_ne!(first_card.request.id, second_card.request.id);
    allow(&desk, &first_card).unwrap();
    assert_eq!(first.recv_timeout(SOON).unwrap(), Outcome::Answer(b"allow".to_vec()));
    assert!(second.recv_timeout(Duration::from_millis(600)).is_err());
    assert_eq!(allow(&desk, &first_card), Err(Refusal::Settled));
}

#[test]
fn an_answer_for_other_content_is_not_given() {
    let home = Home::new();
    let endpoint = home.endpoint();
    let (desk, events) = Desk::open(&endpoint, Duration::from_secs(120)).unwrap();
    let first = send(&endpoint, &request("ls", true));
    let first_card = card(&events);
    let second = send(&endpoint, &request("format c:", true));
    let second_card = card(&events);
    let mixed = desk.decide(&second_card.request.id, &first_card.digest, Decision::Answer(b"allow".to_vec()));
    assert_eq!(mixed, Err(Refusal::OtherContent));
    assert!(second.recv_timeout(Duration::from_millis(600)).is_err());
    assert!(first.try_recv().is_err());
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
        assert_eq!(outcome.recv_timeout(SOON).unwrap(), Outcome::HandBack);
        match events.recv_timeout(SOON).unwrap() {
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
    let (desk, events) = Desk::open(&endpoint, Duration::from_secs(120)).unwrap();
    let first = send(&endpoint, &request("ls", true));
    let waiting = card(&events);
    let second = send(&endpoint, &request("pwd", true));
    card(&events);
    desk.hand_back_all(SOON);
    assert_eq!(first.recv_timeout(Duration::from_secs(1)).unwrap(), Outcome::HandBack);
    assert_eq!(second.recv_timeout(Duration::from_secs(1)).unwrap(), Outcome::HandBack);
    assert_eq!(allow(&desk, &waiting), Err(Refusal::Settled));
    assert_eq!(send(&endpoint, &request("ls", true)).recv_timeout(SOON).unwrap(), Outcome::HandBack);
}

#[test]
fn a_report_reaches_the_app_without_waiting() {
    let home = Home::new();
    let endpoint = home.endpoint();
    let (_desk, events) = Desk::open(&endpoint, Duration::from_secs(120)).unwrap();
    let report = request("ls", false);
    let outcome = send(&endpoint, &report);
    match events.recv_timeout(SOON).unwrap() {
        Event::Note(note) => assert_eq!(*note, report),
        other => panic!("expected a note, got {other:?}"),
    }
    assert_eq!(outcome.recv_timeout(SOON).unwrap(), Outcome::HandBack);
}

#[test]
fn a_closed_app_means_no_waiting_and_reports_are_kept() {
    let home = Home::new();
    let endpoint = home.endpoint();
    assert_eq!(send(&endpoint, &request("ls", true)).recv_timeout(SOON).unwrap(), Outcome::NotListening);
    let report = request("ls", false);
    store(&home.0, &report).unwrap();
    assert_eq!(drain(&home.0), vec![report]);
    assert!(drain(&home.0).is_empty());
}

#[test]
fn another_program_holding_the_name_gets_nothing() {
    let home = Home::new();
    let endpoint = home.endpoint();
    let (_desk, events) = Desk::open(&endpoint, Duration::from_secs(120)).unwrap();
    assert!(Desk::open(&endpoint, Duration::from_secs(120)).is_err());
    endpoint.record_program(&std::env::temp_dir().join("not-fuyu.exe")).unwrap();
    assert_eq!(send(&endpoint, &request("ls", true)).recv_timeout(SOON).unwrap(), Outcome::Stranger);
    assert!(events.recv_timeout(Duration::from_millis(600)).is_err());
}

#[test]
fn only_so_many_questions_wait_at_once() {
    let home = Home::new();
    let endpoint = home.endpoint();
    let (desk, events) = Desk::open(&endpoint, Duration::from_secs(120)).unwrap();
    let mut waiting: Vec<_> = (0..64)
        .map(|_| {
            let asked = request("ls", true);
            (asked.id.clone(), send(&endpoint, &asked))
        })
        .collect();
    let cards: Vec<Card> = (0..64).map(|_| card(&events)).collect();
    assert_eq!(send(&endpoint, &request("ls", true)).recv_timeout(SOON).unwrap(), Outcome::HandBack);
    assert!(events.recv_timeout(Duration::from_millis(600)).is_err());
    desk.decide(&cards[0].request.id, &cards[0].digest, Decision::HandBack).unwrap();
    let at = waiting.iter().position(|(id, _)| *id == cards[0].request.id).unwrap();
    assert_eq!(waiting.swap_remove(at).1.recv_timeout(SOON).unwrap(), Outcome::HandBack);
    thread::sleep(Duration::from_millis(500));
    let next = send(&endpoint, &request("ls", true));
    card(&events);
    desk.hand_back_all(SOON);
    for one in waiting.into_iter().map(|(_, one)| one).chain([next]) {
        assert_eq!(one.recv_timeout(SOON).unwrap(), Outcome::HandBack);
    }
}
