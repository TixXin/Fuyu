use std::{
    net::Shutdown,
    sync::{
        atomic::{AtomicBool, Ordering},
        Arc, Mutex,
    },
    thread,
    time::{Duration, Instant},
};

use serde_json::{json, Value};

use super::{asked_for, Attendants, Audience};
use crate::agent_approval::{
    decision::{Agent, Decision, HookInput, Kind, AGENTS},
    grants::{ApprovalGrantLevel, GrantStore},
    queue::{CloseReason, Outcome, SubmittedBy},
    server::{new_shared_for, serve, ApprovalEvent, Shared},
    submit::verdict,
    tests::{hook_body, question_body, raw_request, send, TOKEN},
};

const LONG: Duration = Duration::from_secs(60);
const AT_ONCE: Duration = Duration::from_secs(10);

#[derive(Default)]
struct Room {
    island: AtomicBool,
    off: AtomicBool,
    phone: AtomicBool,
    phone_questions: AtomicBool,
}

impl Audience for Room {
    fn island_open(&self) -> bool {
        self.island.load(Ordering::SeqCst)
    }

    fn wanted(&self) -> bool {
        !self.off.load(Ordering::SeqCst)
    }

    fn others_can_answer(&self, kind: Kind) -> bool {
        match kind {
            Kind::Permission => self.phone.load(Ordering::SeqCst),
            Kind::Question => self.phone_questions.load(Ordering::SeqCst),
        }
    }
}

struct Desk {
    room: Arc<Room>,
    shared: Arc<Shared>,
    port: u16,
    events: Arc<Mutex<Vec<ApprovalEvent>>>,
}

impl Desk {
    fn new(island: bool, phone: bool) -> Self {
        Self::new_with(island, phone, false)
    }

    fn new_with(island: bool, phone: bool, phone_questions: bool) -> Self {
        let room = Arc::new(Room {
            island: island.into(),
            off: false.into(),
            phone: phone.into(),
            phone_questions: phone_questions.into(),
        });
        let events = Arc::new(Mutex::new(Vec::new()));
        let log = Arc::clone(&events);
        let shared = new_shared_for(Arc::clone(&room) as Arc<dyn Audience>, LONG, Arc::new(move |event| log.lock().unwrap().push(event)));
        shared.set_enabled(island);
        let port = serve(&shared, 0, true, TOKEN).unwrap().port();
        Self { room, shared, port, events }
    }

    fn ask(&self, path: &str, body: &str) -> thread::JoinHandle<(u16, String)> {
        let request = raw_request(self.port, path, TOKEN, "", body);
        let port = self.port;
        thread::spawn(move || send(port, &request))
    }

    fn close_reasons(&self) -> Vec<(u64, CloseReason)> {
        self.events
            .lock()
            .unwrap()
            .iter()
            .filter_map(|event| match event {
                ApprovalEvent::Closed { id, reason, .. } => Some((*id, *reason)),
                ApprovalEvent::Requested(_) => None,
            })
            .collect()
    }

    fn wait_for(&self, what: impl Fn(&Shared) -> bool) {
        let deadline = Instant::now() + AT_ONCE;
        while !what(&self.shared) {
            assert!(Instant::now() < deadline, "timed out waiting");
            thread::sleep(Duration::from_millis(10));
        }
    }
}

fn lets_it_run(reply: &str) -> bool {
    let text = serde_json::from_str::<Value>(reply).unwrap().to_string();
    ["\"allow\"", "\"once\"", "\"always\"", "allowed"].iter().any(|granted| text.contains(granted))
}

fn body_for(agent: Agent, session: &str) -> String {
    match agent {
        Agent::Opencode | Agent::Mimo | Agent::Pi => json!({ "id": "p1", "sessionID": session, "permission": "bash", "patterns": ["rm -rf build"] }).to_string(),
        _ => hook_body(session, "Bash"),
    }
}

#[test]
fn without_the_island_and_anyone_else_every_agent_gets_its_request_back_at_once() {
    let desk = Desk::new(false, false);
    let started = Instant::now();
    for agent in AGENTS.into_iter().filter(|agent| *agent != Agent::Cursor) {
        let (status, reply) = desk.ask(agent.path(), &body_for(agent, "s1")).join().unwrap();
        assert_eq!(status, 200, "{agent:?}");
        assert!(!lets_it_run(&reply), "{agent:?} -> {reply}");
    }
    let (status, reply) = desk.ask("/claude/ask-user-question", &question_body("s1")).join().unwrap();
    assert_eq!((status, reply.as_str()), (200, "{}"));
    assert!(started.elapsed() < LONG / 2);
    assert!(desk.events.lock().unwrap().is_empty());
    assert!(desk.shared.pending().is_empty());
}

