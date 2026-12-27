use std::{
    io::{ErrorKind, Read, Write},
    net::TcpStream,
    thread::{self, JoinHandle},
    time::{Duration, Instant},
};

use app_system_base::{
    Code,
    events::{Emitted, Recorder},
    place::Places,
    test_dir::TestDir,
    trace::silent,
};
use base64::{Engine, engine::general_purpose::STANDARD};
use fuyu_system_base::Content;
use fuyu_system_net::http_server::{
    Auth, DigestEncoding, MAX_BODY, MAX_INLINE, Mount, Mounted, Request, Respond, Response,
    SignedPart, event,
};
use sha2::{Digest, Sha256};

use super::*;

const OWNER: &str = "@a/first";
const OTHER: &str = "@b/second";

struct Setup {
    _dir: TestDir,
    server: HttpServer,
    events: Arc<Recorder>,
    blobs: Blobs,
}

fn setup(name: &str) -> Setup {
    let dir = TestDir::new(name);
    let data = dir.join("data");
    let places = Places::new(Arc::new(move |owner: &str| data.join(owner)), silent());
    let blobs = Blobs::new(dir.join("spill"), places);
    let events = Arc::new(Recorder::default());
    let server = HttpServer::new(events.clone(), blobs.clone(), 0);
    Setup {
        _dir: dir,
        server,
        events,
        blobs,
    }
}

fn text(status: u16, body: &str) -> Response {
    Response::new().with_status(status).with_headers(Vec::new()).with_body(Some(Content::Text(body.to_owned())))
}

fn mounting(path: &str, hold_ms: u32) -> Mount {
    Mount::new(path.to_owned(), text(202, "nobody")).with_port(0).with_hold_ms(hold_ms)
}

fn mount(setup: &Setup, owner: &str, path: &str) -> Mounted {
    let request = mounting(path, 0);
    setup.server.mount(owner, request).expect("mounted")
}

fn message(port: u16, path: &str, extra: &[String], body: &[u8]) -> Vec<u8> {
    let mut head = format!("POST {path} HTTP/1.1\r\nContent-Length: {}\r\n", body.len());
    if !extra.iter().any(|line| line.starts_with("Host:")) {
        head.push_str(&format!("Host: 127.0.0.1:{port}\r\n"));
    }
    for line in extra {
        head.push_str(line);
        head.push_str("\r\n");
    }
    head.push_str("\r\n");
    let mut message = head.into_bytes();
    message.extend_from_slice(body);
    message
}

fn bearer(token: &str) -> String {
    format!("Authorization: Bearer {token}")
}

fn connect(port: u16, message: &[u8]) -> TcpStream {
    let mut stream = TcpStream::connect(("127.0.0.1", port)).expect("connect");
    stream
        .set_read_timeout(Some(Duration::from_secs(10)))
        .expect("a time limit");
    stream.write_all(message).expect("send");
    stream
}

fn read_reply(mut stream: TcpStream) -> (u16, String) {
    let mut bytes = Vec::new();
    stream.read_to_end(&mut bytes).expect("a reply");
    let reply = String::from_utf8_lossy(&bytes).into_owned();
    let status = reply
        .split(' ')
        .nth(1)
        .and_then(|status| status.parse().ok())
        .expect("a status");
    let body = reply.split_once("\r\n\r\n").map_or("", |(_, body)| body);
    (status, body.to_owned())
}

fn call(mounted: &Mounted, path: &str, body: &[u8]) -> JoinHandle<(u16, String)> {
    let message = message(mounted.port, path, &[bearer(&mounted.token)], body);
    let port = mounted.port;
    thread::spawn(move || read_reply(connect(port, &message)))
}

fn next_event(setup: &Setup) -> Emitted {
    let began = Instant::now();
    loop {
        let mut all = setup.events.take();
        if !all.is_empty() {
            assert_eq!(all.len(), 1, "{all:?}");
            return all.remove(0);
        }
        assert!(began.elapsed() < Duration::from_secs(10), "no event");
        thread::sleep(Duration::from_millis(5));
    }
}

fn next_request(setup: &Setup) -> Request {
    let emitted = next_event(setup);
    assert_eq!(emitted.event, event::REQUEST);
    serde_json::from_value(emitted.body).expect("a request")
}

