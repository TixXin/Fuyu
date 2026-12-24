use std::{
    path::{Path, PathBuf},
    sync::atomic::{AtomicU32, Ordering},
    thread,
    time::{Duration, Instant},
};

use app_system_base::events::{Emitted, Recorder};
use fuyu_relay::{Client, Endpoint, Outcome, Request, VERSION, new_id};
use fuyu_system_relay::{Asked, Listen, Reply, Respond, code};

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
        let heard = Arc::new(Recorder::default());
        let setup = Setup {
            home: self.0.clone(),
            program: std::env::current_exe().unwrap(),
            bundled: None,
            patience: Duration::from_secs(60),
            grace,
        };
        (Relay::open(setup, heard.clone()).unwrap(), heard)
    }
}

impl Drop for Home {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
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

fn listen(relay: &Relay, agent: &str) {
    relay.listen("@a/b", Listen { channels: vec!["approval".to_owned(), "status".to_owned()], agent: agent.to_owned() });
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
    let other = Respond { id: asked.id.clone(), digest: asked.digest.clone(), reply: Reply::Answer("x".to_owned()) };
    assert_eq!(relay.respond("@c/d", other.clone()).unwrap_err().code, code::UNKNOWN);
    let changed = Respond { digest: "0".to_owned(), ..other.clone() };
    assert_eq!(relay.respond("@a/b", changed).unwrap_err().code, code::CHANGED);
    relay.respond("@a/b", other).unwrap();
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
    relay.respond("@a/b", Respond { id: asked.id, digest: asked.digest, reply: Reply::Allow }).unwrap();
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
    assert!(relay.respond("@a/b", Respond { id: asked.id, digest: asked.digest, reply: Reply::HandBack }).is_err());
}

#[test]
fn a_request_nobody_takes_goes_back() {
    let home = Home::new();
    let (relay, _heard) = home.open(Duration::from_millis(200));
    listen(&relay, "claudeCode");
    let sent = send(&home.0, &request("approval", "codex", true, "{}"));
    assert_eq!(sent.join().unwrap(), Outcome::HandBack);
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
