use std::{
    io::{BufReader, Read, Write},
    net::{Shutdown, TcpStream},
    sync::{Arc, Mutex},
    thread,
    time::{Duration, Instant},
};

use serde_json::{json, Value};

use super::config::{is_valid_token, read_config, renew_config, save_config, ApprovalConfig};
use super::decision::{hook_response, question_response, route, Activity, Agent, Answers, Decision, HookInput, Kind, Settled};
use super::http::{read_request, HttpRequest};
use super::queue::{CloseReason, Outcome, Queue};
use super::server::{listen, ApprovalEvent, Shared};

pub(super) const TOKEN: &str = "0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef";

fn out(decision: Decision, message: Option<String>) -> Outcome {
    Outcome::user(decision, message, None)
}

fn answered(pairs: &[(&str, &str)]) -> Outcome {
    let answers: Answers = pairs.iter().map(|(question, answer)| (question.to_string(), answer.to_string())).collect();
    Outcome::user(Decision::Answer, None, Some(answers))
}

fn questions() -> Value {
    json!({ "questions": [{ "question": "接下来做什么？", "header": "下一步", "multiSelect": false,
        "options": [{ "label": "修 bug", "description": "" }, { "label": "写文档", "description": "" }] }] })
}

pub(super) fn question_body(session: &str) -> String {
    json!({
        "session_id": session, "cwd": "E:\\p", "hook_event_name": "PreToolUse",
        "tool_name": "AskUserQuestion", "tool_input": questions(),
    })
    .to_string()
}

pub(super) fn hook_body(session: &str, tool: &str) -> String {
    json!({
        "session_id": session, "cwd": "E:\\p", "hook_event_name": "PermissionRequest",
        "tool_name": tool, "tool_input": { "command": "cmd /c echo hi" },
        "permission_suggestions": [{ "type": "addRules", "rules": [{ "toolName": "Bash" }], "behavior": "allow", "destination": "localSettings" }],
    })
    .to_string()
}

pub(super) fn raw_request(port: u16, path: &str, auth: &str, extra: &str, body: &str) -> String {
    format!(
        "POST {path} HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\nAuthorization: Bearer {auth}\r\nContent-Type: application/json\r\n{extra}Content-Length: {}\r\n\r\n{body}",
        body.len()
    )
}

pub(super) fn send(port: u16, request: &str) -> (u16, String) {
    let mut stream = TcpStream::connect(("127.0.0.1", port)).unwrap();
    stream.write_all(request.as_bytes()).unwrap();
    let mut answer = String::new();
    stream.read_to_string(&mut answer).unwrap();
    let status = answer[9..12].parse().unwrap();
    let body = answer.split("\r\n\r\n").nth(1).unwrap_or_default().to_string();
    (status, body)
}

struct TestServer {
    shared: Arc<Shared>,
    port: u16,
    events: Arc<Mutex<Vec<ApprovalEvent>>>,
}

impl TestServer {
    fn start(wait_limit: Duration) -> Self {
        let events = Arc::new(Mutex::new(Vec::new()));
        let log = Arc::clone(&events);
        let (shared, port) = listen(0, TOKEN.into(), wait_limit, Arc::new(move |event| log.lock().unwrap().push(event))).unwrap();
        shared.set_enabled(true);
        Self { shared, port, events }
    }

    fn post(&self, session: &str, tool: &str) -> (u16, String) {
        send(self.port, &raw_request(self.port, "/claude/permission-request", TOKEN, "", &hook_body(session, tool)))
    }

    fn post_later(&self, session: &str) -> thread::JoinHandle<(u16, String)> {
        let request = raw_request(self.port, "/claude/permission-request", TOKEN, "", &hook_body(session, "Bash"));
        let port = self.port;
        thread::spawn(move || send(port, &request))
    }

    fn requested(&self) -> Vec<(u64, String)> {
        self.events
            .lock()
            .unwrap()
            .iter()
            .filter_map(|event| match event {
                ApprovalEvent::Requested(request) => Some((request.id, request.session_id.clone())),
                ApprovalEvent::Closed { .. } => None,
            })
            .collect()
    }