fn answer(setup: &Setup, id: u64, response: Response) -> Result<()> {
    setup.server.respond(OWNER, Respond::new(id, response))
}

fn refused(port: u16) -> bool {
    let began = Instant::now();
    loop {
        match TcpStream::connect(("127.0.0.1", port)) {
            Err(error) => return error.kind() == ErrorKind::ConnectionRefused,
            Ok(_) if began.elapsed() > Duration::from_secs(5) => return false,
            Ok(_) => thread::sleep(Duration::from_millis(20)),
        }
    }
}

#[test]
fn a_request_is_held_until_the_plugin_answers_it() {
    let setup = setup("http-answer");
    let mounted = mount(&setup, OWNER, "/hooks/");
    assert_eq!(
        mounted.url,
        format!("http://127.0.0.1:{}/hooks", mounted.port)
    );
    assert_eq!(mounted.token.len(), 64);
    let client = call(&mounted, "/hooks/ask?who=me", "问题".as_bytes());
    let request = next_request(&setup);
    assert_eq!(
        (
            request.method.as_str(),
            request.path.as_str(),
            request.query.as_str()
        ),
        ("POST", "/hooks/ask", "who=me")
    );
    assert_eq!(request.mount, "/hooks");
    assert_eq!(request.body, Some(Content::Text("问题".to_owned())));
    assert!(request.deadline_ms > request.arrived_ms);
    assert!(
        request
            .headers
            .iter()
            .all(|(name, _)| name != "authorization")
    );
    assert_eq!(setup.server.pending(OWNER), vec![request.clone()]);
    assert!(setup.server.pending(OTHER).is_empty());
    let theirs = setup.server.respond(
        OTHER,
        Respond::new(request.id, text(200, "")),
    );
    assert_eq!(theirs.unwrap_err().code, Code::NotFound);
    let wrong = answer(&setup, request.id, text(99, ""));
    assert_eq!(wrong.unwrap_err().code, Code::Invalid);
    let mut response = text(201, "好");
    response.headers = vec![("x-from".into(), "plugin".into())];
    answer(&setup, request.id, response).expect("answered");
    assert_eq!(client.join().unwrap(), (201, "好".to_owned()));
    let again = answer(&setup, request.id, text(200, ""));
    assert_eq!(again.unwrap_err().code, Code::Gone);
    let never = answer(&setup, 999, text(200, ""));
    assert_eq!(never.unwrap_err().code, Code::NotFound);
    assert!(setup.server.pending(OWNER).is_empty());
}

#[test]
fn a_request_without_the_token_or_from_elsewhere_reaches_nobody() {
    let setup = setup("http-gate");
    let mounted = mount(&setup, OWNER, "/a");
    let other = mount(&setup, OTHER, "/b");
    assert_eq!(mounted.port, other.port);
    assert_ne!(mounted.token, other.token);
    let port = mounted.port;
    let status = |path: &str, extra: &[String]| {
        read_reply(connect(port, &message(port, path, extra, b""))).0
    };
    let right = bearer(&mounted.token);
    assert_eq!(status("/a", &[]), 401);
    assert_eq!(status("/a", &[bearer("0")]), 401);
    assert_eq!(status("/a", &[bearer(&other.token)]), 401);
    assert_eq!(status("/nothing", std::slice::from_ref(&right)), 401);
    assert_eq!(status("/ab", std::slice::from_ref(&right)), 401);
    let other_host = format!("Host: other.example:{port}");
    assert_eq!(status("/a", &[other_host, right.clone()]), 403);
    let from_page = "Origin: http://other.example".to_owned();
    assert_eq!(status("/a", &[from_page, right.clone()]), 403);
    assert!(setup.events.take().is_empty());
    assert!(setup.server.pending(OWNER).is_empty());
}

