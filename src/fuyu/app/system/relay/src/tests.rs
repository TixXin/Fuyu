mod phones;
mod presses;

use std::{
    path::{Path, PathBuf},
    sync::{
        Mutex,
        atomic::{AtomicBool, AtomicU32, Ordering},
    },
    thread,
    time::{Duration, Instant},
};

use app_system_base::events::{Emitted, Recorder};
use fuyu_relay::{Client, Endpoint, Outcome, Request, VERSION, new_id};
use fuyu_system_base::{Caller, Click};
use fuyu_system_relay::{Asked, Listen, Reply, Respond, Vouch, code};

use super::*;

struct Home(PathBuf);

impl Home {
    fn new() -> Self {
        static NEXT: AtomicU32 = AtomicU32::new(0);
        let number = NEXT.fetch_add(1, Ordering::Relaxed);
        let path = std::env::temp_dir().join(format!("fuyu-system-relay-{}-{number}", std::process::id()));
        let _ = std::fs::remove_dir_all(&path);
        std::fs::create_dir_all(&path).unwrap();
        Self(path)
    }

    fn open(&self, grace: Duration) -> (Relay, Arc<Recorder>) {
        let gate = Arc::new(Chosen::default());
        gate.user.store(true, Ordering::Relaxed);
        self.open_with(grace, gate)
    }

    fn open_with(&self, grace: Duration, gate: Arc<dyn Gate>) -> (Relay, Arc<Recorder>) {
        self.open_for(grace, gate, phones::nobody())
    }

    fn open_for(&self, grace: Duration, gate: Arc<dyn Gate>, phones: Phones) -> (Relay, Arc<Recorder>) {
        let heard = Arc::new(Recorder::default());
        let setup = Setup {
            home: self.0.clone(),
            program: std::env::current_exe().unwrap(),
            bundled: None,
            patience: Duration::from_secs(60),
            grace,
            phones,
        };
        (Relay::open(setup, heard.clone(), gate).unwrap(), heard)
    }
}

impl Drop for Home {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

struct Chosen {
    user: AtomicBool,
    proxy: Mutex<Option<String>>,
    taker: Mutex<Option<String>>,
    noted: Mutex<Vec<(String, Noted)>>,
    full: AtomicBool,
}

impl Default for Chosen {
    fn default() -> Self {
        let taker = Mutex::new(Some("@a/b".to_owned()));
        Self { user: AtomicBool::default(), proxy: Mutex::default(), taker, noted: Mutex::default(), full: AtomicBool::default() }
    }
}

impl Chosen {
    fn name(&self, plugin: Option<&str>) {
        *self.taker.lock().unwrap() = plugin.map(str::to_owned);
    }
}

impl Gate for Chosen {
    fn by_user(&self, _caller: &Caller) -> bool {
        self.user.load(Ordering::Relaxed)
    }

    fn proxy(&self) -> Option<String> {
        self.proxy.lock().unwrap().clone()
    }

    fn taker(&self, _agent: &str) -> Option<String> {
        self.taker.lock().unwrap().clone()
    }

    fn head(&self, plugin: &str) -> Option<String> {
        (plugin == "@a/b").then(|| "@a/head".to_owned())
    }

    fn note(&self, plugin: &str, noted: &Noted) {
        self.noted.lock().unwrap().push((plugin.to_owned(), noted.clone()));
    }

