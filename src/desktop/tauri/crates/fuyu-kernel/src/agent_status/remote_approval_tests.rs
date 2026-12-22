#![cfg(not(windows))]

use std::io::{BufRead, BufReader, Read, Write};
use std::net::TcpListener;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::{Arc, Mutex};
use std::{fs, thread};

use super::{RemoteApproval, REMOTE_APPROVAL_SCRIPT, REMOTE_APPROVAL_SCRIPT_PATH};
use crate::agent_approval::hook_auth::{body_hash, reply_signature, request_signature};

const TOKEN: &str = "0f1e2d3c4b5a69788796a5b4c3d2e1f00f1e2d3c4b5a69788796a5b4c3d2e1f0";
const DECISION: &str = r#"{"hookSpecificOutput":{"decision":{"behavior":"allow"}}}"#;
const BODY: &str = r#"{"session_id":"s","tool_name":"Bash"}"#;

#[derive(Default)]
struct Seen {
    host: String,
    remote: String,
    bearer: bool,
    signed: bool,
}

fn island(sign_reply: bool) -> (u16, Arc<Mutex<Seen>>) {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let port = listener.local_addr().unwrap().port();
    let seen = Arc::new(Mutex::new(Seen::default()));
    let noted = Arc::clone(&seen);
    thread::spawn(move || {
        for stream in listener.incoming().flatten() {
            let mut reader = BufReader::new(&stream);
            let (mut line, mut path, mut headers) = (String::new(), String::new(), Vec::new());
            loop {
                line.clear();
                if reader.read_line(&mut line).unwrap_or(0) == 0 || line.trim_end().is_empty() {
                    break;
                }
                let text = line.trim_end();
                if path.is_empty() {
                    path = text.split(' ').nth(1).unwrap_or_default().to_string();
                } else if let Some((name, value)) = text.split_once(':') {
                    headers.push((name.trim().to_ascii_lowercase(), value.trim().to_string()));
                }
            }
            let header = |name: &str| headers.iter().find(|(key, _)| key == name).map(|(_, value)| value.clone()).unwrap_or_default();
            let mut body = vec![0; header("content-length").parse().unwrap_or(0)];
            let _ = reader.read_exact(&mut body);
            let nonce = header("x-fuyu-nonce");
            {
                let mut seen = noted.lock().unwrap();
                seen.host = header("host");
                seen.remote = header("x-fuyu-remote");
                seen.bearer = !header("authorization").is_empty();
                seen.signed = header("x-fuyu-signature") == request_signature(TOKEN, &nonce, &header("x-fuyu-time"), &path, &body);
            }
            let signature = if sign_reply {
                format!("X-Fuyu-Signature: {}\r\n", reply_signature(TOKEN, &nonce, &body_hash(&body), &body_hash(DECISION.as_bytes())))
            } else {
                String::new()
            };
            let _ = write!(&stream, "HTTP/1.1 200 OK\r\nContent-Length: {}\r\n{signature}Connection: close\r\n\r\n{DECISION}", DECISION.len());
        }
    });
    (port, seen)
}

fn home(name: &str, port: Option<u16>) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("fuyu-remote-approval-{name}-{}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    let script = dir.join(REMOTE_APPROVAL_SCRIPT_PATH);
    fs::create_dir_all(script.parent().unwrap()).unwrap();
    fs::write(&script, REMOTE_APPROVAL_SCRIPT).unwrap();
    if let Some(port) = port {
        let node = Command::new("uname").arg("-n").output().unwrap().stdout;
        let node = String::from_utf8(node).unwrap();
        fs::write(dir.join(".fuyu/approval-port"), format!("{port} 47830 {} {TOKEN}\n", node.trim())).unwrap();
    }
    dir
}

fn run(home: &Path) -> (Option<i32>, String) {
    let path = std::env::var("PATH").unwrap_or_default();
    let (code, answer, _) = run_route(home, "claude/permission-request", &path);
    (code, answer)
}

fn run_route(home: &Path, route: &str, path: &str) -> (Option<i32>, String, String) {
    let approval = RemoteApproval { host: "box".into(), path: route.into(), question_path: String::new(), activity_path: String::new() };
    let mut child = Command::new("/bin/sh")
        .arg("-c")
        .arg(approval.command(&approval.path, 10))
        .env("HOME", home)
        .env("PATH", path)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    let _ = child.stdin.take().unwrap().write_all(BODY.as_bytes());
    let output = child.wait_with_output().unwrap();
    (output.status.code(), String::from_utf8(output.stdout).unwrap(), String::from_utf8(output.stderr).unwrap())
}

#[test]
fn a_remote_computer_without_openssl_says_so_once_a_request_needs_the_island() {
    let dir = home("no-openssl", Some(9));
    let tools = dir.join("bin");
    fs::create_dir_all(&tools).unwrap();
    std::os::unix::fs::symlink("/usr/bin/uname", tools.join("uname"))
        .or_else(|_| std::os::unix::fs::symlink("/bin/uname", tools.join("uname")))
        .unwrap();
    let path = tools.display().to_string();
    let (code, answer, said) = run_route(&dir, "claude/permission-request", &path);
    assert_eq!((code, answer.as_str()), (Some(1), ""));
    assert!(said.contains("openssl was not found"), "{said}");
    let (code, _, said) = run_route(&dir, "claude/activity", &path);
    assert_eq!((code, said.contains("openssl")), (Some(1), false), "background activity hooks stay quiet: {said}");
    fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn a_remote_hook_signs_with_the_forwarded_token_and_passes_on_only_a_signed_answer() {
    let (port, seen) = island(true);
    let dir = home("signed", Some(port));
    assert_eq!(run(&dir), (Some(0), DECISION.to_string()));
    let seen = seen.lock().unwrap();
    assert!(seen.signed && !seen.bearer, "the request is signed and carries no token");
    assert_eq!((seen.host.as_str(), seen.remote.as_str()), ("127.0.0.1:47830", "box"));
    fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn a_remote_hook_falls_back_when_the_answer_is_unsigned_or_the_island_is_gone() {
    let (port, _) = island(false);
    let dir = home("unsigned", Some(port));
    assert_eq!(run(&dir), (Some(1), String::new()));
    fs::remove_dir_all(&dir).unwrap();
    let dir = home("gone", None);
    assert_eq!(run(&dir), (Some(1), String::new()));
    fs::remove_dir_all(&dir).unwrap();
}