#[test]
fn hanging_up_and_running_out_of_time_are_told() {
    let setup = setup("http-gone");
    let mounted = mount(&setup, OWNER, "/a");
    let asking = message(mounted.port, "/a", &[bearer(&mounted.token)], b"{}");
    let stream = connect(mounted.port, &asking);
    let request = next_request(&setup);
    drop(stream);
    let gone = next_event(&setup);
    assert_eq!(gone.event, event::GONE);
    assert_eq!(
        gone.body,
        serde_json::json!({ "id": request.id, "why": "away" })
    );
    assert!(setup.server.pending(OWNER).is_empty());
    let late = answer(&setup, request.id, text(200, ""));
    assert_eq!(late.unwrap_err().code, Code::Gone);
    let short = setup
        .server
        .mount(OWNER, mounting("/a", 200))
        .expect("again");
    assert_eq!(short.token, mounted.token);
    let client = call(&short, "/a", b"");
    let request = next_request(&setup);
    assert_eq!(client.join().unwrap(), (202, "nobody".to_owned()));
    let gone = next_event(&setup);
    assert_eq!(
        gone.body,
        serde_json::json!({ "id": request.id, "why": "late" })
    );
    assert!(setup.server.pending(OWNER).is_empty());
}

#[test]
fn turning_a_plugin_off_answers_what_waits_and_closes_its_ports() {
    let setup = setup("http-release");
    let own = setup.server.listen(OWNER, 0).expect("listening").port;
    assert_eq!(setup.server.listen(OWNER, own).unwrap().port, own);
    assert_eq!(
        setup.server.listen(OTHER, own).unwrap_err().code,
        Code::Busy
    );
    let on = |path: &str| mounting(path, 0).with_port(own);
    let theirs = setup.server.mount(OTHER, on("/x"));
    assert_eq!(theirs.unwrap_err().code, Code::NotFound);
    let fixed = setup.server.mount(OWNER, on("/")).expect("mounted");
    let shared = mount(&setup, OWNER, "/a");
    let kept = mount(&setup, OTHER, "/b");
    let taken = setup.server.mount(OWNER, mounting("/b", 0));
    assert_eq!(taken.unwrap_err().code, Code::Busy);
    let first = call(&fixed, "/any/thing", b"");
    next_request(&setup);
    let second = call(&shared, "/a", b"");
    next_request(&setup);
    setup.server.release(OWNER);
    assert_eq!(first.join().unwrap(), (202, "nobody".to_owned()));
    assert_eq!(second.join().unwrap(), (202, "nobody".to_owned()));
    assert!(refused(own));
    assert!(setup.server.pending(OWNER).is_empty());
    let client = call(&kept, "/b", b"");
    let request = next_request(&setup);
    setup.server.unmount(OTHER, 0, "/b").expect("given back");
    assert_eq!(client.join().unwrap().0, 202);
    assert!(refused(kept.port));
    let late = setup.server.respond(
        OTHER,
        Respond::new(request.id, text(200, "")),
    );
    assert_eq!(late.unwrap_err().code, Code::Gone);
}

#[test]
fn closing_a_port_and_a_taken_port() {
    let setup = setup("http-close");
    let taken = std::net::TcpListener::bind(("127.0.0.1", 0)).expect("another program");
    let port = taken.local_addr().unwrap().port();
    assert_eq!(
        setup.server.listen(OWNER, port).unwrap_err().code,
        Code::Busy
    );
    let own = setup.server.listen(OWNER, 0).expect("listening").port;
    assert_eq!(
        setup.server.close(OTHER, own).unwrap_err().code,
        Code::NotFound
    );
    setup.server.close(OWNER, own).expect("closed");
    assert!(refused(own));
    assert_eq!(
        setup.server.close(OWNER, own).unwrap_err().code,
        Code::NotFound
    );
}