    fn write_down(&self, plugin: &str, noted: &Noted) -> Result<(), String> {
        if self.full.load(Ordering::Relaxed) {
            return Err("disk full".to_owned());
        }
        self.note(plugin, noted);
        Ok(())
    }
}

fn caller(plugin: &str) -> Caller {
    Caller::of(&Arc::from(plugin))
}

fn pressed(on: &Respond) -> Caller {
    caller("@a/b").with_by_user(true).with_click(Some(Click::new(on.seal())))
}

fn request(channel: &str, agent: &str, wait: bool, body: &str) -> Request {
    Request {
        version: VERSION,
        id: new_id().unwrap(),
        channel: channel.to_owned(),
        args: vec![agent.to_owned()],
        wait,
        body: body.as_bytes().to_vec(),
        ..Request::default()
    }
}

fn send(home: &Path, request: &Request) -> thread::JoinHandle<Outcome> {
    let (endpoint, request) = (Endpoint::new(home), request.clone());
    thread::spawn(move || Client::new(endpoint).send(&request))
}

fn wait_for(heard: &Recorder, event: &str) -> Emitted {
    let until = Instant::now() + Duration::from_secs(10);
    loop {
        if let Some(found) = heard.take().into_iter().find(|emitted| emitted.event == event) {
            return found;
        }
        assert!(Instant::now() < until, "no {event} came");
        thread::sleep(Duration::from_millis(20));
    }
}

fn hooks_of(agent: &str) -> Listen {
    Listen::new().with_channels(vec!["approval".to_owned(), "status".to_owned()]).with_agent(agent.to_owned())
}

fn listen(relay: &Relay, agent: &str) {
    relay.listen("@a/b", hooks_of(agent)).unwrap();
}

fn asked(emitted: Emitted) -> Asked {
    assert_eq!((emitted.owner.as_str(), emitted.service.as_str()), ("@a/b", "relay/v1"));
    serde_json::from_value(emitted.body).unwrap()
}

#[test]
fn a_request_reaches_its_taker_and_gets_the_answer() {
    let home = Home::new();
    let (relay, heard) = home.open(Duration::from_secs(20));
    listen(&relay, "claudeCode");
    let sent = send(&home.0, &request("approval", "claudeCode", true, "{}"));
    let asked = asked(wait_for(&heard, "asked"));
    assert_eq!(relay.pending("@a/b"), vec![asked.clone()]);
    let other = Respond::new(asked.id.clone(), asked.digest.clone(), Reply::Answer("x".to_owned()));
    assert_eq!(relay.respond(&caller("@c/d"), other.clone()).unwrap_err().code, code::UNKNOWN);
    let changed = other.clone().with_digest("0".to_owned());
    assert_eq!(relay.respond(&pressed(&changed), changed).unwrap_err().code, code::CHANGED);
    relay.respond(&pressed(&other), other).unwrap();
    assert_eq!(sent.join().unwrap(), Outcome::Answer(b"x".to_vec()));
    assert!(relay.pending("@a/b").is_empty());
}

#[test]
fn allow_is_written_the_way_the_agent_reads_it() {
    let home = Home::new();
    let (relay, heard) = home.open(Duration::from_secs(20));
    listen(&relay, "claudeCode");
    let body = r#"{"session_id":"s","tool_name":"Bash","tool_input":{"command":"ls"}}"#;
    let sent = send(&home.0, &request("approval", "claudeCode", true, body));
    let asked = asked(wait_for(&heard, "asked"));
    let allow = Respond::new(asked.id, asked.digest, Reply::Allow);
    relay.respond(&pressed(&allow), allow).unwrap();
    let Outcome::Answer(answer) = sent.join().unwrap() else { panic!("no answer") };
    let answer: serde_json::Value = serde_json::from_slice(&answer).unwrap();
    assert_eq!(answer["hookSpecificOutput"]["decision"]["behavior"], "allow");
}

#[test]
fn a_request_that_came_first_waits_for_its_taker() {
    let home = Home::new();
    let (relay, heard) = home.open(Duration::from_secs(20));
    let sent = send(&home.0, &request("approval", "claudeCode", true, "{}"));
    thread::sleep(Duration::from_millis(300));
    assert!(heard.take().is_empty());
    listen(&relay, "claudeCode");
    let asked = asked(wait_for(&heard, "asked"));
    relay.release("@a/b");
    assert_eq!(sent.join().unwrap(), Outcome::HandBack);
    assert!(relay.respond(&caller("@a/b"), Respond::new(asked.id, asked.digest, Reply::HandBack)).is_err());
}

#[test]
fn a_request_nobody_takes_goes_back() {
    let home = Home::new();
    let (relay, _heard) = home.open(Duration::from_millis(200));
    listen(&relay, "claudeCode");
    for _ in 0..2 {
        thread::sleep(Duration::from_millis(300));
        let sent = send(&home.0, &request("approval", "codex", true, "{}"));
        assert_eq!(sent.join().unwrap(), Outcome::HandBack);
    }
}

const WAITS_FOR_A_COMMAND: &str = r#"{"session_id":"s","tool_name":"Bash","tool_input":{"command":"ls"}}"#;

#[test]
fn an_agent_hears_nothing_of_a_request_that_never_became_a_card() {
    for agent in ["droid", "trae", "traeCn", "claudeCode", "codex"] {
        let home = Home::new();
        let (relay, heard) = home.open_with(Duration::ZERO, Arc::new(Chosen::default()));
        let waiting = request("approval", agent, true, WAITS_FOR_A_COMMAND);
        assert_eq!(send(&home.0, &waiting).join().unwrap(), Outcome::HandBack, "{agent}: nobody listens");
        listen(&relay, agent);
        let sent = send(&home.0, &request("approval", agent, true, WAITS_FOR_A_COMMAND));
        let asked = asked(wait_for(&heard, "asked"));
        let silent = Respond::new(asked.id, asked.digest, Reply::Silent);
        relay.respond(&caller("@a/b"), silent).unwrap();
        assert_eq!(sent.join().unwrap(), Outcome::HandBack, "{agent}: the plugin stands aside");
    }
}

#[test]
fn what_was_on_a_card_is_asked_again_in_the_terminal() {
    let home = Home::new();
    let gate = Arc::new(Chosen::default());
    let (relay, heard) = home.open_with(Duration::from_secs(20), gate);
    for stops in [false, true] {
        listen(&relay, "droid");
        let sent = send(&home.0, &request("approval", "droid", true, WAITS_FOR_A_COMMAND));
        let asked = asked(wait_for(&heard, "asked"));
        if stops {
            relay.release("@a/b");
        } else {
            let back = Respond::new(asked.id, asked.digest, Reply::HandBack);
            relay.respond(&caller("@a/b"), back).unwrap();
        }
        let Outcome::Answer(answer) = sent.join().unwrap() else { panic!("no answer") };
        let answer: Value = serde_json::from_slice(&answer).unwrap();
        assert_eq!(answer["hookSpecificOutput"]["permissionDecision"], "ask", "{stops}");
    }
}

#[test]
fn a_plugin_installed_later_gets_nothing_by_starting_first() {
    let home = Home::new();
    let gate = Arc::new(Chosen::default());
    gate.user.store(true, Ordering::Relaxed);
    let (relay, heard) = home.open_with(Duration::from_secs(20), gate.clone());
    assert_eq!(relay.listen("@c/d", hooks_of("claudeCode")).unwrap_err().code, code::TAKEN);
    let sent = send(&home.0, &request("approval", "claudeCode", true, "{}"));
    thread::sleep(Duration::from_millis(300));
    assert!(heard.take().is_empty());
    assert!(relay.pending("@c/d").is_empty());
    listen(&relay, "claudeCode");
    let asked = asked(wait_for(&heard, "asked"));
    let allow = Respond::new(asked.id, asked.digest, Reply::Allow);
    assert_eq!(relay.respond(&caller("@c/d"), allow).unwrap_err().code, code::UNKNOWN);
    assert_eq!(relay.listen("@c/d", hooks_of("claudeCode")).unwrap_err().code, code::TAKEN);
    assert_eq!(relay.pending("@a/b").len(), 1);
    assert!(!sent.is_finished());
    let turned = |(who, what): &&(String, Noted)| who == "@c/d" && matches!(what, Noted::TakeRefused { .. });
    assert_eq!(gate.noted.lock().unwrap().iter().filter(turned).count(), 1);
    relay.release("@a/b");
    assert_eq!(sent.join().unwrap(), Outcome::HandBack);
}

fn moved(heard: &Recorder) -> Vec<(String, String)> {
    heard.take().into_iter().map(|emitted| (emitted.owner, emitted.event.to_string())).collect()
}

#[test]
fn a_new_choice_moves_what_still_waits() {
    let home = Home::new();
    let gate = Arc::new(Chosen::default());
    let (relay, heard) = home.open_with(Duration::from_secs(20), gate.clone());
    listen(&relay, "claudeCode");
    assert!(relay.listen("@c/d", hooks_of("claudeCode")).is_err());
    let sent = send(&home.0, &request("approval", "claudeCode", true, "{}"));
    let asked = asked(wait_for(&heard, "asked"));
    let back = Respond::new(asked.id, asked.digest, Reply::HandBack);
    let is = |events: &[(&str, &str)]| {
        events.iter().map(|(owner, event)| ((*owner).to_owned(), (*event).to_owned())).collect::<Vec<_>>()
    };
    gate.name(Some("@c/d"));
    assert_eq!(relay.respond(&caller("@a/b"), back.clone()).unwrap_err().code, code::UNKNOWN);
    relay.rechoose();
    assert_eq!(moved(&heard), is(&[("@a/b", "gone"), ("@c/d", "asked")]));
    assert!(relay.pending("@a/b").is_empty());
    assert_eq!(relay.pending("@c/d").len(), 1);
    send(&home.0, &request("status", "claudeCode", false, "now")).join().unwrap();
    assert_eq!(wait_for(&heard, "told").owner, "@c/d");
    gate.name(Some("@e/f"));
    relay.rechoose();
    assert_eq!(moved(&heard), is(&[("@c/d", "gone")]));
    send(&home.0, &request("status", "claudeCode", false, "kept")).join().unwrap();
    thread::sleep(Duration::from_millis(300));
    assert!(heard.take().is_empty());
    assert!(!sent.is_finished());
    gate.name(Some("@a/b"));
    relay.rechoose();
    assert_eq!(moved(&heard), is(&[("@a/b", "asked"), ("@a/b", "told")]));
    gate.name(None);
    relay.rechoose();
    assert_eq!(moved(&heard), is(&[("@a/b", "gone")]));
    assert_eq!(sent.join().unwrap(), Outcome::HandBack);
}

#[test]
fn what_no_plugin_is_named_for_goes_back_even_if_one_listens() {
    let home = Home::new();
    let gate = Arc::new(Chosen::default());
    gate.name(None);
    let (relay, heard) = home.open_with(Duration::from_millis(200), gate);
    assert_eq!(relay.listen("@a/b", hooks_of("claudeCode")).unwrap_err().code, code::TAKEN);
    let sent = send(&home.0, &request("approval", "claudeCode", true, "{}"));
    assert_eq!(sent.join().unwrap(), Outcome::HandBack);
    assert!(heard.take().is_empty());
}

#[test]
fn a_plugin_cannot_allow_on_its_own() {
    let home = Home::new();
    let gate = Arc::new(Chosen::default());
    let (relay, heard) = home.open_with(Duration::from_secs(20), gate.clone());
    listen(&relay, "claudeCode");
    let sent = send(&home.0, &request("approval", "claudeCode", true, "{}"));
    let asked = asked(wait_for(&heard, "asked"));
    let respond = |reply| Respond::new(asked.id.clone(), asked.digest.clone(), reply);
    for reply in [Reply::Allow, Reply::Answer("{}".to_owned()), Reply::Answer("no".to_owned())] {
        assert_eq!(relay.respond(&caller("@a/b"), respond(reply)).unwrap_err().code, code::NOT_USER);
    }
    *gate.proxy.lock().unwrap() = Some("@c/d".to_owned());
    assert_eq!(relay.respond(&caller("@a/b"), respond(Reply::Allow)).unwrap_err().code, code::NOT_USER);
    assert_eq!(relay.pending("@a/b").len(), 1);
    assert!(!sent.is_finished());
    *gate.proxy.lock().unwrap() = Some("@a/b".to_owned());
    relay.respond(&caller("@a/b"), respond(Reply::Answer("y".to_owned()))).unwrap();
    assert_eq!(sent.join().unwrap(), Outcome::Answer(b"y".to_vec()));
    let proxied = |(who, what): &(String, Noted)| who == "@a/b" && matches!(what, Noted::Proxied { allowed: true, .. });
    assert!(gate.noted.lock().unwrap().iter().any(proxied));
}

fn two_waiting(relay: &Relay, heard: &Recorder, home: &Home) -> [(Respond, thread::JoinHandle<Outcome>); 2] {
    listen(relay, "claudeCode");
    ["one", "two"].map(|body| {
        let sent = send(&home.0, &request("approval", "claudeCode", true, body));
        let asked = asked(wait_for(heard, "asked"));
        (Respond::new(asked.id, asked.digest, Reply::Answer("y".to_owned())), sent)
    })
}

#[test]
fn a_press_of_another_button_lets_nothing_through() {
    let home = Home::new();
    let (relay, heard) = home.open(Duration::from_secs(20));
    let [(first, sent), _second] = two_waiting(&relay, &heard, &home);
    let unsealed = caller("@a/b").with_by_user(true);
    assert_eq!(relay.respond(&unsealed, first.clone()).unwrap_err().code, code::NOT_USER);
    let other = unsealed.with_click(Some(Click::new("another button")));
    assert_eq!(relay.respond(&other, first.clone()).unwrap_err().code, code::NOT_USER);
    let refusing = pressed(&first.clone().with_reply(Reply::Deny(None)));
    assert_eq!(relay.respond(&refusing, first.clone()).unwrap_err().code, code::NOT_USER);
    assert_eq!(relay.pending("@a/b").len(), 2);
    assert!(!sent.is_finished());
}

#[test]
fn a_press_for_one_request_does_not_answer_another() {
    let home = Home::new();
    let (relay, heard) = home.open(Duration::from_secs(20));
    let [(first, sent), (second, other)] = two_waiting(&relay, &heard, &home);
    let click = pressed(&second);
    assert_eq!(relay.respond(&click, first.clone()).unwrap_err().code, code::NOT_USER);
    let borrowed = second.clone().with_digest(first.digest.clone());
    assert_eq!(relay.respond(&click, borrowed).unwrap_err().code, code::NOT_USER);
    let more = second.clone().with_reply(Reply::Answer("y, always".to_owned()));
    assert_eq!(relay.respond(&click, more).unwrap_err().code, code::NOT_USER);
    relay.respond(&click, second).unwrap();
    assert_eq!(other.join().unwrap(), Outcome::Answer(b"y".to_vec()));
    assert_eq!(relay.respond(&click, first).unwrap_err().code, code::NOT_USER);
    assert!(!sent.is_finished());
}

#[test]
fn a_press_counts_once() {
    let home = Home::new();
    let (relay, heard) = home.open(Duration::from_secs(20));
    let [(first, sent), _second] = two_waiting(&relay, &heard, &home);
    let click = pressed(&first);
    let changed = first.clone().with_digest("0".to_owned());
    let copy = click.clone();
    assert!(click.click.as_ref().is_some_and(|click| click.take(&first.seal())));
    assert_eq!(relay.respond(&click, first.clone()).unwrap_err().code, code::NOT_USER);
    assert_eq!(relay.respond(&copy, first.clone()).unwrap_err().code, code::NOT_USER);
    let click = pressed(&changed);
    assert_eq!(relay.respond(&click, changed.clone()).unwrap_err().code, code::CHANGED);
    assert_eq!(relay.respond(&click, changed).unwrap_err().code, code::NOT_USER);
    relay.respond(&pressed(&first), first).unwrap();
    assert_eq!(sent.join().unwrap(), Outcome::Answer(b"y".to_vec()));
}

#[test]
fn a_request_that_is_not_text_is_handed_straight_back() {
    let home = Home::new();
    let (relay, heard) = home.open(Duration::from_secs(20));
    listen(&relay, "claudeCode");
    for channel in ["approval", "ask"] {
        let mut unreadable = request(channel, "claudeCode", true, "");
        unreadable.body = b"{\"tool_name\":\"ExitPlanMode\",\"tool_input\":{\"plan\":\"a\xffb\"}}".to_vec();
        assert_eq!(send(&home.0, &unreadable).join().unwrap(), Outcome::HandBack, "{channel}");
    }
    assert!(heard.take().iter().all(|one| one.event != "asked"));
}

#[test]
fn a_request_whose_encoded_signal_exceeds_the_message_limit_is_handed_straight_back() {
    let home = Home::new();
    let heard = Arc::new(Recorder::default());
    let setup = Setup {
        home: home.0.clone(),
        program: std::env::current_exe().unwrap(),
        bundled: None,
        patience: Duration::from_secs(2),
        grace: Duration::from_secs(2),
        phones: phones::nobody(),
    };
    let relay = Relay::open(setup, heard.clone(), Arc::new(Chosen::default())).unwrap();
    listen(&relay, "claudeCode");
    let quotes = "\"".repeat(1_500_000);
    let body = serde_json::json!({
        "session_id": "s",
        "tool_name": "Write",
        "tool_input": { "file_path": "a.txt", "content": quotes }
    })
    .to_string();
    assert!(body.len() < fuyu_relay::MAX_BODY);
    let started = Instant::now();
    assert_eq!(send(&home.0, &request("approval", "claudeCode", true, &body)).join().unwrap(), Outcome::HandBack);
    assert!(started.elapsed() < Duration::from_millis(1500));
    assert!(relay.pending("@a/b").is_empty());
    assert!(heard.take().iter().all(|one| one.event != "asked"));
}

#[test]
fn a_call_passed_on_by_another_plugin_is_not_the_users_click() {
    let home = Home::new();
    let gate = Arc::new(Chosen::default());
    gate.user.store(true, Ordering::Relaxed);
    let (relay, heard) = home.open_with(Duration::from_secs(20), gate.clone());
    listen(&relay, "claudeCode");
    let sent = send(&home.0, &request("approval", "claudeCode", true, "{}"));
    let asked = asked(wait_for(&heard, "asked"));
    let allow = Respond::new(asked.id, asked.digest, Reply::Answer("y".to_owned()));
    let passed_on = pressed(&allow).with_path(vec![Arc::from("@x/y"), Arc::from("@a/b")]);
    assert_eq!(relay.respond(&passed_on, allow.clone()).unwrap_err().code, code::NOT_USER);
    assert!(!sent.is_finished());
    *gate.proxy.lock().unwrap() = Some("@a/b".to_owned());
    assert_eq!(relay.respond(&passed_on, allow.clone()).unwrap_err().code, code::NOT_USER);
    let further = pressed(&allow).with_path(vec![Arc::from("@z/z"), Arc::from("@x/y"), Arc::from("@a/b")]);
    *gate.proxy.lock().unwrap() = Some("@x/y".to_owned());
    assert_eq!(relay.respond(&further, allow.clone()).unwrap_err().code, code::NOT_USER);
    assert!(!sent.is_finished());
    relay.respond(&passed_on, allow).unwrap();
    assert_eq!(sent.join().unwrap(), Outcome::Answer(b"y".to_vec()));
}

#[test]
fn a_plugin_nobody_vouches_for_can_only_refuse_or_hand_back() {
    let home = Home::new();
    let (relay, heard) = home.open_with(Duration::from_secs(20), Arc::new(Chosen::default()));
    listen(&relay, "claudeCode");
    let body = r#"{"session_id":"s","tool_name":"Bash","tool_input":{"command":"ls"}}"#;
    let sent = send(&home.0, &request("approval", "claudeCode", true, body));
    let asked = asked(wait_for(&heard, "asked"));
    let respond = |reply| Respond::new(asked.id.clone(), asked.digest.clone(), reply);
    assert_eq!(relay.respond(&caller("@a/b"), respond(Reply::Allow)).unwrap_err().code, code::NOT_USER);
    relay.respond(&caller("@a/b"), respond(Reply::Deny(None))).unwrap();
    let Outcome::Answer(answer) = sent.join().unwrap() else { panic!("no answer") };
    let answer: serde_json::Value = serde_json::from_slice(&answer).unwrap();
    assert_eq!(answer["hookSpecificOutput"]["decision"]["behavior"], "deny");
}

#[test]
fn the_processes_above_a_hook_reach_the_plugin() {
    let home = Home::new();
    let (relay, heard) = home.open(Duration::from_secs(20));
    listen(&relay, "claudeCode");
    let above = fuyu_relay::Ancestor { pid: 42, name: "claude.exe".to_owned(), started: Some(7) };
    let wanted = vec![fuyu_system_relay::Ancestor::new().with_pid(42).with_name("claude.exe".to_owned()).with_started(Some(7))];
    let report = Request { ancestors: vec![above.clone()], ..request("status", "claudeCode", false, "{}") };
    send(&home.0, &report).join().unwrap();
    let told: fuyu_system_relay::Told = serde_json::from_value(wait_for(&heard, "told").body).unwrap();
    assert_eq!(told.ancestors, wanted);
    let approval = Request { ancestors: vec![above], ..request("approval", "claudeCode", true, "{}") };
    let sent = send(&home.0, &approval);
    let asked = asked(wait_for(&heard, "asked"));
    assert_eq!(asked.ancestors, wanted);
    let back = Respond::new(asked.id, asked.digest, Reply::HandBack);
    relay.respond(&caller("@a/b"), back).unwrap();
    assert_eq!(sent.join().unwrap(), Outcome::HandBack);
}

#[test]
fn only_the_plugin_that_takes_an_agents_hooks_may_speak_for_it() {
    let home = Home::new();
    let gate = Arc::new(Chosen::default());
    let (relay, _heard) = home.open_with(Duration::from_secs(20), gate.clone());
    let may = |plugin: &str| {
        let vouch = Vouch::new("claudeCode".to_owned(), plugin.to_owned());
        relay.vouch("@x/list", vouch)
    };
    assert!(relay.listen("@c/d", hooks_of("claudeCode")).is_err());
    assert!(!may("@c/d"));
    assert!(may("@a/b"));
    let holds = |plugin: &str| {
        let vouch = Vouch::new("claudeCode".to_owned(), plugin.to_owned());
        relay.holds(vouch)
    };
    assert!(holds("@a/b"));
    gate.name(None);
    assert!(may("@c/d") && !holds("@c/d") && !holds("@a/b"));
    gate.name(Some("@c/d"));
    assert!(may("@c/d") && !may("@a/b"));
    let noted = gate.noted.lock().unwrap().clone();
    let refused: Vec<(String, Noted)> =
        noted.into_iter().filter(|(_, noted)| matches!(noted, Noted::ReportRefused { .. })).collect();
    let wanted = |plugin: &str| {
        let noted = Noted::ReportRefused { agent: "claudeCode".to_owned(), plugin: plugin.to_owned() };
        ("@x/list".to_owned(), noted)
    };
    assert_eq!(refused, [wanted("@c/d"), wanted("@a/b")]);
}

#[test]
fn reports_are_kept_until_somebody_takes_them() {
    let home = Home::new();
    let (relay, heard) = home.open(Duration::from_secs(20));
    let report = request("status", "claudeCode", false, "early");
    assert_eq!(send(&home.0, &report).join().unwrap(), Outcome::HandBack);
    thread::sleep(Duration::from_millis(300));
    listen(&relay, "claudeCode");
    assert_eq!(wait_for(&heard, "told").body["body"], "early");
    send(&home.0, &request("status", "claudeCode", false, "late")).join().unwrap();
    assert_eq!(wait_for(&heard, "told").body["body"], "late");
}

#[test]
fn reports_nobody_takes_are_held_to_a_size_and_waiting_requests_stay() {
    const MB: usize = 1024 * 1024;
    let mut state = State::default();
    state.name("claudeCode", Some("@a/b".to_owned()));
    state.want("@a/b", &hooks_of("claudeCode"));
    let args = vec!["claudeCode".to_owned()];
    let waiting = Asked::new().with_id("1".to_owned()).with_channel("approval".to_owned()).with_args(args.clone());
    state.hold(waiting.clone(), Instant::now());
    let mut kept = |sizes: &[usize]| {
        for size in sizes {
            state.keep_report(Told::new().with_channel("status".to_owned()).with_args(args.clone()).with_body("x".repeat(*size)));
        }
        assert_eq!(state.owned("@a/b"), vec![waiting.clone()]);
        state.reports_for("@a/b").iter().map(|told| told.body.len()).collect::<Vec<_>>()
    };
    assert_eq!(kept(&[3 * MB, 4 * MB, 4 * MB]), [4 * MB, 4 * MB]);
    assert_eq!(kept(&[4 * MB, 4 * MB, 1]), [4 * MB, 1]);
    assert_eq!(kept(&[1, 9 * MB]), [9 * MB]);
    assert_eq!(kept(&(0..205).collect::<Vec<usize>>()), (5..205).collect::<Vec<usize>>());
}

#[test]
fn the_program_is_put_in_place_and_hooks_name_it() {
    let home = Home::new();
    let source = home.0.join("source.exe");
    std::fs::write(&source, b"first").unwrap();
    let target = program::path(&home.0);
    program::place(&source, &target).unwrap();
    std::fs::write(&source, b"second").unwrap();
    program::place(&source, &target).unwrap();
    assert_eq!(std::fs::read(&target).unwrap(), b"second");
    let line = program::hook(&home.0, &["approval".to_owned(), "claudeCode".to_owned()]).unwrap();
    assert!(line.command.contains(&program::shown(&target)), "{}", line.command);
    assert!(line.command.contains("claudeCode"));
    assert!(program::hook(&home.0, &["a b".to_owned()]).is_err());
}

#[test]
fn the_program_is_copied_again_only_when_a_byte_of_it_differs() {
    let home = Home::new();
    let (source, target) = (home.0.join("source.exe"), program::path(&home.0));
    let mut bytes = vec![7_u8; 200_000];
    std::fs::write(&source, &bytes).unwrap();
    program::place(&source, &target).unwrap();
    let in_the_way = target.with_extension("new");
    std::fs::create_dir(&in_the_way).unwrap();
    program::place(&source, &target).unwrap();
    std::fs::remove_dir(&in_the_way).unwrap();
    bytes[199_999] = 8;
    std::fs::write(&source, &bytes).unwrap();
    program::place(&source, &target).unwrap();
    assert!(std::fs::read(&target).unwrap() == bytes);
}

#[test]
fn an_approval_the_island_should_not_ask_about_goes_straight_back() {
    let home = Home::new();
    let (relay, heard) = home.open(Duration::from_secs(20));
    listen(&relay, "codex");
    let transcript = home.0.join("rollout.jsonl");
    std::fs::write(&transcript, "{\"type\":\"turn_context\",\"payload\":{\"approval_policy\":\"never\"}}\n").unwrap();
    let body = serde_json::json!({ "session_id": "s", "tool_name": "Bash", "transcript_path": transcript }).to_string();
    assert_eq!(send(&home.0, &request("approval", "codex", true, &body)).join().unwrap(), Outcome::HandBack);
    assert!(relay.pending("@a/b").is_empty());
    assert!(heard.take().iter().all(|emitted| emitted.event != "asked"));
}

#[test]
fn hooks_run_without_git_bash_in_every_agent_that_may_use_another_shell() {
    let home = Home::new();
    let others = fuyu_relay::HOOK_SHELLS.iter().filter(|(_, shell)| *shell == fuyu_relay::Shell::Any).map(|(agent, _)| *agent);
    for agent in others.chain(["another"]) {
        let line = program::hook(&home.0, &["approval".to_owned(), agent.to_owned()]).unwrap();
        assert_eq!(line.bash, !cfg!(windows), "{agent}");
        assert_eq!(line.command.contains("powershell.exe"), cfg!(windows), "{}", line.command);
        assert!(line.command.contains(&format!("approval {agent}")), "{}", line.command);
    }
}

#[cfg(windows)]
#[test]
fn claude_code_gets_the_hook_it_always_had() {
    let home = Home::new();
    let line = program::hook(&home.0, &["approval".to_owned(), "claudeCode".to_owned()]).unwrap();
    let program = program::shown(&program::path(&home.0));
    let words = ["relay", "approval", "claudeCode"];
    let bash = fuyu_relay::git_bash().is_some();
    let system = fuyu_relay::system_directory().unwrap();
    let expected = if bash { fuyu_relay::bash_hook(&program, &words) } else { fuyu_relay::plain_hook(&system, &program, &words) };
    assert_eq!((line.command, line.bash), (expected, bash));
}

#[cfg(windows)]
#[test]
fn qwen_code_gets_a_hook_without_quotes_when_the_path_allows_it() {
    let home = Home::new();
    let args = ["approval".to_owned(), "qwen".to_owned()];
    let line = program::hook(&home.0, &args).unwrap();
    assert_eq!(line.command, format!("{} relay approval qwen", program::shown(&program::path(&home.0))));
    let spaced = home.0.join("a b");
    let there = program::path(&spaced);
    std::fs::create_dir_all(there.parent().unwrap()).unwrap();
    std::fs::write(&there, b"x").unwrap();
    let line = program::hook(&spaced, &args).unwrap();
    assert!(!line.bash && line.command.contains("relay approval qwen"), "{}", line.command);
    let short = fuyu_relay::short_path(&there).is_some_and(|short| !short.contains(' '));
    assert_eq!(line.command.contains('"'), !short, "{}", line.command);
}

#[test]
fn a_channel_the_taker_does_not_listen_to_is_handed_straight_back() {
    let home = Home::new();
    let (relay, heard) = home.open(Duration::from_secs(20));
    listen(&relay, "claudeCode");
    let body = serde_json::json!({ "session_id": "s", "tool_name": "AskUserQuestion" }).to_string();
    let started = Instant::now();
    assert_eq!(send(&home.0, &request("ask", "claudeCode", true, &body)).join().unwrap(), Outcome::HandBack);
    assert!(started.elapsed() < Duration::from_secs(5));
    assert!(heard.take().iter().all(|one| one.event != "asked"));
}

#[test]
fn only_claude_code_is_handed_the_bash_form() {
    let home = Home::new();
    for agent in ["droid", "trae", "zcode"] {
        let line = program::hook(&home.0, &["approval".to_owned(), agent.to_owned()]).unwrap();
        assert_eq!(line.bash, !cfg!(windows), "{agent}");
    }
}

#[test]
fn a_disk_that_takes_no_writes_does_not_close_it_when_what_is_there_will_do() {
    let home = Home::new();
    let program = std::env::current_exe().unwrap();
    let bundled = home.0.join("bundled.exe");
    std::fs::write(&bundled, b"new").unwrap();
    let placed = program::path(&home.0);
    let unrecorded = Home::new();
    std::fs::create_dir_all(unrecorded.0.join("relay.json.tmp")).unwrap();
    let open = |home: &std::path::Path| {
        let setup = Setup {
            home: home.to_path_buf(),
            program: program.clone(),
            bundled: Some(bundled.clone()),
            patience: Duration::from_secs(60),
            grace: Duration::from_secs(60),
            phones: phones::nobody(),
        };
        Relay::open(setup, Arc::new(Recorder::default()), Arc::new(Chosen::default()))
    };
    assert!(open(&unrecorded.0).is_err_and(|error| error.contains("record")));
    Endpoint::new(&home.0).record_program(&program).unwrap();
    std::fs::create_dir_all(home.0.join("relay.json.tmp")).unwrap();
    std::fs::create_dir_all(placed.with_extension("new")).unwrap();
    assert!(open(&home.0).is_err_and(|error| error.contains("put in place")));
    std::fs::write(&placed, b"old").unwrap();
    assert!(open(&home.0).is_ok());
    assert_eq!(std::fs::read(&placed).unwrap(), b"old");
}

#[test]
fn closing_or_dropping_the_last_relay_releases_the_endpoint_and_the_pump() {
    let home = Home::new();
    let (relay, heard) = home.open(Duration::from_secs(30));
    let last = relay.clone();
    let released = Arc::downgrade(&heard);
    drop((heard, relay));
    assert!(released.upgrade().is_some());
    drop(last);
    assert!(released.upgrade().is_none());

    let (again, heard) = home.open(Duration::from_secs(30));
    listen(&again, "claudeCode");
    let sent = send(&home.0, &request("approval", "claudeCode", true, "{}"));
    wait_for(&heard, "asked");
    again.hand_back_all(Duration::from_secs(5));
    again.shutdown();
    assert_eq!(sent.join().unwrap(), Outcome::HandBack);
    let (third, _) = home.open(Duration::from_secs(30));
    third.shutdown();
    third.shutdown();
}

#[test]
fn failed_flush_keeps_report_order_even_when_newer_reports_arrive() {
    struct Flaky {
        reject_first: AtomicBool,
        sent: Mutex<Vec<String>>,
    }

    impl Events for Flaky {
        fn emit(&self, _owner: &str, _service: &str, event: &str, body: Value) -> bool {
            if event != event::TOLD {
                return true;
            }
            if self.reject_first.swap(false, Ordering::SeqCst) {
                return false;
            }
            self.sent.lock().unwrap().push(body["body"].as_str().unwrap_or_default().to_owned());
            true
        }
    }

    let home = Home::new();
    let flaky = Arc::new(Flaky {
        reject_first: AtomicBool::new(true),
        sent: Mutex::default(),
    });
    let setup = Setup {
        home: home.0.clone(),
        program: std::env::current_exe().unwrap(),
        bundled: None,
        patience: Duration::from_secs(60),
        grace: Duration::from_secs(20),
        phones: phones::nobody(),
    };
    let relay = Relay::open(setup, flaky.clone(), Arc::new(Chosen::default())).unwrap();
    for text in ["ToolUse", "Stop"] {
        assert_eq!(send(&home.0, &request("status", "claudeCode", false, text)).join().unwrap(), Outcome::HandBack);
    }
    let until = Instant::now() + Duration::from_secs(5);
    while relay.state().report_count() < 2 {
        assert!(Instant::now() < until, "reports did not arrive");
        thread::sleep(Duration::from_millis(10));
    }
    listen(&relay, "claudeCode");
    assert!(flaky.sent.lock().unwrap().is_empty());
    relay.flush("@a/b");
    assert_eq!(*flaky.sent.lock().unwrap(), ["ToolUse", "Stop"]);
}