#[test]
fn a_phone_that_can_answer_keeps_a_permission_waiting_but_not_a_question() {
    let desk = Desk::new(false, true);
    let waiting = desk.ask("/claude/permission-request", &hook_body("s1", "Bash"));
    desk.wait_for(|shared| shared.pending().len() == 1);
    assert_eq!(desk.ask("/claude/ask-user-question", &question_body("s2")).join().unwrap(), (200, "{}".to_string()));
    thread::sleep(Duration::from_millis(600));
    let id = desk.shared.pending()[0].id;
    let outcome = Outcome::plugin(Decision::Deny, None, "@fuyu/mobile-bridge".into(), "Phone".into());
    desk.shared.decide(id, outcome).unwrap();
    let (_, reply) = waiting.join().unwrap();
    assert!(reply.contains("\"deny\""), "{reply}");
    assert_eq!(desk.close_reasons(), vec![(id, CloseReason::Decided)]);
}

#[test]
fn closing_the_island_hands_back_the_whole_queue_and_keeps_what_was_already_decided() {
    let desk = Desk::new(true, false);
    let decided = desk.ask("/claude/permission-request", &hook_body("decided", "Bash"));
    desk.wait_for(|shared| shared.pending().len() == 1);
    let decided_id = desk.shared.pending()[0].id;
    let first = desk.ask("/claude/permission-request", &hook_body("s1", "Bash"));
    desk.wait_for(|shared| shared.pending().len() == 2);
    let behind = desk.ask("/claude/permission-request", &hook_body("s1", "Write"));
    let question = desk.ask("/claude/ask-user-question", &question_body("s2"));
    desk.wait_for(|shared| shared.pending().len() == 3);
    thread::sleep(Duration::from_millis(300));
    assert!(desk.close_reasons().is_empty(), "an open island keeps them all");

    desk.shared.decide(decided_id, Outcome::user(Decision::Deny, None, None)).unwrap();
    desk.room.island.store(false, Ordering::SeqCst);
    assert!(decided.join().unwrap().1.contains("\"deny\""));
    for handed_back in [first, behind, question] {
        assert_eq!(handed_back.join().unwrap(), (200, "{}".to_string()));
    }
    let reasons = desk.close_reasons();
    assert_eq!(reasons.len(), 4, "nothing is lost");
    for (id, reason) in reasons {
        assert_eq!(reason, if id == decided_id { CloseReason::Decided } else { CloseReason::HandedBack });
    }
    assert!(desk.shared.pending().is_empty());
}

#[test]
fn closing_the_island_leaves_permissions_to_the_phone_until_it_goes_away() {
    let desk = Desk::new(true, true);
    let permission = desk.ask("/claude/permission-request", &hook_body("s1", "Bash"));
    let question = desk.ask("/claude/ask-user-question", &question_body("s2"));
    desk.wait_for(|shared| shared.pending().len() == 2);
    desk.room.island.store(false, Ordering::SeqCst);
    assert_eq!(question.join().unwrap(), (200, "{}".to_string()));
    thread::sleep(Duration::from_millis(600));
    assert_eq!(desk.shared.pending().len(), 1);
    desk.room.phone.store(false, Ordering::SeqCst);
    assert_eq!(permission.join().unwrap(), (200, "{}".to_string()));
}

#[test]
fn an_answer_that_comes_after_the_hand_back_changes_nothing() {
    let desk = Desk::new(true, false);
    let input = HookInput::parse(hook_body("s1", "Bash").as_bytes()).unwrap();
    let request = desk.shared.offer(Agent::ClaudeCode, input).unwrap();
    desk.room.island.store(false, Ordering::SeqCst);
    let (outcome, reason) = desk.shared.wait_for(request.id);
    assert_eq!((outcome.map(|outcome| outcome.decision), reason), (Some(Decision::Terminal), CloseReason::HandedBack));
    assert!(desk.shared.decide(request.id, Outcome::user(Decision::Allow, None, None)).is_err());
}