#[test]
fn large_bodies_come_as_blobs_and_too_large_ones_are_turned_away() {
    let setup = setup("http-bodies");
    let mounted = mount(&setup, OWNER, "/a");
    let large = vec![b'x'; MAX_INLINE + 1];
    let client = call(&mounted, "/a", &large);
    let request = next_request(&setup);
    let Some(Content::Blob(id)) = request.body else {
        panic!("not a blob: {:?}", request.body);
    };
    assert_eq!(setup.blobs.bytes(OWNER, id).unwrap().as_slice(), large);
    let kept = setup.blobs.put(OWNER, b"from a blob".to_vec()).unwrap();
    let response = Response::new().with_status(200).with_headers(Vec::new()).with_body(Some(Content::Blob(kept)));
    answer(&setup, request.id, response).expect("answered");
    assert_eq!(client.join().unwrap(), (200, "from a blob".to_owned()));
    assert!(setup.blobs.size(OWNER, id).is_err());
    let binary = call(&mounted, "/a", &[0xff, 0x00]);
    let request = next_request(&setup);
    assert!(matches!(request.body, Some(Content::Bytes(ref bytes)) if bytes.0 == [0xff, 0x00]));
    answer(&setup, request.id, text(200, "")).expect("answered");
    binary.join().unwrap();
    let head = format!(
        "POST /a HTTP/1.1\r\nHost: 127.0.0.1:{}\r\n{}\r\nContent-Length: {}\r\n\r\n",
        mounted.port,
        bearer(&mounted.token),
        MAX_BODY + 1
    );
    assert_eq!(read_reply(connect(mounted.port, head.as_bytes())).0, 413);
    assert!(setup.events.take().is_empty());
}

#[test]
fn work_queued_before_release_cannot_open_or_replace_a_listener() {
    let setup = setup("http-stale-work");
    let server = &setup.server;
    let old = server.turn(OWNER);
    server.release(OWNER);
    assert!(server.listen_at(OWNER, old, 0).is_err());
    assert!(server.mount_at(OWNER, old, mounting("/old", 0)).is_err());
    assert!(server.state().ports.is_empty());
    let current = mount(&setup, OWNER, "/new");
    assert!(server.unmount_at(OWNER, old, 0, "/new").is_err());
    assert_eq!(mount(&setup, OWNER, "/new"), current);
    server.release(OWNER);
}

fn sign_hmac(key: &[u8], data: &[u8]) -> [u8; 32] {
    let mut block = [0u8; 64];
    if key.len() > 64 {
        block[..32].copy_from_slice(&Sha256::digest(key));
    } else {
        block[..key.len()].copy_from_slice(key);
    }
    let inner = Sha256::new()
        .chain_update(block.map(|b| b ^ 0x36))
        .chain_update(data)
        .finalize();
    Sha256::new()
        .chain_update(block.map(|b| b ^ 0x5c))
        .chain_update(inner)
        .finalize()
        .into()
}

