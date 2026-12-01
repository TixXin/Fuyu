use super::*;
use crate::activity_cli::{self, Invocation, Run};
use crate::activity_tool;
use crate::tools::{Caller, ToolError};
use std::io::{BufRead, BufReader, Read, Write};
use std::net::TcpListener;
use std::path::PathBuf;
use std::sync::mpsc;

fn args(list: &[&str]) -> Vec<String> {
    list.iter().map(|arg| arg.to_string()).collect()
}

fn object(value: Value) -> Map<String, Value> {
    value.as_object().cloned().unwrap()
}

fn put_of(invocation: Invocation) -> (String, Value, Option<Option<u64>>) {
    match invocation.run {
        Run::Put { id, body, wait } => (id, Value::Object(body), wait),
        other => panic!("expected a put, got {other:?}"),
    }
}

#[test]
fn ids_progress_and_buttons_are_checked_before_sending() {
    assert!(check_id("build-42.main_1").is_ok());
    assert!(check_id("").is_err());
    assert!(check_id("../health").is_err());
    assert!(check_id(&"a".repeat(65)).is_err());
    assert_eq!(parse_progress("0.6"), Ok(0.6));
    assert_eq!(parse_progress("60%"), Ok(0.6));
    assert_eq!(parse_progress(" 100 % "), Ok(1.0));
    assert!(parse_progress("1.2").is_err());
    assert!(parse_progress("NaN").is_err());
    assert!(parse_progress("half").is_err());
    assert_eq!(parse_button("retry=再试一次"), Ok(json!({ "id": "retry", "label": "再试一次" })));
    assert!(parse_button("retry").is_err());
    assert!(parse_button("=Retry").is_err());
    assert!(check_state("waiting").is_ok());
    assert!(check_state("done").is_err());
}

#[test]
fn start_sends_only_the_given_fields_with_the_cli_source() {
    let invocation = activity_cli::parse(&args(&["start", "build-42", "--title", "构建 main", "--progress", "40%", "--icon", "build", "--button", "cancel=取消", "--config", "/x/local-api.json"])).unwrap();
    assert_eq!(invocation.config, Some(PathBuf::from("/x/local-api.json")));
    let (id, body, wait) = put_of(invocation);
    assert_eq!(id, "build-42");
    assert_eq!(body, json!({ "title": "构建 main", "progress": 0.4, "icon": "build", "buttons": [{ "id": "cancel", "label": "取消" }], "source": "cli" }));
    assert_eq!(wait, None);
    let (_, waiting, wait) = put_of(activity_cli::parse(&args(&["start", "deploy", "--title", "Deploy?", "--state", "waiting", "--button", "go=Go", "--wait-button", "--timeout", "90"])).unwrap());
    assert_eq!(waiting["state"], "waiting");
    assert_eq!(wait, Some(Some(90)));
}

#[test]
fn update_and_end_leave_out_what_was_not_given() {
    let (_, body, _) = put_of(activity_cli::parse(&args(&["update", "build-42", "--progress", "0.8", "--body", ""])).unwrap());
    assert_eq!(body, json!({ "progress": 0.8, "body": null }));
    let (_, ended, _) = put_of(activity_cli::parse(&args(&["end", "build-42"])).unwrap());
    assert_eq!(ended, json!({ "state": "success", "progress": 1, "buttons": [] }));
    let (_, failed, _) = put_of(activity_cli::parse(&args(&["end", "build-42", "--failed", "--body", "3 tests failed"])).unwrap());
    assert_eq!(failed, json!({ "state": "failed", "body": "3 tests failed", "buttons": [] }));
    assert_eq!(activity_cli::parse(&args(&["end", "build-42", "--remove"])).unwrap().run, Run::Remove { id: "build-42".into() });
    assert_eq!(activity_cli::parse(&args(&["wait", "build-42", "--timeout", "30"])).unwrap().run, Run::Wait { id: "build-42".into(), timeout: Some(30) });
    assert_eq!(activity_cli::parse(&args(&["list"])).unwrap().run, Run::List);
}

#[test]
fn mistakes_are_refused_with_a_reason() {
    for bad in [
        vec!["start", "x"],
        vec!["start", "x", "--title", "T", "--wait-button"],
        vec!["start", "x", "--title", "T", "--timeout", "5"],
        vec!["update", "x", "--wait-button"],
        vec!["end", "x", "--state", "running"],
        vec!["end", "x", "--remove", "--title", "T"],
        vec!["start", "bad/id", "--title", "T"],
        vec!["start", "x", "--title", "T", "--colour", "red"],
        vec!["start", "x", "--title"],
        vec!["stop", "x"],
        vec!["wait"],
    ] {
        assert!(activity_cli::parse(&args(&bad)).is_err(), "{bad:?} should be refused");
    }
}