#[test]
fn switching_approvals_off_or_pausing_while_the_island_is_closed_hands_back_too() {
    let desk = Desk::new(false, true);
    let waiting = desk.ask("/claude/permission-request", &hook_body("s1", "Bash"));
    desk.wait_for(|shared| shared.pending().len() == 1);
    desk.room.off.store(true, Ordering::SeqCst);
    assert_eq!(waiting.join().unwrap(), (200, "{}".to_string()));
    assert!(!desk.shared.is_enabled());
    assert_eq!(desk.ask("/claude/permission-request", &hook_body("s1", "Bash")).join().unwrap(), (200, "{}".to_string()));
}

#[test]
fn requests_from_outside_the_hooks_are_not_taken_or_come_back_as_ask() {
    let desk = Desk::new(false, false);
    let input = || HookInput::parse(hook_body("s1", "Bash").as_bytes()).unwrap();
    assert_eq!(desk.shared.offer(Agent::Opencode, input()), None);
    let by = SubmittedBy { plugin_id: "@fuyu/antigravity-approval".into(), display_name: "Antigravity".into() };
    let submitted = desk.shared.offer_from(Agent::Antigravity, input(), Some(by)).unwrap();
    let started = Instant::now();
    let (outcome, reason) = desk.shared.wait_for(submitted.id);
    assert!(started.elapsed() < AT_ONCE);
    assert_eq!(reason, CloseReason::HandedBack);
    assert_eq!(verdict(outcome.as_ref(), reason), ("ask", None));
}

#[test]
fn a_hook_that_hangs_up_is_still_noticed_while_the_phone_decides() {
    let desk = Desk::new(false, true);
    let mut stream = std::net::TcpStream::connect(("127.0.0.1", desk.port)).unwrap();
    std::io::Write::write_all(&mut stream, raw_request(desk.port, "/claude/permission-request", TOKEN, "", &hook_body("s1", "Bash")).as_bytes()).unwrap();
    desk.wait_for(|shared| shared.pending().len() == 1);
    stream.shutdown(Shutdown::Both).unwrap();
    desk.wait_for(|shared| shared.pending().is_empty());
    assert_eq!(desk.close_reasons()[0].1, CloseReason::Disconnected);
}

#[test]
fn only_a_plugin_that_says_so_and_may_allow_counts_as_someone_who_can_answer() {
    let path = std::env::temp_dir().join(format!("fuyu-approval-audience-{}.json", std::process::id()));
    let _ = std::fs::remove_file(&path);
    let mut grants = GrantStore::load(path.clone());
    let phone = "@fuyu/mobile-bridge";
    let mut attendants = Attendants::new();
    grants.set(phone, Some(ApprovalGrantLevel::AllowAndDeny), 1).unwrap();
    assert!(!attendants.can_answer(Kind::Permission, &grants), "a grant alone says nothing about a connected phone");

    assert!(attendants.report(7, 1, vec![phone.into()]));
    assert!(attendants.can_answer(Kind::Permission, &grants));
    assert!(attendants.can_answer(Kind::Question, &grants));
    grants.set(phone, Some(ApprovalGrantLevel::DenyOnly), 2).unwrap();
    assert!(!attendants.can_answer(Kind::Permission, &grants));
    assert!(!attendants.can_answer(Kind::Question, &grants));
    grants.set(phone, None, 3).unwrap();
    assert!(!attendants.can_answer(Kind::Permission, &grants));
    assert!(!attendants.can_answer(Kind::Question, &grants));
    grants.set(phone, Some(ApprovalGrantLevel::AllowSessionAndDeny), 4).unwrap();
    assert!(attendants.can_answer(Kind::Permission, &grants));
    assert!(attendants.can_answer(Kind::Question, &grants));
    grants.set(phone, Some(ApprovalGrantLevel::AllowAndDeny), 5).unwrap();

    assert!(!attendants.report(7, 3, Vec::new()));
    attendants.report(7, 2, vec![phone.into()]);
    assert!(!attendants.can_answer(Kind::Permission, &grants), "an overtaken report is ignored");
    attendants.report(7, 4, vec![phone.into()]);
    attendants.gone(6);
    assert!(attendants.can_answer(Kind::Permission, &grants));
    attendants.gone(7);
    assert!(!attendants.can_answer(Kind::Permission, &grants), "a stopped plugin host answers nothing");
    let _ = std::fs::remove_file(&path);
}