fn hex_of(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

#[test]
fn weak_or_framing_header_secrets_cannot_be_mounted() {
    let setup = setup("http-bad-auth");
    for bad in [
        Auth::bearer(""),
        Auth::bearer("too-short"),
        Auth::header("Host", "0123456789abcdef"),
        Auth::header("Content-Type", "application/json"),
        Auth::path("bad/segment/012345"),
        Auth::hmac("Origin", "0123456789abcdef"),
        Auth::hmac("x-sig", "   \t\n           "),
        Auth::hmac("x-sig", "\u{3000}".repeat(6)),
        Auth::hmac("x-sig", "0123456789abcdef").with_parts(vec![SignedPart::Path]),
    ] {
        let err = setup
            .server
            .mount(OWNER, mounting("/hooks", 0).with_auth(bad))
            .unwrap_err();
        assert_eq!(err.code, Code::Invalid);
    }
    assert!(setup.server.state().ports.is_empty());
}

#[test]
fn custom_bearer_header_and_path_tokens_replace_the_session_token_without_disabling_loopback_gates() {
    let setup = setup("http-custom-tokens");
    let own_bearer = "own-bearer-secret-0123456789";
    let mounted = setup
        .server
        .mount(OWNER, mounting("/api", 0).with_auth(Auth::bearer(own_bearer)))
        .expect("custom bearer");
    assert_eq!(mounted.token, own_bearer);
    let port = mounted.port;
    let status = |path: &str, extra: &[String]| {
        read_reply(connect(port, &message(port, path, extra, b"ping"))).0
    };
    assert_eq!(status("/api", &[]), 401);
    assert_eq!(status("/api", &[bearer("wrong-bearer-secret-012345")]), 401);
    let client = call(&mounted, "/api/health", b"ok");
    let req = next_request(&setup);
    assert_eq!(req.path, "/api/health");
    assert!(req.headers.iter().all(|(n, _)| n != "authorization"));
    answer(&setup, req.id, text(200, "healthy")).unwrap();
    assert_eq!(client.join().unwrap(), (200, "healthy".to_owned()));

    let rotated = setup.server.mount(OWNER, mounting("/api", 0)).expect("session");
    assert_ne!(rotated.token, own_bearer);
    assert_eq!(rotated.token.len(), 64);
    assert_eq!(status("/api", &[bearer(own_bearer)]), 401);

    let hook_tok = "gitlab-webhook-secret-987654";
    let header_mount = setup
        .server
        .mount(
            OWNER,
            mounting("/gitlab", 0).with_auth(Auth::header("X-Gitlab-Token", hook_tok)),
        )
        .expect("header mount");
    assert_eq!(header_mount.token, hook_tok);
    let valid_hdr = format!("X-Gitlab-Token: {hook_tok}");
    assert_eq!(status("/gitlab", &[bearer(&rotated.token)]), 401);
    assert_eq!(status("/gitlab", &[valid_hdr.clone(), valid_hdr.clone()]), 401);
    assert_eq!(
        status("/gitlab", &["Origin: https://evil.example".into(), valid_hdr.clone()]),
        403
    );
    let raw = message(port, "/gitlab/push", &[valid_hdr, "X-Event: push".into()], b"{}");
    let worker = thread::spawn(move || read_reply(connect(port, &raw)));
    let req = next_request(&setup);
    assert!(req.headers.iter().all(|(n, _)| n != "x-gitlab-token"));
    assert!(req.headers.iter().any(|(n, v)| n == "x-event" && v == "push"));
    answer(&setup, req.id, text(200, "taken")).unwrap();
    assert_eq!(worker.join().unwrap(), (200, "taken".to_owned()));

    let taken_tok = "taken-path-token-0123456789";
    setup
        .server
        .mount(OTHER, mounting(&format!("/hooks/{taken_tok}/sub"), 0))
        .expect("other sub-mount");
    assert_eq!(
        setup
            .server
            .mount(OWNER, mounting("/hooks", 0).with_auth(Auth::path(taken_tok)))
            .unwrap_err()
            .code,
        Code::Busy
    );
    let path_tok = "path-secret-token-abcdef0123";
    let path_mount = setup
        .server
        .mount(OWNER, mounting("/hooks", 0).with_auth(Auth::path(path_tok)))
        .expect("path mount");
    assert_eq!(path_mount.url, format!("http://127.0.0.1:{port}/hooks/{path_tok}"));
    assert_eq!(
        setup
            .server
            .mount(OTHER, mounting(&format!("/hooks/{path_tok}"), 0))
            .unwrap_err()
            .code,
        Code::Busy
    );
    assert_eq!(status("/hooks", &[]), 401);
    assert_eq!(status("/hooks/wrong-secret-token-abcdef", &[]), 401);
    assert_eq!(status(&format!("/hooks/{path_tok}extra"), &[]), 401);
    let raw = message(port, &format!("/hooks/{path_tok}/build?b=2"), &[], b"done");
    let worker = thread::spawn(move || read_reply(connect(port, &raw)));
    let req = next_request(&setup);
    assert_eq!((req.mount.as_str(), req.path.as_str(), req.query.as_str()), ("/hooks", "/hooks/build", "b=2"));
    answer(&setup, req.id, text(200, "built")).unwrap();
    assert_eq!(worker.join().unwrap(), (200, "built".to_owned()));
}

#[test]
fn hmac_signatures_verify_webhook_bodies_and_remote_approval_envelopes() {
    let setup = setup("http-hmac");
    let gh_secret = "github-webhook-secret-key-2026";
    let gh = setup
        .server
        .mount(
            OWNER,
            mounting("/github", 0)
                .with_auth(Auth::hmac("X-Hub-Signature-256", gh_secret).with_prefix("sha256=")),
        )
        .expect("github hmac");
    assert!(gh.token.is_empty());
    let port = gh.port;

    let payload = br#"{"action":"opened"}"#;
    let sig_hdr = format!("X-Hub-Signature-256: sha256={}", hex_of(&sign_hmac(gh_secret.as_bytes(), payload)));
    let tampered = message(port, "/github", std::slice::from_ref(&sig_hdr), br#"{"action":"closed"}"#);
    assert_eq!(read_reply(connect(port, &tampered)).0, 401);
    let oversize_unauth = format!(
        "POST /github HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\nContent-Length: {}\r\n\r\n",
        MAX_BODY + 1
    );
    assert_eq!(read_reply(connect(port, oversize_unauth.as_bytes())).0, 401);
    let valid = message(port, "/github/events", &[sig_hdr], payload);
    let worker = thread::spawn(move || read_reply(connect(port, &valid)));
    let req = next_request(&setup);
    assert_eq!(req.path, "/github/events");
    answer(&setup, req.id, text(200, "accepted")).unwrap();
    assert_eq!(worker.join().unwrap(), (200, "accepted".to_owned()));

    let shop_secret = "shopify-base64-secret-key-2026";
    setup
        .server
        .mount(
            OWNER,
            mounting("/shopify", 0).with_auth(
                Auth::hmac("X-Shopify-Hmac-Sha256", shop_secret)
                    .with_encoding(DigestEncoding::Base64),
            ),
        )
        .expect("base64 hmac");
    let b64 = STANDARD.encode(sign_hmac(shop_secret.as_bytes(), b"order=1"));
    let valid_b64 = message(port, "/shopify", &[format!("X-Shopify-Hmac-Sha256: {b64}")], b"order=1");
    let worker = thread::spawn(move || read_reply(connect(port, &valid_b64)));
    let req = next_request(&setup);
    answer(&setup, req.id, text(200, "b64-ok")).unwrap();
    assert_eq!(worker.join().unwrap(), (200, "b64-ok".to_owned()));

    let remote_key = "0f1e2d3c4b5a69788796a5b4c3d2e1f00f1e2d3c4b5a69788796a5b4c3d2e1f0";
    setup
        .server
        .mount(
            OWNER,
            mounting("/claude", 0).with_auth(
                Auth::hmac("X-Fuyu-Signature", remote_key).with_parts(vec![
                    SignedPart::text("fuyu-approval-request\n"),
                    SignedPart::header("X-Fuyu-Nonce"),
                    SignedPart::text("\n"),
                    SignedPart::header("X-Fuyu-Time"),
                    SignedPart::text("\n"),
                    SignedPart::Path,
                    SignedPart::text("\n"),
                    SignedPart::BodySha256,
                ]),
            ),
        )
        .expect("remote approval hmac");
    let ask_body = br#"{"tool_name":"Bash"}"#;
    let nonce = "a1b2c3d4e5f60718293a4b5c6d7e8f90";
    let ts = "1700000000";
    let route_path = "/claude/permission-request";
    let envelope = format!(
        "fuyu-approval-request\n{nonce}\n{ts}\n{route_path}\n{}",
        hex_of(&Sha256::digest(ask_body))
    );
    let remote_sig = hex_of(&sign_hmac(remote_key.as_bytes(), envelope.as_bytes()));
    let wrong_path = message(
        port,
        "/claude/other",
        &[
            format!("X-Fuyu-Nonce: {nonce}"),
            format!("X-Fuyu-Time: {ts}"),
            format!("X-Fuyu-Signature: {remote_sig}"),
        ],
        ask_body,
    );
    assert_eq!(read_reply(connect(port, &wrong_path)).0, 401);
    let signed_msg = message(
        port,
        route_path,
        &[
            "X-Fuyu-Remote: box".into(),
            format!("X-Fuyu-Nonce: {nonce}"),
            format!("X-Fuyu-Time: {ts}"),
            format!("X-Fuyu-Signature: {remote_sig}"),
        ],
        ask_body,
    );
    let worker = thread::spawn(move || read_reply(connect(port, &signed_msg)));
    let req = next_request(&setup);
    assert_eq!(req.path, route_path);
    assert!(req.headers.iter().any(|(n, v)| n == "x-fuyu-remote" && v == "box"));
    assert!(req.headers.iter().any(|(n, v)| n == "x-fuyu-nonce" && v == nonce));
    answer(&setup, req.id, text(200, r#"{"allow":true}"#)).unwrap();
    assert_eq!(worker.join().unwrap(), (200, r#"{"allow":true}"#.to_owned()));
    assert!(setup.events.take().is_empty());
}