    fn closed(&self) -> Vec<(u64, CloseReason)> {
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

    fn wait_for(&self, what: impl Fn(&Self) -> bool) {
        let deadline = Instant::now() + Duration::from_secs(5);
        while !what(self) {
            assert!(Instant::now() < deadline, "timed out waiting");
            thread::sleep(Duration::from_millis(20));
        }
    }
}

fn decision_of(body: &str) -> Value {
    serde_json::from_str::<Value>(body).unwrap()["hookSpecificOutput"]["decision"].clone()
}

#[test]
fn reads_a_request_with_a_length_or_in_chunks() {
    let plain = "POST /claude/permission-request?x=1 HTTP/1.1\r\nHost: a\r\nContent-Length: 2\r\n\r\n{}";
    let request = read_request(&mut BufReader::new(plain.as_bytes())).unwrap();
    assert_eq!((request.method.as_str(), request.path.as_str(), request.body.as_slice()), ("POST", "/claude/permission-request", &b"{}"[..]));
    assert_eq!(request.header("host"), Some("a"));
    let chunked = "POST / HTTP/1.1\r\nTransfer-Encoding: chunked\r\n\r\n3\r\n{\"a\r\n4\r\n\":1}\r\n0\r\n\r\n";
    assert_eq!(read_request(&mut BufReader::new(chunked.as_bytes())).unwrap().body, b"{\"a\":1}");
    let short = "POST / HTTP/1.1\r\nContent-Length: 9\r\n\r\n{}";
    assert_eq!(read_request(&mut BufReader::new(short.as_bytes())).unwrap_err().status, 400);
    let huge = "POST / HTTP/1.1\r\nContent-Length: 99999999\r\n\r\n";
    assert_eq!(read_request(&mut BufReader::new(huge.as_bytes())).unwrap_err().status, 413);
}

fn check_access(request: &HttpRequest, token: &str, port: u16) -> Result<Option<String>, super::http::HttpError> {
    super::http::check_access(request, token, port, &super::hook_auth::SeenNonces::default(), 0).map(|access| access.remote)
}

#[test]
fn only_local_agents_with_the_token_get_in() {
    let request = |headers: &[(&str, &str)]| HttpRequest {
        headers: headers.iter().map(|(name, value)| (name.to_string(), value.to_string())).collect(),
        ..HttpRequest::default()
    };
    let bearer = format!("Bearer {TOKEN}");
    assert!(check_access(&request(&[("host", "127.0.0.1:47830"), ("authorization", &bearer)]), TOKEN, 47830).is_ok());
    assert!(check_access(&request(&[("host", "localhost:47830"), ("authorization", &bearer)]), TOKEN, 47830).is_ok());
    assert_eq!(check_access(&request(&[("host", "127.0.0.1:47830")]), TOKEN, 47830).unwrap_err().status, 401);
    assert_eq!(check_access(&request(&[("host", "127.0.0.1:47830"), ("authorization", "Bearer wrong")]), TOKEN, 47830).unwrap_err().status, 401);
    assert_eq!(check_access(&request(&[("host", "evil.example:47830"), ("authorization", &bearer)]), TOKEN, 47830).unwrap_err().status, 403);
    let remote = format!("Bearer {}", super::config::remote_token(TOKEN, "zcm6"));
    let from = |host: &str, auth: &str| check_access(&request(&[("host", "127.0.0.1:47830"), ("x-focusd-remote", host), ("authorization", auth)]), TOKEN, 47830);
    assert_eq!(from("zcm6", &remote).unwrap(), Some("zcm6".to_string()));
    assert_eq!(from("nc-e", &remote).unwrap_err().status, 401);
    assert_eq!(from("zcm6", &bearer).unwrap_err().status, 401);
    assert_eq!(check_access(&request(&[("host", "127.0.0.1:47830"), ("authorization", &bearer)]), TOKEN, 47830).unwrap(), None);
    let from_page = request(&[("host", "127.0.0.1:47830"), ("authorization", &bearer), ("origin", "https://evil.example")]);
    assert_eq!(check_access(&from_page, TOKEN, 47830).unwrap_err().status, 403);
}

#[test]
fn each_choice_becomes_the_hooks_answer() {
    let suggestions = json!([{ "type": "addRules", "rules": [{ "toolName": "Bash", "ruleContent": "npm test" }], "behavior": "allow", "destination": "localSettings" }]);
    assert_eq!(hook_response(None, None, None), "{}");
    assert_eq!(hook_response(Some(Decision::Terminal), None, None), "{}");
    let allow: Value = serde_json::from_str(&hook_response(Some(Decision::Allow), None, None)).unwrap();
    assert_eq!(allow, json!({ "hookSpecificOutput": { "hookEventName": "PermissionRequest", "decision": { "behavior": "allow" } } }));
    assert_eq!(decision_of(&hook_response(Some(Decision::Deny), None, None)), json!({ "behavior": "deny", "message": "Denied in Fuyu" }));
    assert_eq!(decision_of(&hook_response(Some(Decision::Deny), Some(" 换个目录 "), None))["message"], "换个目录");
    let always = decision_of(&hook_response(Some(Decision::AllowAlways), None, Some(&suggestions)));
    assert_eq!(always["updatedPermissions"][0]["destination"], "session");
    assert_eq!(decision_of(&hook_response(Some(Decision::AllowAlways), None, None)), json!({ "behavior": "allow" }));
}

#[test]
fn hook_input_needs_a_session_and_a_tool() {
    let input = HookInput::parse(hook_body("s", "Bash").as_bytes()).unwrap();
    assert_eq!((input.session_id.as_str(), input.tool_name.as_str(), input.cwd.as_deref()), ("s", "Bash", Some("E:\\p")));
    assert!(input.permission_suggestions.is_some());
    assert!(HookInput::parse(b"{\"tool_name\":\"Bash\"}").is_err());
    assert!(HookInput::parse(b"not json").is_err());
    assert!(HookInput::parse(hook_body("s", "AskUserQuestion").as_bytes()).unwrap().is_question());
    assert_eq!(route("/codex/permission-request"), Some((Agent::Codex, Kind::Permission)));
    assert_eq!(route("/pi/permission"), Some((Agent::Pi, Kind::Permission)));
    assert_eq!(route("/"), None);
}

#[test]
fn a_session_shows_one_request_at_a_time() {
    let input = |session: &str| HookInput::parse(hook_body(session, "Bash").as_bytes()).unwrap();
    let mut queue = Queue::default();
    let (a1, shown) = queue.push(Agent::ClaudeCode, Kind::Permission, input("a"), 1);
    assert!(shown);
    let (a2, shown) = queue.push(Agent::ClaudeCode, Kind::Permission, input("a"), 2);
    assert!(!shown);
    let (b1, shown) = queue.push(Agent::ClaudeCode, Kind::Permission, input("b"), 3);
    assert!(shown);
    assert!(queue.push(Agent::Codex, Kind::Permission, input("a"), 4).1);
    assert_eq!(queue.shown().iter().map(|request| request.id).collect::<Vec<_>>(), vec![a1.id, b1.id, 4]);
    assert!(queue.decide(a2.id, out(Decision::Allow, None)).is_err());
    queue.decide(a1.id, out(Decision::Allow, None)).unwrap();
    assert_eq!(queue.outcome(a1.id).unwrap().decision, Decision::Allow);
    assert_eq!(queue.remove(a1.id).and_then(|(_, _, next)| next).map(|next| next.id), Some(a2.id));
    assert_eq!(queue.remove(b1.id).and_then(|(_, _, next)| next), None);
    assert!(queue.decide(a1.id, out(Decision::Allow, None)).is_err());
}

#[test]
fn every_start_gets_a_new_token_and_keeps_the_port() {
    let dir = std::env::temp_dir().join(format!("fuyu-approval-test-{}", std::process::id()));
    let path = dir.join("agent-approval.json");
    let _ = std::fs::remove_dir_all(&dir);
    let first = renew_config(&path, |port| port).unwrap();
    assert!(is_valid_token(&first.token));
    assert_eq!(first.port, 47830);
    assert_eq!(read_config(&path), Some(first.clone()));
    save_config(&path, &ApprovalConfig { port: 47999, ..first.clone() }).unwrap();
    let second = renew_config(&path, |port| port).unwrap();
    assert_eq!(second.port, 47999);
    assert_ne!(second.token, first.token);
    assert_eq!(read_config(&path), Some(second));
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn a_decision_on_the_island_answers_the_waiting_hook() {
    let server = TestServer::start(Duration::from_secs(30));
    let waiting = server.post_later("s1");
    server.wait_for(|server| server.requested().len() == 1);
    let id = server.requested()[0].0;
    assert_eq!(server.shared.pending().len(), 1);
    server.shared.decide(id, out(Decision::Allow, None)).unwrap();
    let (status, body) = waiting.join().unwrap();
    assert_eq!((status, decision_of(&body)["behavior"].clone()), (200, json!("allow")));
    assert_eq!(server.closed(), vec![(id, CloseReason::Decided)]);
    assert!(server.shared.pending().is_empty());
}

#[test]
fn cursor_permission_lets_the_editor_decide_without_a_card() {
    let server = TestServer::start(Duration::from_secs(30));
    let body = r#"{"conversation_id":"c1","command":"echo hi","cwd":"/tmp","workspace_roots":["/tmp"]}"#;
    let (status, answer) = send(server.port, &raw_request(server.port, "/cursor/permission", TOKEN, "", body));
    assert_eq!(status, 200);
    assert!(!answer.contains("allow"), "{answer}");
    assert_eq!(serde_json::from_str::<Value>(&answer).unwrap(), json!({ "permission": "ask" }));
    assert!(server.requested().is_empty());
    assert!(server.shared.pending().is_empty());
}

#[test]
fn handing_back_or_waiting_too_long_returns_an_empty_answer() {
    let server = TestServer::start(Duration::from_millis(400));
    let waiting = server.post_later("s1");
    server.wait_for(|server| server.requested().len() == 1);
    let first = server.requested()[0].0;
    server.shared.decide(first, out(Decision::Terminal, None)).unwrap();
    assert_eq!(waiting.join().unwrap(), (200, "{}".to_string()));
    assert_eq!(server.post("s1", "Bash"), (200, "{}".to_string()));
    let closed = server.closed();
    assert_eq!(closed[0], (first, CloseReason::HandedBack));
    assert_eq!(closed[1].1, CloseReason::Timeout);
}

#[test]
fn codex_sessions_that_review_their_own_approvals_get_no_card() {
    let dir = std::env::temp_dir().join(format!("fuyu-codex-reviewer-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let rollout = |name: &str, reviewer: &str| {
        let path = dir.join(name);
        let context = json!({ "type": "turn_context", "payload": {
            "approval_policy": "on-request", "approvals_reviewer": reviewer, "sandbox_policy": { "type": "workspace-write" } } });
        std::fs::write(&path, format!("{context}\n")).unwrap();
        path
    };
    let body = |session: &str, rollout: &std::path::Path| {
        json!({ "session_id": session, "transcript_path": rollout, "cwd": "/p", "hook_event_name": "PermissionRequest",
            "tool_name": "Bash", "tool_input": { "command": "rm -rf build" } })
        .to_string()
    };
    let server = TestServer::start(Duration::from_millis(400));
    let codex = |body: &str| send(server.port, &raw_request(server.port, "/codex/permission-request", TOKEN, "", body));

    assert_eq!(codex(&body("auto", &rollout("auto.jsonl", "auto_review"))), (200, "{}".to_string()));
    assert!(server.requested().is_empty());
    let claude = raw_request(server.port, "/claude/permission-request", TOKEN, "", &body("claude", &rollout("auto.jsonl", "auto_review")));
    assert_eq!(send(server.port, &claude), (200, "{}".to_string()));
    assert_eq!(server.requested().len(), 1, "only Codex reads its reviewer");
    assert_eq!(codex(&body("user", &rollout("user.jsonl", "user"))), (200, "{}".to_string()));
    assert_eq!(server.requested().len(), 2);
    assert_eq!(codex(&body("gone", &dir.join("missing.jsonl"))), (200, "{}".to_string()));
    assert_eq!(server.requested().len(), 3);
    std::fs::remove_dir_all(&dir).ok();
}

#[test]
fn the_next_request_of_a_session_shows_when_the_first_closes() {
    let server = TestServer::start(Duration::from_secs(30));
    let first = server.post_later("s1");
    server.wait_for(|server| server.requested().len() == 1);
    let second = server.post_later("s1");
    thread::sleep(Duration::from_millis(300));
    assert_eq!(server.requested().len(), 1, "the second waits behind the first");
    let first_id = server.requested()[0].0;
    server.shared.decide(first_id, out(Decision::Deny, Some("不行".into()))).unwrap();
    assert_eq!(decision_of(&first.join().unwrap().1)["message"], "不行");
    server.wait_for(|server| server.requested().len() == 2);
    let second_id = server.requested()[1].0;
    server.shared.decide(second_id, out(Decision::Allow, None)).unwrap();
    assert_eq!(decision_of(&second.join().unwrap().1)["behavior"], "allow");
}

#[test]
fn a_hang_up_takes_the_card_away() {
    let server = TestServer::start(Duration::from_secs(30));
    let mut stream = TcpStream::connect(("127.0.0.1", server.port)).unwrap();
    let request = raw_request(server.port, "/claude/permission-request", TOKEN, "", &hook_body("s1", "Bash"));
    stream.write_all(request.as_bytes()).unwrap();
    server.wait_for(|server| server.requested().len() == 1);
    stream.shutdown(Shutdown::Both).unwrap();
    drop(stream);
    server.wait_for(|server| !server.closed().is_empty());
    assert_eq!(server.closed()[0].1, CloseReason::Disconnected);
    assert!(server.shared.pending().is_empty());
}

#[test]
fn off_questions_and_strangers_get_no_card() {
    let server = TestServer::start(Duration::from_secs(30));
    assert_eq!(server.post("s1", "AskUserQuestion"), (200, "{}".to_string()));
    server.shared.set_enabled(false);
    assert_eq!(server.post("s1", "Bash"), (200, "{}".to_string()));
    server.shared.set_enabled(true);
    let body = hook_body("s1", "Bash");
    assert_eq!(send(server.port, &raw_request(server.port, "/claude/permission-request", "wrong", "", &body)).0, 401);
    assert_eq!(send(server.port, &raw_request(server.port, "/claude/permission-request", TOKEN, "Origin: https://evil.example\r\n", &body)).0, 403);
    assert_eq!(send(server.port, &raw_request(server.port, "/other", TOKEN, "", &body)).0, 404);
    assert_eq!(send(server.port, &raw_request(server.port, "/claude/permission-request", TOKEN, "", "{}")).0, 400);
    assert!(server.events.lock().unwrap().is_empty());
}

#[test]
fn quitting_hands_every_waiting_request_back() {
    let server = TestServer::start(Duration::from_secs(30));
    let first = server.post_later("s1");
    let second = server.post_later("s2");
    server.wait_for(|server| server.requested().len() == 2);
    server.shared.shut_down();
    assert_eq!(first.join().unwrap(), (200, "{}".to_string()));
    assert_eq!(second.join().unwrap(), (200, "{}".to_string()));
    assert!(server.closed().iter().all(|(_, reason)| *reason == CloseReason::Shutdown));
    assert_eq!(server.post("s3", "Bash"), (200, "{}".to_string()));
}

#[test]
fn answers_go_back_in_the_tools_input() {
    assert_eq!(question_response(None, &questions()), "{}");
    assert_eq!(question_response(Some(&Answers::new()), &questions()), "{}");
    let answers: Answers = [("接下来做什么？".to_string(), "随便写点什么".to_string())].into();
    let output: Value = serde_json::from_str(&question_response(Some(&answers), &questions())).unwrap();
    let output = &output["hookSpecificOutput"];
    assert_eq!((output["hookEventName"].as_str(), output["permissionDecision"].as_str()), (Some("PreToolUse"), Some("allow")));
    assert_eq!(output["updatedInput"]["questions"], questions()["questions"]);
    assert_eq!(output["updatedInput"]["answers"]["接下来做什么？"], "随便写点什么");
    assert_eq!(route("/claude/ask-user-question"), Some((Agent::ClaudeCode, Kind::Question)));
    assert_eq!(route("/zcode/ask-user-question"), Some((Agent::Zcode, Kind::Question)));
    assert_eq!(route("/zcode/permission-request"), Some((Agent::Zcode, Kind::Permission)));
}

#[test]
fn a_question_takes_answers_or_a_hand_back_and_an_approval_does_not_take_answers() {
    let mut queue = Queue::default();
    let (question, _) = queue.push(Agent::ClaudeCode, Kind::Question, HookInput::parse(question_body("q").as_bytes()).unwrap(), 1);
    let (approval, _) = queue.push(Agent::ClaudeCode, Kind::Permission, HookInput::parse(hook_body("p", "Bash").as_bytes()).unwrap(), 2);
    for decision in [Decision::Allow, Decision::Deny, Decision::AllowAlways] {
        assert!(queue.decide(question.id, out(decision, None)).is_err());
    }
    assert!(queue.decide(question.id, out(Decision::Answer, None)).is_err(), "answering needs answers");
    assert!(queue.decide(approval.id, answered(&[("x", "y")])).is_err());
    queue.decide(question.id, answered(&[("接下来做什么？", "修 bug")])).unwrap();
    assert_eq!(queue.shown()[0].kind, Kind::Question);
}

#[test]
fn a_question_answered_on_the_island_reaches_claude_code_and_zcode() {
    let server = TestServer::start(Duration::from_secs(30));
    for (n, (path, agent)) in [("/claude/ask-user-question", Agent::ClaudeCode), ("/zcode/ask-user-question", Agent::Zcode)].into_iter().enumerate() {
        let request = raw_request(server.port, path, TOKEN, "", &question_body("s1"));
        let port = server.port;
        let waiting = thread::spawn(move || send(port, &request));
        server.wait_for(|server| server.requested().len() == n + 1);
        let shown = server.shared.pending()[0].clone();
        assert_eq!((shown.agent, shown.kind, shown.tool_name.as_str()), (agent, Kind::Question, "AskUserQuestion"));
        server.shared.decide(shown.id, answered(&[("接下来做什么？", "写文档")])).unwrap();
        let (status, body) = waiting.join().unwrap();
        let output: Value = serde_json::from_str(&body).unwrap();
        assert_eq!(status, 200);
        assert_eq!(output["hookSpecificOutput"]["permissionDecision"], "allow");
        assert_eq!(output["hookSpecificOutput"]["updatedInput"]["questions"], questions()["questions"]);
        assert_eq!(output["hookSpecificOutput"]["updatedInput"]["answers"]["接下来做什么？"], "写文档");
        assert_eq!(server.closed()[n].1, CloseReason::Decided);
    }
}

#[test]
fn an_opencode_question_answered_on_the_island_goes_back_as_label_lists() {
    let server = TestServer::start(Duration::from_secs(30));
    let body = json!({
        "id": "que_1",
        "sessionID": "ses_1",
        "questions": [{ "question": "接下来做什么？", "header": "下一步", "options": [{ "label": "写文档", "description": "" }, { "label": "修 bug", "description": "" }] }],
    })
    .to_string();
    let ask = |body: &str| {
        let request = raw_request(server.port, "/opencode/question", TOKEN, "", body);
        let port = server.port;
        thread::spawn(move || send(port, &request))
    };
    let waiting = ask(&body);
    server.wait_for(|server| server.requested().len() == 1);
    let shown = server.shared.pending()[0].clone();
    assert_eq!((shown.agent, shown.kind, shown.tool_name.as_str()), (Agent::Opencode, Kind::Question, "AskUserQuestion"));
    server.shared.decide(shown.id, answered(&[("接下来做什么？", "写文档")])).unwrap();
    let (status, reply) = waiting.join().unwrap();
    assert_eq!((status, serde_json::from_str::<Value>(&reply).unwrap()), (200, json!({ "answers": [["写文档"]] })));

    let waiting = ask(&body);
    server.wait_for(|server| server.requested().len() == 2);
    server.shared.decide(server.requested()[1].0, out(Decision::Terminal, None)).unwrap();
    assert_eq!(waiting.join().unwrap(), (200, "{}".to_string()));
}

#[test]
fn questions_handed_back_or_off_the_path_go_to_the_terminal() {
    let server = TestServer::start(Duration::from_millis(400));
    let question = |body: &str| send(server.port, &raw_request(server.port, "/claude/ask-user-question", TOKEN, "", body));
    assert_eq!(question(&hook_body("s1", "Bash")), (200, "{}".to_string()));
    assert_eq!(question(&question_body("s1")), (200, "{}".to_string()));
    assert_eq!(server.closed()[0].1, CloseReason::Timeout);
    let request = raw_request(server.port, "/claude/ask-user-question", TOKEN, "", &question_body("s2"));
    let port = server.port;
    let waiting = thread::spawn(move || send(port, &request));
    server.wait_for(|server| server.requested().len() == 2);
    let id = server.requested()[1].0;
    server.shared.decide(id, out(Decision::Terminal, None)).unwrap();
    assert_eq!(waiting.join().unwrap(), (200, "{}".to_string()));
    server.shared.set_enabled(false);
    assert_eq!(question(&question_body("s3")), (200, "{}".to_string()));
    assert_eq!(server.requested().len(), 2);
}

fn activity_body(session: &str, event: &str, tool: &str, command: &str, agent_id: Option<&str>) -> String {
    let mut body = json!({ "session_id": session, "hook_event_name": event, "tool_name": tool, "tool_input": { "command": command } });
    if let Some(agent_id) = agent_id {
        body["agent_id"] = json!(agent_id);
    }
    body.to_string()
}

fn activity(session: &str, event: &str, tool: &str, command: &str, agent_id: Option<&str>) -> Activity {
    Activity::parse(activity_body(session, event, tool, command, agent_id).as_bytes()).unwrap().unwrap()
}

fn bash_input(session: &str, command: &str, agent_id: Option<&str>) -> HookInput {
    let mut body: Value = serde_json::from_str(&hook_body(session, "Bash")).unwrap();
    body["tool_input"] = json!({ "command": command });
    if let Some(agent_id) = agent_id {
        body["agent_id"] = json!(agent_id);
    }
    HookInput::parse(body.to_string().as_bytes()).unwrap()
}

#[test]
fn activity_says_which_requests_it_settles() {
    assert!(Activity::parse(b"not json").is_err());
    assert!(Activity::parse(br#"{ "hook_event_name": "Stop" }"#).is_err(), "no session");
    assert_eq!(Activity::parse(activity_body("s", "PreToolUse", "Bash", "x", None).as_bytes()).unwrap(), None);
    assert_eq!(Activity::parse(br#"{ "session_id": "s", "hook_event_name": "SubagentStop" }"#).unwrap(), None, "whose turn?");
    let done = activity("s", "PostToolUse", "Bash", "x", Some("a1"));
    assert_eq!(done.agent_id.as_deref(), Some("a1"));
    assert_eq!(done.settled, Settled::ToolCall { tool_name: "Bash".into(), tool_input: json!({ "command": "x" }) });
    for event in ["PostToolUseFailure", "PermissionDenied"] {
        assert!(matches!(activity("s", event, "Bash", "x", None).settled, Settled::ToolCall { .. }), "{event}");
    }
    assert_eq!(activity("s", "Stop", "", "", Some("a1")).agent_id, None);
    assert_eq!(activity("s", "UserPromptSubmit", "", "", None).settled, Settled::Turn);
    assert_eq!(activity("s", "SubagentStop", "", "", Some("a1")).agent_id.as_deref(), Some("a1"));
}

#[test]
fn a_session_that_moved_on_settles_only_its_own_requests() {
    let mut queue = Queue::default();
    let (one, _) = queue.push(Agent::ClaudeCode, Kind::Permission, bash_input("s", "one", None), 1);
    let (two, _) = queue.push(Agent::ClaudeCode, Kind::Permission, bash_input("s", "two", None), 2);
    let (sub, _) = queue.push(Agent::ClaudeCode, Kind::Permission, bash_input("s", "one", Some("a1")), 3);
    let (other, _) = queue.push(Agent::ClaudeCode, Kind::Permission, bash_input("t", "one", None), 4);
    let (codex, _) = queue.push(Agent::Codex, Kind::Permission, bash_input("s", "one", None), 5);

    assert_eq!(queue.settle_elsewhere(Agent::ClaudeCode, &activity("s", "PostToolUse", "Bash", "one", None)), vec![one.id]);
    assert!(queue.answered_elsewhere(one.id) && !queue.answered_elsewhere(sub.id));
    assert_eq!(queue.settle_elsewhere(Agent::ClaudeCode, &activity("s", "PostToolUse", "Bash", "changed", None)), vec![two.id]);
    assert!(queue.settle_elsewhere(Agent::ClaudeCode, &activity("s", "PostToolUse", "Write", "one", None)).is_empty());
    queue.decide(other.id, out(Decision::Allow, None)).unwrap();
    assert!(queue.settle_elsewhere(Agent::ClaudeCode, &activity("t", "Stop", "", "", None)).is_empty());
    assert!(queue.settle_elsewhere(Agent::ClaudeCode, &activity("s", "Stop", "", "", None)).is_empty());
    assert_eq!(queue.settle_elsewhere(Agent::ClaudeCode, &activity("s", "SubagentStop", "", "", Some("a1"))), vec![sub.id]);
    assert!(!queue.answered_elsewhere(codex.id));
}

#[test]
fn ambiguous_tool_calls_settle_nothing_but_a_finished_turn_settles_all() {
    let mut queue = Queue::default();
    let (a, _) = queue.push(Agent::ClaudeCode, Kind::Permission, bash_input("s", "a", None), 1);
    let (b, _) = queue.push(Agent::ClaudeCode, Kind::Permission, bash_input("s", "b", None), 2);
    assert!(queue.settle_elsewhere(Agent::ClaudeCode, &activity("s", "PostToolUse", "Bash", "c", None)).is_empty());
    assert_eq!(queue.settle_elsewhere(Agent::ClaudeCode, &activity("s", "UserPromptSubmit", "", "", None)), vec![a.id, b.id]);
}

#[test]
fn an_answer_in_the_terminal_takes_the_card_away_and_shows_the_next() {
    let server = TestServer::start(Duration::from_secs(30));
    let first = server.post_later("s1");
    server.wait_for(|server| server.requested().len() == 1);
    let second = server.post_later("s1");
    thread::sleep(Duration::from_millis(300));
    let post = |token: &str, body: &str| send(server.port, &raw_request(server.port, "/claude/activity", token, "", body));

    assert_eq!(post("wrong", &activity_body("s1", "PostToolUse", "Bash", "cmd /c echo hi", None)).0, 401);
    assert_eq!(post(TOKEN, "{}").0, 400);
    assert_eq!(post(TOKEN, &activity_body("s1", "PreToolUse", "Bash", "cmd /c echo hi", None)), (200, "{}".into()));
    assert_eq!(post(TOKEN, &activity_body("s2", "PostToolUse", "Bash", "cmd /c echo hi", None)), (200, "{}".into()));
    thread::sleep(Duration::from_millis(300));
    assert!(server.closed().is_empty());

    assert_eq!(post(TOKEN, &activity_body("s1", "PostToolUse", "Bash", "cmd /c echo hi", None)).0, 200);
    assert_eq!(first.join().unwrap(), (200, "{}".into()), "the open hook connection gets an empty answer");
    server.wait_for(|server| server.requested().len() == 2);
    assert_eq!(server.closed()[0], (server.requested()[0].0, CloseReason::AnsweredElsewhere));
    post(TOKEN, &activity_body("s1", "Stop", "", "", None));
    assert_eq!(second.join().unwrap(), (200, "{}".into()));
    assert!(server.shared.pending().is_empty());
}

#[test]
fn a_stopped_listener_frees_its_port_and_a_strict_bind_does_not_move() {
    let shared = super::server::new_shared(Duration::from_secs(5), Arc::new(|_| {}));
    let first = super::server::serve(&shared, 0, false, TOKEN).unwrap();
    let port = first.port();
    assert!(super::server::serve(&shared, port, false, TOKEN).is_err());
    let moved = super::server::serve(&shared, port, true, TOKEN).unwrap();
    assert_ne!(moved.port(), port);
    moved.stop();
    first.stop();
    let again = super::server::serve(&shared, port, false, TOKEN).unwrap();
    assert_eq!(again.port(), port);
    again.stop();
}

#[test]
fn two_listeners_share_one_queue_and_each_checks_its_own_token() {
    const OTHER: &str = "fedcba9876543210fedcba9876543210fedcba9876543210fedcba9876543210";
    let shared = super::server::new_shared(Duration::from_secs(5), Arc::new(|_| {}));
    let own = super::server::serve(&shared, 0, false, TOKEN).unwrap();
    let borrowed = super::server::serve(&shared, 0, false, OTHER).unwrap();
    let ask = |port: u16, token: &str| send(port, &raw_request(port, "/claude/permission-request", token, "", &hook_body("s1", "Bash")));
    assert_eq!(ask(borrowed.port(), TOKEN).0, 401);
    assert_eq!(ask(own.port(), OTHER).0, 401);
    assert_eq!(ask(borrowed.port(), OTHER), (200, "{}".to_string()));
    assert_eq!(ask(own.port(), TOKEN), (200, "{}".to_string()));
    borrowed.stop();
    own.stop();
}

#[test]
fn a_request_that_is_waiting_outlives_its_listener() {
    let shared = super::server::new_shared(Duration::from_secs(5), Arc::new(|_| {}));
    shared.set_enabled(true);
    let listener = super::server::serve(&shared, 0, false, TOKEN).unwrap();
    let port = listener.port();
    let request = raw_request(port, "/claude/permission-request", TOKEN, "", &hook_body("s1", "Bash"));
    let waiting = thread::spawn(move || send(port, &request));
    let started = std::time::Instant::now();
    while shared.pending().is_empty() && started.elapsed() < Duration::from_secs(3) {
        thread::sleep(Duration::from_millis(20));
    }
    let id = shared.pending()[0].id;
    listener.stop();
    shared.decide(id, Outcome::user(Decision::Allow, None, None)).unwrap();
    let (status, body) = waiting.join().unwrap();
    assert_eq!(status, 200);
    assert!(body.contains("allow"), "{body}");
}

#[test]
fn new_agents_have_their_own_routes_and_answers() {
    use super::decision::permission_response;
    assert_eq!(route("/workbuddy/permission-request"), Some((Agent::Workbuddy, Kind::Permission)));
    assert_eq!(route("/antigravity/pre-tool-use"), None);
    assert_eq!(route("/dsh/permission"), Some((Agent::Dsh, Kind::Permission)));
    assert_eq!(route("/dsh/pre-tool-use"), Some((Agent::Dsh, Kind::Permission)));
    assert_eq!(serde_json::to_value(Agent::Workbuddy).unwrap(), json!("workbuddy"));
    assert_eq!(serde_json::to_value(Agent::Dsh).unwrap(), json!("dsh"));

    let workbuddy: Value = serde_json::from_str(&permission_response(Agent::Workbuddy, Some(Decision::Allow), None, None)).unwrap();
    assert_eq!(workbuddy["hookSpecificOutput"]["decision"]["behavior"], "allow");
    assert_eq!(route("/zcode/permission-request"), Some((Agent::Zcode, Kind::Permission)));
    assert_eq!(serde_json::to_value(Agent::Zcode).unwrap(), json!("zcode"));
    assert!(!Agent::Zcode.lacks_waiting_event());
    assert_eq!(route("/mimo/permission"), Some((Agent::Mimo, Kind::Permission)));
    assert_eq!(serde_json::to_value(Agent::Mimo).unwrap(), json!("mimo"));
    assert!(!Agent::Mimo.lacks_waiting_event());
    let mimo: Value = serde_json::from_str(&permission_response(Agent::Mimo, Some(Decision::Allow), None, None)).unwrap();
    assert_eq!(mimo["reply"], "once");
    let zcode: Value = serde_json::from_str(&permission_response(Agent::Zcode, Some(Decision::Deny), Some("不行"), None)).unwrap();
    assert_eq!(zcode["hookSpecificOutput"]["decision"]["behavior"], "deny");
    assert_eq!(route("/copilot/permission-request"), Some((Agent::Copilot, Kind::Permission)));
    assert_eq!(serde_json::to_value(Agent::Copilot).unwrap(), json!("copilot"));
    let copilot = |decision| serde_json::from_str::<Value>(&permission_response(Agent::Copilot, decision, Some("不行"), None)).unwrap();
    assert_eq!(copilot(Some(Decision::Allow)), json!({"behavior": "allow"}));
    assert_eq!(copilot(Some(Decision::Deny)), json!({"behavior": "deny", "message": "不行", "interrupt": false}));
    assert_eq!(copilot(None), json!({}));
    assert_eq!(route("/cursor/permission"), Some((Agent::Cursor, Kind::Permission)));
    assert!(Agent::Cursor.lacks_waiting_event());
    let cursor = |decision| serde_json::from_str::<Value>(&permission_response(Agent::Cursor, decision, Some("不行"), None)).unwrap();
    assert_eq!(cursor(Some(Decision::Allow)), json!({ "permission": "allow" }));
    assert_eq!(cursor(Some(Decision::Deny))["permission"], "deny");
    assert_eq!(cursor(Some(Decision::Terminal)), json!({ "permission": "ask" }));
    assert_eq!(cursor(None), json!({ "permission": "ask" }));
    let shell = HookInput::parse_for(Agent::Cursor, br#"{"conversation_id":"c1","command":"ls","cwd":"/repo","workspace_roots":["/repo"]}"#).unwrap();
    assert_eq!((shell.session_id.as_str(), shell.tool_name.as_str(), shell.cwd.as_deref()), ("c1", "Shell", Some("/repo")));
    let camel = HookInput::parse_for(Agent::Copilot, br#"{"sessionId":"c1","toolName":"bash","toolArgs":{"command":"ls"}}"#).unwrap();
    assert_eq!((camel.session_id.as_str(), camel.tool_name.as_str(), &camel.tool_input), ("c1", "bash", &json!({"command": "ls"})));
    for (agent, id) in [(Agent::Trae, "trae"), (Agent::TraeCn, "traeCn"), (Agent::Droid, "droid")] {
        assert_eq!(route(&format!("/{id}/pre-tool-use")), Some((agent, Kind::Permission)));
        assert_eq!(serde_json::to_value(agent).unwrap(), json!(id));
        assert!(agent.lacks_waiting_event());
        let answer = |decision| serde_json::from_str::<Value>(&permission_response(agent, decision, Some(" 不行 "), None)).unwrap();
        assert_eq!(answer(Some(Decision::Allow))["hookSpecificOutput"]["permissionDecision"], "allow");
        let denied = answer(Some(Decision::Deny));
        assert_eq!(denied["hookSpecificOutput"]["permissionDecision"], "deny");
        assert_eq!(denied["hookSpecificOutput"]["permissionDecisionReason"], "不行");
        assert_eq!(answer(Some(Decision::Terminal))["hookSpecificOutput"]["permissionDecision"], "ask");
        assert_eq!(answer(None), json!({}));
    }
    for agent in [Agent::Trae, Agent::TraeCn] {
        let input = HookInput::parse_for(
            agent,
            br#"{"session_id":"t1","tool_name":"Edit","tool_input":{"file_path":"a.ts"},"agent_id":"solo_agent","agent_type":"agent"}"#,
        )
        .unwrap();
        assert_eq!((input.session_id.as_str(), input.tool_name.as_str(), input.agent_id), ("t1", "Edit", None));
    }
    for (agent, id) in [(Agent::Qoder, "qoder"), (Agent::Codebuddy, "codebuddy"), (Agent::Qwen, "qwen")] {
        assert_eq!(route(&format!("/{id}/permission-request")), Some((agent, Kind::Permission)));
        assert_eq!(serde_json::to_value(agent).unwrap(), json!(id));
        let answer: Value = serde_json::from_str(&permission_response(agent, Some(Decision::Deny), None, None)).unwrap();
        assert_eq!(answer["hookSpecificOutput"]["decision"]["behavior"], "deny");
    }

    let dsh = |decision| permission_response(Agent::Dsh, decision, None, None);
    let allowed: Value = serde_json::from_str(&dsh(Some(Decision::Allow))).unwrap();
    assert_eq!(allowed["outcome"], "allowed-once");
    assert_eq!(allowed["hookSpecificOutput"]["permissionDecision"], "allow");
    let denied: Value = serde_json::from_str(&dsh(Some(Decision::Deny))).unwrap();
    assert_eq!(denied["outcome"], "rejected");
    assert_eq!(denied["reason"], "Denied in Fuyu");
    assert_eq!(denied["hookSpecificOutput"]["permissionDecision"], "deny");
    assert_eq!(denied["hookSpecificOutput"]["permissionDecisionReason"], "Denied in Fuyu");
    assert_eq!(dsh(Some(Decision::Terminal)), "{}");
    assert_eq!(dsh(None), "{}");
    assert_eq!(HookInput::parse_for(Agent::Dsh, hook_body("s", "shell").as_bytes()).unwrap().tool_name, "shell");
}

#[test]
fn agents_without_a_waiting_event_get_a_waiting_note_while_the_island_asks() {
    let dir = std::env::temp_dir().join(format!("fuyu-approval-waiting-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let mut queue = Queue::default();
    let (trae, _) = queue.push(Agent::Trae, Kind::Permission, HookInput::parse(hook_body("c1", "RunCommand").as_bytes()).unwrap(), 1);
    let (cc, _) = queue.push(Agent::ClaudeCode, Kind::Permission, HookInput::parse(hook_body("s", "Bash").as_bytes()).unwrap(), 2);
    let (cc_question, _) = queue.push(Agent::ClaudeCode, Kind::Question, HookInput::parse(question_body("s").as_bytes()).unwrap(), 3);
    let (zcode, _) = queue.push(Agent::Zcode, Kind::Permission, HookInput::parse(hook_body("z1", "Bash").as_bytes()).unwrap(), 4);
    let (zcode_question, _) = queue.push(Agent::Zcode, Kind::Question, HookInput::parse(question_body("z1").as_bytes()).unwrap(), 5);
    for request in [&trae, &cc, &cc_question, &zcode, &zcode_question] {
        super::waiting::note(&dir, request);
    }
    let notes = dir.join("agent-notifications");
    let read = |name: String| serde_json::from_str::<Value>(&std::fs::read_to_string(notes.join(name)).unwrap()).unwrap();
    assert_eq!(read(format!("trae-approval-{}.json", trae.id)), json!({ "hook_event_name": "PermissionRequest", "session_id": "c1" }));
    assert_eq!(
        read(format!("zcode-approval-{}.json", zcode_question.id)),
        json!({ "hook_event_name": "Notification", "notification_type": "ask_user_question", "session_id": "z1" })
    );
    assert_eq!(std::fs::read_dir(&notes).unwrap().count(), 2);
    super::waiting::clear(&dir, trae.id);
    super::waiting::clear(&dir, zcode_question.id);
    assert_eq!(std::fs::read_dir(&notes).unwrap().count(), 0);
    std::fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn declared_reply_formats() {
    use super::decision::{behavior_response, pre_tool_use_response};
    let pre = |decision| serde_json::from_str::<Value>(&pre_tool_use_response(decision, "不行")).unwrap();
    assert_eq!(pre(Some(Decision::Allow))["hookSpecificOutput"]["permissionDecision"], "allow");
    assert_eq!(pre(Some(Decision::Deny))["hookSpecificOutput"]["permissionDecisionReason"], "不行");
    assert_eq!(pre(Some(Decision::Terminal))["hookSpecificOutput"]["permissionDecision"], "ask");
    assert_eq!(pre_tool_use_response(None, "x"), "{}");
    let behavior = |decision| serde_json::from_str::<Value>(&behavior_response(decision, "不行")).unwrap();
    assert_eq!(behavior(Some(Decision::AllowAlways)), json!({ "behavior": "allow" }));
    assert_eq!(behavior(Some(Decision::Deny)), json!({ "behavior": "deny", "message": "不行", "interrupt": false }));
    assert_eq!(behavior_response(Some(Decision::Terminal), "x"), "{}");
}


mod hook_endpoint {
    use super::super::config::ApprovalConfig;
    use super::super::{endpoint_for_hooks, ApprovalEndpoint};

    fn own() -> Option<ApprovalEndpoint> {
        Some(ApprovalEndpoint { port: 47831, token: "dev".into() })
    }

    fn release() -> Option<ApprovalConfig> {
        Some(ApprovalConfig { port: 56439, token: "release".into() })
    }

    #[test]
    fn the_installed_fuyu_writes_its_own_endpoint_into_hooks() {
        assert_eq!(endpoint_for_hooks(own(), false, release), own());
    }

    #[test]
    fn a_development_build_writes_the_installed_fuyus_endpoint_into_hooks() {
        assert_eq!(endpoint_for_hooks(own(), true, release), Some(ApprovalEndpoint { port: 56439, token: "release".into() }));
    }

    #[test]
    fn without_the_installed_fuyus_endpoint_a_development_build_writes_no_approval_hooks() {
        assert_eq!(endpoint_for_hooks(own(), true, || None), None);
        assert_eq!(endpoint_for_hooks(None, true, release), None);
    }
}

#[test]
fn a_development_build_announces_its_own_endpoint_beside_the_release_file_and_takes_it_back() {
    let home = std::env::temp_dir().join(format!("fuyu-lane-file-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&home);
    std::fs::create_dir_all(&home).unwrap();
    let release = home.join(super::config::CONFIG_FILE_NAME);
    std::fs::write(&release, r#"{"port":56439,"token":"release"}"#).unwrap();

    super::lane_file::write(&home, 1, 47831, "lane-token").unwrap();
    let written: serde_json::Value = serde_json::from_str(&std::fs::read_to_string(home.join("agent-approval.lane-1.json")).unwrap()).unwrap();
    assert_eq!((written["port"].as_u64(), written["token"].as_str()), (Some(47831), Some("lane-token")));
    assert_eq!(written["pid"].as_u64(), Some(u64::from(std::process::id())));

    super::lane_file::remove(&home, 1);
    assert!(!home.join("agent-approval.lane-1.json").exists());
    assert_eq!(std::fs::read_to_string(&release).unwrap(), r#"{"port":56439,"token":"release"}"#);
    std::fs::remove_dir_all(&home).unwrap();
}

#[test]
fn startup_prunes_stale_lane_files_for_exited_pids_while_keeping_live_lanes_and_release_file() {
    use std::process::{Command, Stdio};

    let home = std::env::temp_dir().join(format!("fuyu-lane-prune-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&home);
    std::fs::create_dir_all(&home).unwrap();

    #[cfg(windows)]
    let mut exited = Command::new("cmd").args(["/c", "exit 0"]).stdout(Stdio::null()).spawn().unwrap();
    #[cfg(not(windows))]
    let mut exited = Command::new("/bin/sh").args(["-c", "exit 0"]).stdout(Stdio::null()).spawn().unwrap();
    let dead_pid = exited.id();
    let _ = exited.wait();
    drop(exited);

    #[cfg(windows)]
    let mut live_child = Command::new("cmd").args(["/c", "ping -n 30 127.0.0.1 >nul"]).stdout(Stdio::null()).spawn().unwrap();
    #[cfg(not(windows))]
    let mut live_child = Command::new("/bin/sh").args(["-c", "sleep 30"]).stdout(Stdio::null()).spawn().unwrap();
    let other_live_pid = live_child.id();

    let release = home.join(super::config::CONFIG_FILE_NAME);
    let release_body = format!(r#"{{"port":56439,"token":"release","pid":{dead_pid}}}"#);
    std::fs::write(&release, &release_body).unwrap();

    let dead_lane_1 = super::lane_file::path(&home, 1);
    let dead_lane_2 = super::lane_file::path(&home, 2);
    let live_lane = super::lane_file::path(&home, 3);
    let non_numeric_lane = home.join("agent-approval.lane-notes.json");
    let broken_lane = super::lane_file::path(&home, 4);
    let other_live_lane = super::lane_file::path(&home, 5);

    std::fs::write(&dead_lane_1, format!(r#"{{"port":47831,"token":"t1","pid":{dead_pid}}}"#)).unwrap();
    std::fs::write(&dead_lane_2, r#"{"port":47832,"token":"t2","pid":4294967295}"#).unwrap();
    super::lane_file::write(&home, 3, 47833, "live-token").unwrap();
    std::fs::write(&non_numeric_lane, format!(r#"{{"port":47834,"token":"t4","pid":{dead_pid}}}"#)).unwrap();
    std::fs::write(&broken_lane, "{ broken").unwrap();
    std::fs::write(&other_live_lane, format!(r#"{{"port":47835,"token":"t5","pid":{other_live_pid}}}"#)).unwrap();

    let removed = super::lane_file::prune_dead(&home);
    let _ = live_child.kill();
    let _ = live_child.wait();
    assert_eq!(removed, 2);
    assert!(!dead_lane_1.exists());
    assert!(!dead_lane_2.exists());
    assert!(live_lane.is_file());
    assert!(other_live_lane.is_file());
    assert!(non_numeric_lane.is_file());
    assert!(broken_lane.is_file());
    assert_eq!(std::fs::read_to_string(&release).unwrap(), release_body);

    std::fs::remove_dir_all(&home).unwrap();
}

#[test]
fn no_answer_from_the_island_never_lets_a_tool_run() {
    use super::decision::{permission_response, AGENTS};
    let suggestions = json!([{ "type": "addRules", "rules": [{ "toolName": "Bash" }], "behavior": "allow", "destination": "session" }]);
    for agent in AGENTS {
        for decision in [None, Some(Decision::Terminal), Some(Decision::Answer)] {
            for suggested in [None, Some(&suggestions)] {
                let reply = permission_response(agent, decision, Some("x"), suggested);
                let text = serde_json::from_str::<Value>(&reply).unwrap().to_string();
                for granted in ["\"allow\"", "\"once\"", "\"always\"", "allowed"] {
                    assert!(!text.contains(granted), "{agent:?} {decision:?} -> {reply}");
                }
            }
        }
    }
    assert_eq!(question_response(None, &json!({ "questions": [] })), "{}");
}

#[test]
fn plan_approval_can_switch_the_session_to_accept_edits_or_send_feedback_back() {
    let accept: Value = serde_json::from_str(&hook_response(Some(Decision::AcceptEdits), None, None)).unwrap();
    assert_eq!(accept["hookSpecificOutput"]["decision"]["behavior"], "allow");
    assert_eq!(
        accept["hookSpecificOutput"]["decision"]["updatedPermissions"],
        json!([{ "type": "setMode", "mode": "acceptEdits", "destination": "session" }])
    );
    let feedback: Value = serde_json::from_str(&hook_response(Some(Decision::Deny), Some("  先别动数据库  "), None)).unwrap();
    assert_eq!(feedback["hookSpecificOutput"]["decision"], json!({ "behavior": "deny", "message": "先别动数据库" }));
    assert_eq!(serde_json::from_value::<Decision>(json!("acceptEdits")).unwrap(), Decision::AcceptEdits);

    use super::decision::plan_response;
    let input = json!({ "plan": "# 计划\n1. 改岛", "planFilePath": "/tmp/plan.md" });
    for decision in [Decision::Allow, Decision::AcceptEdits] {
        let reply: Value = serde_json::from_str(&plan_response(Some(decision), None, &input)).unwrap();
        assert_eq!(reply["hookSpecificOutput"]["decision"]["behavior"], "allow");
        assert_eq!(reply["hookSpecificOutput"]["decision"]["updatedInput"], input);
    }
    let rejected: Value = serde_json::from_str(&plan_response(Some(Decision::Deny), Some("先别动数据库"), &input)).unwrap();
    assert_eq!(rejected["hookSpecificOutput"]["decision"], json!({ "behavior": "deny", "message": "先别动数据库" }));
    assert_eq!(plan_response(None, None, &input), "{}");
    assert_eq!(plan_response(Some(Decision::Terminal), None, &input), "{}");
}

#[test]
fn an_approved_plan_goes_back_with_its_injected_input() {
    let server = TestServer::start(Duration::from_secs(5));
    let port = server.port;
    let plan = json!({ "plan": "# 计划\n1. 改岛", "planFilePath": "/tmp/plan.md" });
    let body = json!({
        "session_id": "s1", "cwd": "/repo", "hook_event_name": "PermissionRequest",
        "tool_name": "ExitPlanMode", "tool_input": plan,
    })
    .to_string();
    let request = raw_request(port, "/claude/permission-request", TOKEN, "", &body);
    let waiting = thread::spawn(move || send(port, &request));
    let started = Instant::now();
    while server.shared.pending().is_empty() && started.elapsed() < Duration::from_secs(3) {
        thread::sleep(Duration::from_millis(20));
    }
    let id = server.shared.pending()[0].id;
    server.shared.decide(id, out(Decision::AcceptEdits, None)).unwrap();
    let (status, reply) = waiting.join().unwrap();
    assert_eq!(status, 200);
    let reply: Value = serde_json::from_str(&reply).unwrap();
    assert_eq!(reply["hookSpecificOutput"]["decision"]["updatedInput"], plan);
    assert_eq!(reply["hookSpecificOutput"]["decision"]["updatedPermissions"][0]["mode"], "acceptEdits");
}

#[test]
fn chunked_request_rejects_overflowing_chunk_size_without_panicking() {
    let raw = format!(
        "POST /claude/permission-request HTTP/1.1\r\nHost: 127.0.0.1:1\r\nTransfer-Encoding: chunked\r\n\r\n1\r\na\r\n{:x}\r\n",
        usize::MAX
    );
    let mut reader = std::io::Cursor::new(raw.into_bytes());
    let err = super::http::read_request(&mut reader).unwrap_err();
    assert_eq!(err.status, 413);
}