#[test]
fn the_mcp_tool_uses_the_agent_as_source() {
    let caller = Caller { source: "mcp-claude-code".into(), name: "Claude Code".into() };
    let start = activity_tool::body_for("start", &object(json!({ "title": "Run tests", "progress": 0.1, "action": "start", "id": "t" })), &caller).unwrap();
    assert_eq!(Value::Object(start), json!({ "title": "Run tests", "progress": 0.1, "source": "mcp-claude-code", "name": "Claude Code" }));
    let end = activity_tool::body_for("end", &object(json!({ "state": "failed" })), &caller).unwrap();
    assert_eq!(Value::Object(end), json!({ "state": "failed", "buttons": [], "source": "mcp-claude-code" }));
    assert!(matches!(activity_tool::body_for("start", &Map::new(), &caller), Err(ToolError::Invalid(_))));
    assert!(matches!(activity_tool::body_for("end", &object(json!({ "state": "running" })), &caller), Err(ToolError::Invalid(_))));
    assert!(activity_tool::answer(&Outcome::Pressed("retry".into())).contains("\"retry\""));
}

fn serve(answers: Vec<&'static str>) -> (u16, mpsc::Receiver<String>) {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let port = listener.local_addr().unwrap().port();
    let (sent, seen) = mpsc::channel();
    std::thread::spawn(move || {
        for answer in answers {
            let (mut stream, _) = listener.accept().unwrap();
            let mut reader = BufReader::new(stream.try_clone().unwrap());
            let mut line = String::new();
            reader.read_line(&mut line).unwrap();
            let mut length = 0;
            loop {
                let mut header = String::new();
                reader.read_line(&mut header).unwrap();
                if header.trim().is_empty() {
                    break;
                }
                if let Some(value) = header.to_ascii_lowercase().strip_prefix("content-length:") {
                    length = value.trim().parse().unwrap();
                }
            }
            let mut body = vec![0; length];
            reader.read_exact(&mut body).unwrap();
            sent.send(format!("{} {}", line.trim(), String::from_utf8(body).unwrap())).unwrap();
            let reply = format!("{{\"ok\":true,\"data\":{answer}}}");
            write!(stream, "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{reply}", reply.len()).unwrap();
        }
    });
    (port, seen)
}

fn client_for(port: u16, name: &str) -> Client {
    let dir = std::env::temp_dir().join(format!("fuyu-cli-activity-{}-{name}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join("local-api.json");
    std::fs::write(&path, format!("{{\"enabled\":true,\"port\":{port},\"token\":\"t\"}}")).unwrap();
    Client::new(path)
}

#[test]
fn waiting_without_a_limit_keeps_asking_until_a_button_is_pressed() {
    let (port, seen) = serve(vec![r#"{"event":"timeout","state":"running"}"#, r#"{"event":"pressed","button":"retry"}"#]);
    let outcome = wait(&client_for(port, "press"), "build-42", None).unwrap();
    assert_eq!(outcome, Outcome::Pressed("retry".into()));
    assert_eq!(seen.recv().unwrap(), "GET /v1/activities/build-42/wait?timeout=300 HTTP/1.1 ");
    assert_eq!(seen.recv().unwrap(), "GET /v1/activities/build-42/wait?timeout=300 HTTP/1.1 ");
}

#[test]
fn start_then_wait_sends_the_activity_and_reports_its_end() {
    let (port, seen) = serve(vec![r#"{"activity":{"state":"waiting"},"created":true}"#, r#"{"event":"ended","state":"failed"}"#]);
    let client = client_for(port, "end");
    let body = object(json!({ "source": "cli", "title": "Deploy?" }));
    put(&client, "deploy", &body).unwrap();
    assert_eq!(wait(&client, "deploy", Some(Duration::from_secs(5))).unwrap(), Outcome::Ended("failed".into()));
    assert_eq!(seen.recv().unwrap(), r#"PUT /v1/activities/deploy HTTP/1.1 {"source":"cli","title":"Deploy?"}"#);
    assert_eq!(seen.recv().unwrap(), "GET /v1/activities/deploy/wait?timeout=5 HTTP/1.1 ");
    assert!(outcome(&json!({ "event": "odd" })).is_err());
}
