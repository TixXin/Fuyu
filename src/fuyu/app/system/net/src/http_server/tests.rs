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
use fuyu_system_base::Content;
use fuyu_system_net::http_server::{
    MAX_BODY, MAX_INLINE, Mount, Mounted, Request, Respond, Response, event,
};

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
    Response {
        status,
        headers: Vec::new(),
        body: Some(Content::Text(body.to_owned())),
    }
}

fn mounting(path: &str, hold_ms: u32) -> Mount {
    Mount {
        port: 0,
        path: path.to_owned(),
        hold_ms,
        fallback: text(202, "nobody"),
    }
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
    setup.server.respond(OWNER, Respond { id, response })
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
        Respond {
            id: request.id,
            response: text(200, ""),
        },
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
    let on = |path: &str| Mount {
        port: own,
        ..mounting(path, 0)
    };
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
        Respond {
            id: request.id,
            response: text(200, ""),
        },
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
    let response = Response {
        status: 200,
        headers: Vec::new(),
        body: Some(Content::Blob(kept)),
    };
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