#[test]
fn approvals_are_only_taken_without_the_island_when_the_saved_setting_says_so() {
    assert!(asked_for(Some(r#"{"onIsland":true,"whenInFront":false}"#)));
    for saved in [None, Some(r#"{"onIsland":false}"#), Some("{}"), Some("not json"), Some(r#"{"onIsland":"yes"}"#)] {
        assert!(!asked_for(saved), "{saved:?}");
    }
}

fn custom_question_body(session: &str, questions: Value) -> String {
    json!({
        "session_id": session,
        "cwd": "C:\\work\\Fuyu",
        "hook_event_name": "PreToolUse",
        "tool_name": "AskUserQuestion",
        "tool_input": { "questions": questions },
    })
    .to_string()
}

#[test]
fn unnormalizable_questions_are_handed_back_at_once_when_only_the_phone_is_online() {
    let desk = Desk::new_with(false, true, true);
    let too_many_options: Vec<Value> = (0..33).map(|i| json!({ "label": format!("opt-{i}") })).collect();
    let cases = [
        ("too-many-options", custom_question_body("s-opt", json!([{ "question": "Pick one", "options": too_many_options }]))),
        (
            "duplicate-question",
            custom_question_body(
                "s-dup",
                json!([
                    { "question": "Same?", "options": [{ "label": "A" }] },
                    { "question": "Same?", "options": [{ "label": "B" }] }
                ]),
            ),
        ),
        (
            "too-long-question",
            custom_question_body("s-len", json!([{ "question": "x".repeat(4001), "options": [{ "label": "A" }] }])),
        ),
    ];
    for (name, body) in cases {
        let started = Instant::now();
        let handle = desk.ask("/claude/ask-user-question", &body);
        let deadline = Instant::now() + Duration::from_secs(3);
        while !handle.is_finished() && Instant::now() < deadline {
            thread::sleep(Duration::from_millis(20));
        }
        if !handle.is_finished() {
            desk.shared.shut_down();
            let _ = handle.join();
            panic!("{name} was queued instead of handed back immediately");
        }
        assert_eq!(handle.join().unwrap(), (200, "{}".to_string()), "{name}");
        assert!(started.elapsed() < Duration::from_secs(3), "{name}");
    }
    assert!(desk.events.lock().unwrap().is_empty());
    assert!(desk.shared.pending().is_empty());

    let normal = desk.ask("/claude/ask-user-question", &question_body("s-ok"));
    desk.wait_for(|shared| shared.pending().len() == 1);
    let id = desk.shared.pending()[0].id;
    let mut answers = std::collections::BTreeMap::new();
    answers.insert("Which color?".to_string(), "Blue".to_string());
    desk.shared.decide(id, Outcome::plugin_answered(answers, "@fuyu/mobile-bridge".into(), "Phone".into())).unwrap();
    let (status, reply) = normal.join().unwrap();
    assert_eq!(status, 200);
    assert!(reply.contains("Blue"), "{reply}");
}

#[test]
fn closing_the_island_hands_back_unnormalizable_questions_while_keeping_normalizable_ones_for_the_phone() {
    let desk = Desk::new_with(true, true, true);
    let unnormalizable = desk.ask(
        "/claude/ask-user-question",
        &custom_question_body("s-bad", json!([{ "question": "x".repeat(4001), "options": [{ "label": "A" }] }])),
    );
    let normal = desk.ask("/claude/ask-user-question", &question_body("s-good"));
    desk.wait_for(|shared| shared.pending().len() == 2);

    desk.room.island.store(false, Ordering::SeqCst);
    let deadline = Instant::now() + Duration::from_secs(3);
    while !unnormalizable.is_finished() && Instant::now() < deadline {
        thread::sleep(Duration::from_millis(20));
    }
    if !unnormalizable.is_finished() {
        desk.shared.shut_down();
        let _ = unnormalizable.join();
        let _ = normal.join();
        panic!("unnormalizable question was not handed back after closing the island");
    }
    assert_eq!(unnormalizable.join().unwrap(), (200, "{}".to_string()));
    thread::sleep(Duration::from_millis(400));
    assert_eq!(desk.shared.pending().len(), 1);
    assert_eq!(desk.shared.pending()[0].session_id, "s-good");
    desk.room.phone_questions.store(false, Ordering::SeqCst);
    assert_eq!(normal.join().unwrap(), (200, "{}".to_string()));
}
