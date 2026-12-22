#![allow(clippy::expect_used, clippy::unwrap_used)]

use std::{
    fs,
    io::{Read, Write},
    net::TcpStream,
    sync::Arc,
};

use fuyu_kernel::{
    agent_approval::{
        self,
        config::{read_config, remote_token, CONFIG_FILE_NAME},
        Audience, Kind, ServiceEnv,
    },
    agent_status::{remote_hosts, remote_sessions},
};

const LAST_TOKEN: &str = "0f1e2d3c4b5a69788796a5b4c3d2e1f00f1e2d3c4b5a69788796a5b4c3d2e1f0";
const REMOTE: &str = "renewal-box";

struct Desk;

impl Audience for Desk {
    fn island_open(&self) -> bool {
        true
    }

    fn wanted(&self) -> bool {
        true
    }

    fn others_can_answer(&self, _kind: Kind) -> bool {
        false
    }
}

fn report_activity(port: u16, token: &str) -> String {
    let body = r#"{"session_id":"s","hook_event_name":"Stop"}"#;
    let mut stream = TcpStream::connect(("127.0.0.1", port)).unwrap();
    write!(
        stream,
        "POST /claude/activity HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\nX-Fuyu-Remote: {REMOTE}\r\nAuthorization: Bearer {token}\r\nContent-Length: {}\r\n\r\n{body}",
        body.len()
    )
    .unwrap();
    let mut answer = String::new();
    stream.read_to_string(&mut answer).unwrap();
    answer.lines().next().unwrap_or_default().to_string()
}

#[test]
fn a_start_replaces_the_last_token_and_points_out_remote_hooks_that_still_send_theirs() {
    let dir = std::env::temp_dir().join(format!("fuyu-approval-renewal-{}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    let path = dir.join(CONFIG_FILE_NAME);
    fs::write(&path, format!(r#"{{"port":47987,"token":"{LAST_TOKEN}","signedOnly":true}}"#)).unwrap();
    remote_hosts::write(&dir, &[REMOTE.to_string()]).unwrap();
    agent_approval::init_service(ServiceEnv {
        config_path: path.clone(),
        resolve_port: Box::new(|saved, _| saved),
        switched_on: || true,
        dev_lane: || None,
        real_home: || None,
        yielding: || false,
        audience: Arc::new(Desk),
        on_notification: Arc::new(|_| {}),
        emit_grants: Arc::new(|_| {}),
        emit_plugin_host: Arc::new(|_, _| {}),
    })
    .unwrap();
    agent_approval::start_serving().unwrap();

    let endpoint = agent_approval::endpoint().unwrap();
    assert_ne!(endpoint.token, LAST_TOKEN, "whoever learned the token while the island was closed cannot use it any more");
    let saved = read_config(&path).unwrap();
    assert_eq!((saved.port, saved.token.as_str()), (endpoint.port, endpoint.token.as_str()), "hooks read the token the island uses");
    assert!(report_activity(endpoint.port, &remote_token(LAST_TOKEN, REMOTE)).contains("401"));

    let shown = || remote_sessions::statuses(&dir).iter().map(|status| serde_json::to_value(status).unwrap()["approvalError"].clone()).collect::<Vec<_>>();
    assert_eq!(shown(), [serde_json::Value::Null]);
    assert!(report_activity(endpoint.port, &remote_token(&endpoint.token, REMOTE)).contains("200"));
    assert_eq!(shown(), ["The approval hooks on the remote host are outdated"]);

    agent_approval::stop_serving();
    let _ = fs::remove_dir_all(&dir);
}
