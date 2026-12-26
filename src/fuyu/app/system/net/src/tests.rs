use std::{
    fs,
    future::Future,
    io::{Read, Write},
    net::{TcpListener, TcpStream},
    pin::pin,
    sync::{Arc, Mutex, mpsc},
    task::{Context, Waker},
    thread,
    time::{Duration, Instant},
};

use app_system_base::{
    Code, Result,
    blob::Blobs,
    oneshot::wait,
    place::{DataDir, Places},
    test_dir::TestDir,
    trace::{Tracer, What, silent},
};
use fuyu_system_net::net::{
    Chunk, MAX_BODY, MAX_RUNNING, Part, ProxyChoice, Receive, Request, SecretHeader, Validators,
};

use super::*;

struct Untouched;

impl SystemSource for Untouched {
    fn environment(&self, _name: &str) -> Option<String> {
        None
    }

    fn detect(&self) -> OsProxy {
        OsProxy::default()
    }

    fn evaluate(&self, _source: &PacSource, _url: &str) -> Option<String> {
        None
    }
}

struct Seen {
    head: String,
    body: Vec<u8>,
}

fn serve(answer: impl Fn(Seen, &mut TcpStream) + Send + Sync + 'static) -> String {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let address = format!("http://127.0.0.1:{}", listener.local_addr().unwrap().port());
    let answer = Arc::new(answer);
    thread::spawn(move || {
        for mut socket in listener.incoming().flatten() {
            let answer = Arc::clone(&answer);
            thread::spawn(move || {
                let _ = socket.set_read_timeout(Some(Duration::from_secs(10)));
                if let Some(seen) = read_request(&mut socket) {
                    answer(seen, &mut socket);
                }
            });
        }
    });
    address
}

fn read_request(socket: &mut TcpStream) -> Option<Seen> {
    let mut data = Vec::new();
    let mut buffer = [0u8; 4096];
    let end = loop {
        if let Some(at) = data.windows(4).position(|window| window == b"\r\n\r\n") {
            break at + 4;
        }
        match socket.read(&mut buffer) {
            Ok(0) | Err(_) => return None,
            Ok(read) => data.extend_from_slice(&buffer[..read]),
        }
    };
    let head = String::from_utf8_lossy(&data[..end]).to_lowercase();
    let length: usize = head
        .lines()
        .find_map(|line| line.strip_prefix("content-length:")?.trim().parse().ok())
        .unwrap_or(0);
    while data.len() < end + length {
        match socket.read(&mut buffer) {
            Ok(0) | Err(_) => return None,
            Ok(read) => data.extend_from_slice(&buffer[..read]),
        }
    }
    Some(Seen {
        head,
        body: data[end..].to_vec(),
    })
}

fn reply(socket: &mut TcpStream, status: &str, headers: &str, body: &[u8]) {
    let head = format!(
        "HTTP/1.1 {status}\r\n{headers}Content-Length: {}\r\nConnection: close\r\n\r\n",
        body.len()
    );
    let _ = socket.write_all(head.as_bytes());
    let _ = socket.write_all(body);
}

fn net(dir: &TestDir) -> Net {
    let root = dir.path().to_owned();
    let sources = Arc::new(DataFolder(Arc::new(move |owner: &str| root.join(owner))));
    Net::with_system("fuyu-test", sources, silent(), Arc::new(Untouched))
}

fn get(url: String) -> Request {
    Request {
        url,
        ..Request::default()
    }
}

fn ask(net: &Net, request: Request) -> (Result<()>, Vec<Chunk>) {
    let got = Arc::new(Mutex::new(Vec::new()));
    let keep = Arc::clone(&got);
    let result = wait(net.request("a", request, move |chunk| {
        keep.lock().unwrap().push(chunk);
        Ok(())
    }));
    let chunks = got.lock().unwrap().clone();
    (result, chunks)
}

fn body(chunks: &[Chunk]) -> String {
    chunks
        .iter()
        .filter_map(|chunk| match chunk {
            Chunk::Text { text } => Some(text.as_str()),
            _ => None,
        })
        .collect()
}

fn failed(net: &Net, request: Request) -> Code {
    ask(net, request).0.unwrap_err().code
}

#[test]
fn a_request_sends_its_parts_and_gets_head_body_and_end() {
    let dir = TestDir::new("net-parts");
    fs::create_dir_all(dir.path().join("a")).unwrap();
    fs::write(dir.path().join("a").join("data.bin"), b"0123456789").unwrap();
    let url = serve(|seen, socket| {
        assert!(seen.head.starts_with("post /echo "), "{}", seen.head);
        assert!(seen.head.contains("x-kind: test"), "{}", seen.head);
        assert!(seen.head.contains("user-agent: fuyu-test"), "{}", seen.head);
        reply(socket, "404 Not Found", "X-Seen: yes\r\n", &seen.body);
    });
    let request = Request {
        method: "POST".into(),
        url: format!("{url}/echo"),
        headers: vec![("X-Kind".into(), "test".into())],
        body: vec![
            Part::Text {
                text: "{\"a\":\"".into(),
            },
            Part::File {
                path: "data.bin".into(),
                offset: 2,
                length: Some(3),
                base64: false,
            },
            Part::Text {
                text: "\",\"b\":\"".into(),
            },
            Part::File {
                path: "data.bin".into(),
                offset: 8,
                length: None,
                base64: true,
            },
            Part::Text { text: "\"}".into() },
        ],
        ..Request::default()
    };
    let net = net(&dir);
    let (result, chunks) = ask(&net, request);
    result.unwrap();
    let Chunk::Head {
        status,
        headers,
        not_modified,
        ..
    } = &chunks[0]
    else {
        panic!("{chunks:?}");
    };
    assert_eq!((*status, *not_modified), (404, false));
    assert!(headers.contains(&("x-seen".into(), "yes".into())));
    assert_eq!(body(&chunks), "{\"a\":\"234\",\"b\":\"ODk=\"}");
    assert!(
        matches!(chunks.last(), Some(Chunk::End { bytes: 22 })),
        "{chunks:?}"
    );
    assert_eq!(net.running(), 0);
}

#[test]
fn lines_arrive_one_by_one_and_an_unchanged_resource_says_so() {
    let dir = TestDir::new("net-lines");
    let url = serve(|seen, socket| {
        if seen.head.contains("if-none-match: \"v1\"") {
            reply(socket, "304 Not Modified", "ETag: \"v1\"\r\n", b"");
            return;
        }
        let _ = socket
            .write_all(b"HTTP/1.1 200 OK\r\nETag: \"v1\"\r\nConnection: close\r\n\r\ndata: 1\n");
        thread::sleep(Duration::from_millis(30));
        let _ = socket.write_all(b"\ndata: ");
        thread::sleep(Duration::from_millis(30));
        let _ = socket.write_all(b"2\nlast");
    });
    let net = net(&dir);
    let (result, chunks) = ask(
        &net,
        Request {
            receive: Receive::Lines,
            ..get(url.clone())
        },
    );
    result.unwrap();
    let lines: Vec<&str> = chunks
        .iter()
        .filter_map(|chunk| match chunk {
            Chunk::Line { line } => Some(line.as_str()),
            _ => None,
        })
        .collect();
    assert_eq!(lines, ["data: 1", "", "data: 2", "last"]);
    let Chunk::Head { validators, .. } = &chunks[0] else {
        panic!("{chunks:?}");
    };
    let again = Request {
        unless: validators.clone(),
        ..get(url)
    };
    assert_eq!(
        again.unless,
        Validators {
            etag: Some("\"v1\"".into()),
            last_modified: None
        }
    );
    let (result, chunks) = ask(&net, again);
    result.unwrap();
    assert!(
        matches!(
            &chunks[0],
            Chunk::Head {
                status: 304,
                not_modified: true,
                ..
            }
        ),
        "{chunks:?}"
    );
    assert_eq!(chunks[1], Chunk::End { bytes: 0 });
}

#[test]
fn bad_requests_and_an_unreachable_server_are_told_apart() {
    let dir = TestDir::new("net-bad");
    fs::create_dir_all(dir.path()).unwrap();
    fs::write(dir.path().join("secret"), "x").unwrap();
    let net = net(&dir);
    let closed = {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        listener.local_addr().unwrap().port()
    };
    let closed = format!("http://127.0.0.1:{closed}/");
    assert_eq!(failed(&net, get(closed.clone())), Code::Unreachable);
    assert_eq!(
        failed(&net, get("ftp://example.invalid/".into())),
        Code::Invalid
    );
    assert_eq!(failed(&net, get("not an address".into())), Code::Invalid);
    assert_eq!(
        failed(
            &net,
            Request {
                method: "a b".into(),
                ..get(closed.clone())
            }
        ),
        Code::Invalid
    );
    let with = |part: Part| Request {
        body: vec![part],
        ..get(closed.clone())
    };
    let file = |path: &str| Part::File {
        path: path.into(),
        offset: 0,
        length: None,
        base64: false,
    };
    assert_eq!(failed(&net, with(file("../secret"))), Code::Invalid);
    let absolute = app_system_base::path::to_slash(&dir.path().join("secret"));
    assert_eq!(failed(&net, with(file(&absolute))), Code::Invalid);
    assert_eq!(failed(&net, with(file("missing"))), Code::NotFound);
    assert_eq!(
        failed(
            &net,
            with(Part::Blob {
                id: 7,
                base64: true
            })
        ),
        Code::NotFound
    );
    let token = format!("{closed}?token=hidden");
    let message = ask(&net, get(token)).0.unwrap_err().message;
    assert!(!message.contains("hidden"), "{message}");
}

fn stalling(closed: mpsc::Sender<()>) -> String {
    serve(move |_, socket| {
        let _ = socket.write_all(b"HTTP/1.1 200 OK\r\nContent-Length: 100\r\n\r\nfirst");
        let mut buffer = [0u8; 16];
        while matches!(socket.read(&mut buffer), Ok(read) if read > 0) {}
        let _ = closed.send(());
    })
}

#[test]
fn silence_and_slowness_end_in_a_timeout() {
    let dir = TestDir::new("net-timeout");
    let (closed, gone) = mpsc::channel();
    let url = stalling(closed);
    let net = net(&dir);
    let started = Instant::now();
    let (result, chunks) = ask(
        &net,
        Request {
            idle_timeout_ms: 200,
            ..get(url.clone())
        },
    );
    assert_eq!(result.unwrap_err().code, Code::Timeout);
    assert_eq!(body(&chunks), "first");
    gone.recv_timeout(Duration::from_secs(5)).unwrap();
    assert_eq!(
        failed(
            &net,
            Request {
                total_timeout_ms: 200,
                ..get(url)
            }
        ),
        Code::Timeout
    );
    assert!(started.elapsed() < Duration::from_secs(8));
}

#[test]
fn dropping_or_releasing_breaks_the_connection_and_the_count_is_limited() {
    let dir = TestDir::new("net-cancel");
    let (closed, gone) = mpsc::channel();
    let url = stalling(closed);
    let net = net(&dir);
    let mut context = Context::from_waker(Waker::noop());

    let (first, arrived) = mpsc::channel();
    let mut asked = Box::pin(net.request("a", get(url.clone()), move |chunk| {
        let _ = first.send(chunk);
        Ok(())
    }));
    assert!(asked.as_mut().poll(&mut context).is_pending());
    arrived.recv_timeout(Duration::from_secs(5)).unwrap();
    drop(asked);
    gone.recv_timeout(Duration::from_secs(5)).unwrap();
    assert_eq!(net.running(), 0);

    let mut waiting = Vec::new();
    for _ in 0..MAX_RUNNING {
        let mut one = Box::pin(net.request("a", get(url.clone()), |_| Ok(())));
        assert!(one.as_mut().poll(&mut context).is_pending());
        waiting.push(one);
    }
    assert_eq!(failed(&net, get(url.clone())), Code::Busy);
    net.release("b");
    assert!(waiting[0].as_mut().poll(&mut context).is_pending());
    net.release("a");
    for one in waiting {
        assert_eq!(wait(one).unwrap_err().code, Code::Gone);
    }
    assert_eq!(net.running(), 0);
}

#[test]
fn the_proxy_is_used_for_the_outside_and_skipped_for_this_machine() {
    let dir = TestDir::new("net-proxy");
    let (hit, hits) = mpsc::channel();
    let hit = Mutex::new(hit);
    let proxy = serve(move |seen, socket| {
        let _ = hit.lock().unwrap().send(());
        let first = seen.head.lines().next().unwrap_or_default().to_owned();
        reply(socket, "200 OK", "", first.as_bytes());
    });
    let local = serve(|_, socket| reply(socket, "200 OK", "", b"direct"));
    let net = net(&dir);
    net.set_proxy(ProxySettings::Manual {
        url: proxy,
        bypass: String::new(),
    });
    let (result, chunks) = ask(&net, get("http://example.invalid/x".into()));
    result.unwrap();
    assert_eq!(body(&chunks), "get http://example.invalid/x http/1.1");
    let (result, chunks) = ask(&net, get(local));
    result.unwrap();
    assert_eq!(body(&chunks), "direct");
    assert_eq!(hits.try_iter().count(), 1);
    net.set_proxy(ProxySettings::Direct);
    let outside = Request {
        connect_timeout_ms: 2000,
        total_timeout_ms: 4000,
        ..get("http://example.invalid/x".into())
    };
    assert!(ask(&net, outside).0.is_err());
    assert_eq!(hits.try_iter().count(), 0);
}

#[test]
fn the_contract_streams_pieces_as_json() {
    use fuyu_system_base::{Caller, Contract, Parts};
    use fuyu_system_net::net::NetV1;

    let dir = TestDir::new("net-wire");
    let url = serve(|_, socket| reply(socket, "200 OK", "", "好".as_bytes()));
    let wire = NetV1::serve(Arc::new(NetService(net(&dir))));
    let got = Arc::new(Mutex::new(Vec::new()));
    let keep = Arc::clone(&got);
    let parts = Parts::new(Arc::new(move |body: Vec<u8>| {
        keep.lock().unwrap().push(String::from_utf8(body).unwrap())
    }));
    let request = format!(r#"{{"url":"{url}"}}"#).into_bytes();
    wait(wire.call(Caller::of(&Arc::from("a")), "request", request, parts)).unwrap();
    let mut call = pin!(wire.call(
        Caller::default(),
        "request",
        br#"{"url":"x"}"#.to_vec(),
        Parts::default()
    ));
    let std::task::Poll::Ready(Err(refused)) =
        call.as_mut().poll(&mut Context::from_waker(Waker::noop()))
    else {
        panic!("not refused at once");
    };
    assert_eq!(refused.code, "bad-params");
    let got = got.lock().unwrap().clone();
    assert!(
        got[0].starts_with(r#"{"type":"head","status":200,"#),
        "{}",
        got[0]
    );
    assert_eq!(
        got[1..],
        [
            r#"{"type":"text","text":"好"}"#.to_owned(),
            r#"{"type":"end","bytes":3}"#.to_owned()
        ]
    );
}

fn counted(status: &'static str, headers: String) -> (String, Arc<Mutex<Vec<String>>>) {
    let heads = Arc::new(Mutex::new(Vec::new()));
    let keep = Arc::clone(&heads);
    let address = serve(move |seen, socket| {
        keep.lock().unwrap().push(seen.head);
        reply(socket, status, &headers, b"ok");
    });
    (address, heads)
}

#[test]
fn redirects_are_followed_without_carrying_secrets_elsewhere() {
    let dir = TestDir::new("net-redirect");
    let net = net(&dir);
    let (other, there) = counted("200 OK", String::new());
    let (first, here) = counted("303 See Other", format!("Location: {other}/done\r\n"));
    let mut request = get(format!("{first}/start"));
    request.method = "POST".into();
    request.headers = vec![
        ("Authorization".into(), "Bearer t".into()),
        ("X-Kept".into(), "1".into()),
        ("X-Api-Key".into(), "k".into()),
    ];
    request.body = vec![Part::Text {
        text: "payload".into(),
    }];
    let (result, chunks) = ask(&net, request);
    result.unwrap();
    assert!(matches!(&chunks[0], Chunk::Head { url, .. } if url == &format!("{other}/done")));
    assert!(here.lock().unwrap()[0].contains("authorization: bearer t"));
    let arrived = there.lock().unwrap()[0].clone();
    assert!(arrived.starts_with("get /done"), "{arrived}");
    for dropped in ["authorization", "x-kept", "x-api-key"] {
        assert!(!arrived.contains(dropped), "{arrived}");
    }

    let turns = Arc::new(Mutex::new(Vec::new()));
    let keep = Arc::clone(&turns);
    let same = serve(move |seen, socket| {
        let again = seen.head.starts_with("put /a ");
        keep.lock().unwrap().push((seen.head, seen.body));
        if again {
            reply(socket, "307 Temporary Redirect", "Location: /b\r\n", b"");
        } else {
            reply(socket, "200 OK", "", b"");
        }
    });
    let mut request = get(format!("{same}/a"));
    request.method = "PUT".into();
    request.headers = vec![
        ("Authorization".into(), "Bearer t".into()),
        ("X-Api-Key".into(), "k".into()),
    ];
    request.body = vec![Part::Text {
        text: "payload".into(),
    }];
    ask(&net, request).0.unwrap();
    let turns = turns.lock().unwrap();
    assert!(turns[1].0.starts_with("put /b ") && turns[1].0.contains("authorization: bearer t"));
    assert!(turns[1].0.contains("x-api-key: k"));
    assert_eq!(turns[1].1, b"payload");

    let (looping, rounds) = counted("302 Found", "Location: /again\r\n".into());
    let (result, _) = ask(&net, get(format!("{looping}/again")));
    assert_eq!(result.unwrap_err().code, Code::Failed);
    assert_eq!(rounds.lock().unwrap().len(), 11);
}

#[test]
fn another_origin_gets_only_the_common_headers_of_the_caller() {
    let dir = TestDir::new("net-carried");
    let net = net(&dir);
    let common = [
        "accept",
        "accept-language",
        "content-type",
        "if-modified-since",
        "if-none-match",
        "range",
        "user-agent",
    ];
    let own = [
        "authorization",
        "cookie",
        "proxy-authorization",
        "x-demo-csrf-token",
        "x-demo-account-id",
        "x-api-key",
        "depth",
    ];
    for host in ["127.0.0.1", "localhost"] {
        let (other, there) = counted("200 OK", String::new());
        let other = other.replace("127.0.0.1", host);
        let (first, here) = counted("307 Temporary Redirect", format!("Location: {other}/b\r\n"));
        let mut request = get(format!("{first}/a"));
        request.method = "POST".into();
        request.headers = common
            .iter()
            .chain(&own)
            .map(|name| ((*name).to_owned(), "v".to_owned()))
            .collect();
        request.body = vec![Part::Text {
            text: "payload".into(),
        }];
        ask(&net, request).0.unwrap();
        let sent = here.lock().unwrap()[0].clone();
        for name in own {
            assert!(sent.contains(&format!("\r\n{name}: v")), "{sent}");
        }
        let arrived = there.lock().unwrap()[0].clone();
        let mut names: Vec<&str> = arrived
            .lines()
            .skip(1)
            .filter_map(|line| Some(line.split_once(':')?.0))
            .collect();
        names.sort_unstable();
        let mut wanted = common.to_vec();
        wanted.extend(["content-length", "host"]);
        wanted.sort_unstable();
        assert_eq!(names, wanted, "{host}");
    }
}

#[test]
fn every_host_a_request_reaches_is_noted_once_a_hop() {
    let dir = TestDir::new("net-noted");
    let root = dir.path().to_owned();
    let sources = Arc::new(DataFolder(Arc::new(move |owner: &str| root.join(owner))));
    let noted = Arc::new(Mutex::new(Vec::new()));
    let notes = Arc::clone(&noted);
    let trace: Tracer = Arc::new(move |trace| notes.lock().unwrap().push(trace));
    let net = Net::with_system("fuyu-test", sources, trace, Arc::new(Untouched));
    let (last, _) = counted("200 OK", String::new());
    let (first, _) = counted("302 Found", format!("Location: {last}/b?secret=1\r\n"));
    ask(&net, get(format!("{first}/a"))).0.unwrap();
    let noted = noted.lock().unwrap();
    let hosts: Vec<_> = noted
        .iter()
        .map(|trace| (trace.what, trace.detail.as_str()))
        .collect();
    let bare = |address: &str| address.trim_start_matches("http://").to_owned();
    assert_eq!(
        hosts,
        [
            (What::Domain, bare(&first).as_str()),
            (What::Domain, bare(&last).as_str())
        ]
    );
}

const VALUE: &str = "sk-never-shown";

fn keeping(dir: &TestDir, trace: Tracer) -> Net {
    let root = dir.path().to_owned();
    let kept = Kept {
        files: DataFolder(Arc::new(move |owner: &str| root.join(owner))),
        blobs: None,
        secrets: Some(Arc::new(|owner: &str, name: &str| match (owner, name) {
            ("a", "key") => Ok(VALUE.to_owned()),
            ("a", "broken") => Ok(format!("{VALUE}\r\n")),
            ("b", "theirs") => Ok("sk-of-b".to_owned()),
            _ => Err(app_system_base::Error::not_found("no secret of that name")),
        })),
    };
    Net::with_system("fuyu-test", Arc::new(kept), trace, Arc::new(Untouched))
}

fn bearer(secret: &str, host: &str) -> SecretHeader {
    SecretHeader {
        name: "Authorization".into(),
        secret: secret.into(),
        host: host.into(),
        prefix: "Bearer ".into(),
    }
}

fn with_secret(url: String, one: SecretHeader) -> Request {
    Request {
        secret_headers: vec![one],
        ..get(url)
    }
}

fn filled(head: &str) -> bool {
    head.contains(&format!("authorization: bearer {VALUE}"))
}

#[test]
fn a_secret_of_the_caller_is_put_in_the_header_for_its_host_only() {
    let dir = TestDir::new("net-secret");
    let net = keeping(&dir, silent());
    let (url, heads) = counted("200 OK", String::new());
    let pinned = url.trim_start_matches("http://").to_owned();
    for host in ["127.0.0.1", pinned.as_str()] {
        let mut request = with_secret(url.clone(), bearer("key", host));
        request.headers = vec![("authorization".into(), "written".into())];
        ask(&net, request).0.unwrap();
        let head = heads.lock().unwrap().pop().unwrap();
        assert!(filled(&head) && !head.contains("written"), "{head}");
    }

    for host in [
        "example.com",
        "127.0.0.2",
        "127.0.0.1:1",
        "",
        "127.0.0.1/x",
        "a@127.0.0.1",
        "127.0.0.1 ",
    ] {
        let refused = ask(&net, with_secret(url.clone(), bearer("key", host))).0;
        let refused = refused.unwrap_err();
        assert_eq!(refused.code, Code::Invalid, "{host:?}");
        assert!(!refused.message.contains(VALUE));
    }
    let mut request = with_secret(url.clone(), bearer("key", "127.0.0.1"));
    request.headers = vec![("Host".into(), "example.com".into())];
    assert_eq!(failed(&net, request), Code::Invalid);
    let mut as_host = bearer("key", "127.0.0.1");
    as_host.name = "host".into();
    assert_eq!(
        failed(&net, with_secret(url.clone(), as_host)),
        Code::Invalid
    );

    for name in ["missing", "theirs"] {
        let request = with_secret(url.clone(), bearer(name, "127.0.0.1"));
        assert_eq!(failed(&net, request), Code::NotFound, "{name}");
    }
    let broken = ask(
        &net,
        with_secret(url.clone(), bearer("broken", "127.0.0.1")),
    )
    .0;
    let broken = broken.unwrap_err();
    assert_eq!(broken.code, Code::Invalid);
    assert!(!broken.message.contains(VALUE), "{broken}");
    assert!(heads.lock().unwrap().is_empty());

    let request = with_secret(url, bearer("key", "127.0.0.1"));
    assert_eq!(failed(&self::net(&dir), request), Code::Unsupported);
}

#[test]
fn a_secret_stays_behind_when_a_redirect_leads_elsewhere() {
    let dir = TestDir::new("net-secret-redirect");
    let noted = Arc::new(Mutex::new(Vec::new()));
    let notes = Arc::clone(&noted);
    let trace: Tracer = Arc::new(move |trace| notes.lock().unwrap().push(trace.detail));
    let net = keeping(&dir, trace);
    let (other, there) = counted("200 OK", String::new());
    let (first, here) = counted("307 Temporary Redirect", format!("Location: {other}/b\r\n"));
    let mut own = bearer("key", "127.0.0.1");
    own.name = "X-Api-Key".into();
    let mut request = with_secret(format!("{first}/a"), own.clone());
    request.secret_headers.push(bearer("key", "127.0.0.1"));
    ask(&net, request).0.unwrap();
    assert!(filled(&here.lock().unwrap()[0]));
    assert!(here.lock().unwrap()[0].contains(&format!("x-api-key: bearer {VALUE}")));
    let arrived = there.lock().unwrap()[0].clone();
    assert!(!arrived.contains(VALUE), "{arrived}");

    let turns = Arc::new(Mutex::new(Vec::new()));
    let keep = Arc::clone(&turns);
    let same = serve(move |seen, socket| {
        let again = seen.head.starts_with("get /a ");
        keep.lock().unwrap().push(seen.head);
        if again {
            reply(socket, "302 Found", "Location: /b\r\n", b"");
        } else {
            reply(socket, "200 OK", "", b"");
        }
    });
    ask(&net, with_secret(format!("{same}/a"), own)).0.unwrap();
    assert!(
        turns
            .lock()
            .unwrap()
            .iter()
            .all(|head| head.contains(VALUE))
    );
    assert_eq!(turns.lock().unwrap().len(), 2);
    assert!(
        noted
            .lock()
            .unwrap()
            .iter()
            .all(|line| !line.contains(VALUE))
    );
}

#[test]
fn plain_http_carries_a_secret_only_to_this_machine() {
    let dir = TestDir::new("net-secret-plain");
    let net = keeping(&dir, silent());
    let (proxy, heads) = counted("200 OK", String::new());
    net.set_proxy(ProxySettings::Manual {
        url: proxy,
        bypass: String::new(),
    });
    let request = with_secret(
        "http://example.invalid/x".into(),
        bearer("key", "example.invalid"),
    );
    ask(&net, request).0.unwrap();
    let head = heads.lock().unwrap().pop().unwrap();
    assert!(
        !head.contains("authorization") && !head.contains(VALUE),
        "{head}"
    );

    let carried = |url: &str| crate::secret::may_carry(&reqwest::Url::parse(url).unwrap());
    for url in [
        "https://example.com/",
        "http://localhost:8080/",
        "http://localhost.:8080/",
        "http://[::ffff:127.0.0.1]:8080/",
        "http://127.0.0.1/",
        "http://127.8.8.8/",
        "http://[::1]:11434/",
    ] {
        assert!(carried(url), "{url}");
    }
    for url in [
        "http://example.com/",
        "http://10.0.0.1/",
        "http://localhost.example.com/",
        "http://a.localhost/",
        "http://0.0.0.0/",
    ] {
        assert!(!carried(url), "{url}");
    }
}

#[test]
fn a_request_body_takes_a_blob_of_ones_own_or_one_lent() {
    let dir = TestDir::new("net-blob");
    let root = dir.path().join("data");
    let data_dir: DataDir = Arc::new(move |owner: &str| root.join(owner));
    let places = Places::new(Arc::clone(&data_dir), silent());
    let blobs = Blobs::new(dir.path().join("spill"), places);
    let kept = Kept {
        files: DataFolder(data_dir),
        blobs: Some(blobs.clone()),
        secrets: None,
    };
    let net = Net::with_system("fuyu-test", Arc::new(kept), silent(), Arc::new(Untouched));
    let url = serve(|seen, socket| reply(socket, "200 OK", "", &seen.body));
    let with = |id: u64, base64: bool| Request {
        method: "POST".into(),
        body: vec![Part::Blob { id, base64 }],
        ..get(url.clone())
    };

    let own = blobs.put("a", b"mine".to_vec()).unwrap();
    let theirs = blobs.put("b", b"theirs".to_vec()).unwrap();
    let (result, chunks) = ask(&net, with(own, false));
    result.unwrap();
    assert_eq!(body(&chunks), "mine");
    assert_eq!(failed(&net, with(theirs, false)), Code::NotFound);
    blobs.lend("b", theirs, "a", 60).unwrap();
    let (result, chunks) = ask(&net, with(theirs, true));
    result.unwrap();
    assert_eq!(body(&chunks), "dGhlaXJz");
    assert!(blobs.remove("b", theirs));
    assert_eq!(failed(&net, with(theirs, false)), Code::NotFound);

    let large = blobs.put("a", vec![0; MAX_BODY + 1]).unwrap();
    assert_eq!(failed(&net, with(large, false)), Code::Invalid);
}

fn through(url: &str, proxy: &str) -> Request {
    Request {
        proxy: ProxyChoice::Url { url: proxy.into() },
        connect_timeout_ms: 2000,
        total_timeout_ms: 4000,
        ..get(url.into())
    }
}

fn server_of(address: &str) -> &str {
    address.trim_start_matches("http://")
}

const OUTSIDE: &str = "http://example.invalid/x";

#[test]
fn a_request_can_name_its_proxy_or_go_directly() {
    let dir = TestDir::new("net-choice");
    let net = net(&dir);
    let (users, at_users) = counted("200 OK", String::new());
    let (named, at_named) = counted("200 OK", String::new());
    let local = serve(|_, socket| reply(socket, "200 OK", "", b"here"));
    net.set_proxy(ProxySettings::Manual {
        url: users,
        bypass: "example.invalid".into(),
    });
    for proxy in [named.as_str(), server_of(&named)] {
        ask(&net, through(OUTSIDE, proxy)).0.unwrap();
    }
    assert_eq!(at_named.lock().unwrap().len(), 2);
    assert!(at_named.lock().unwrap()[0].starts_with("get http://example.invalid/x "));
    let (result, chunks) = ask(&net, through(&local, &named));
    result.unwrap();
    assert_eq!(body(&chunks), "here");
    assert_eq!(at_named.lock().unwrap().len(), 2);

    let other = "http://other.invalid/y";
    ask(&net, get(other.into())).0.unwrap();
    assert_eq!(at_users.lock().unwrap().len(), 1);
    let direct = Request {
        proxy: ProxyChoice::Direct,
        ..through(other, &named)
    };
    assert!(ask(&net, direct).0.is_err());
    assert_eq!(at_users.lock().unwrap().len(), 1);
    assert_eq!(at_named.lock().unwrap().len(), 2);
}

#[test]
fn the_account_of_a_named_proxy_is_used_and_never_shown() {
    let dir = TestDir::new("net-account");
    let noted = Arc::new(Mutex::new(Vec::new()));
    let notes = Arc::clone(&noted);
    let trace: Tracer = Arc::new(move |trace| notes.lock().unwrap().push(trace.detail));
    let net = keeping(&dir, trace);
    let (proxy, heads) = counted("200 OK", String::new());
    let server = server_of(&proxy);
    let request = through(OUTSIDE, &format!("http://someone:hunter2@{server}"));
    assert!(!format!("{request:?}").contains("hunter2"));
    ask(&net, request).0.unwrap();
    let head = heads.lock().unwrap()[0].clone();
    assert!(
        head.contains("proxy-authorization: basic c29tzw9uztpodw50zxiy"),
        "{head}"
    );
    assert_eq!(*noted.lock().unwrap(), ["example.invalid:80", server]);

    let closed = {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        listener.local_addr().unwrap().port()
    };
    let dead = format!("http://someone:hunter2@127.0.0.1:{closed}");
    for url in [OUTSIDE, "https://example.invalid/x"] {
        let refused = ask(&net, through(url, &dead)).0.unwrap_err();
        assert_eq!(refused.code, Code::Unreachable);
        assert!(!refused.message.contains("hunter2"), "{refused}");
    }
    for bad in [
        "ftp://someone:hunter2@127.0.0.1:1",
        "http://someone:hunter2@",
        "http://someone:hunter2@127.0.0.1:1/path",
        "someone:hunter2@ 127.0.0.1:1",
        "",
    ] {
        let refused = ask(&net, through(OUTSIDE, bad)).0.unwrap_err();
        assert_eq!(refused.code, Code::Invalid, "{bad}");
        assert!(!refused.message.contains("hunter2"), "{refused}");
    }
    assert!(
        noted
            .lock()
            .unwrap()
            .iter()
            .all(|line| !line.contains("hunter2"))
    );
}

#[test]
fn the_proxy_an_address_would_take_is_told_without_its_account() {
    let dir = TestDir::new("net-proxy-for");
    let net = net(&dir);
    let told = |url: &str| wait(net.proxy_for(url));
    assert_eq!(told(OUTSIDE).unwrap(), None);
    net.set_proxy(ProxySettings::Manual {
        url: "socks5://someone:p@ss@10.0.0.9:1080".into(),
        bypass: "skip.invalid".into(),
    });
    assert_eq!(
        told("https://example.invalid/x").unwrap().as_deref(),
        Some("socks5h://10.0.0.9:1080")
    );
    for direct in [
        "http://skip.invalid/",
        "http://127.0.0.1:1/",
        "http://[::1]/",
    ] {
        assert_eq!(told(direct).unwrap(), None, "{direct}");
    }
    for bad in ["ftp://example.invalid/", "not an address"] {
        assert_eq!(told(bad).unwrap_err().code, Code::Invalid, "{bad}");
    }
    net.set_proxy(ProxySettings::Direct);
    assert_eq!(told(OUTSIDE).unwrap(), None);
}

#[test]
fn the_choice_and_the_question_cross_the_wire() {
    use fuyu_system_base::{Caller, Contract, Parts};
    use fuyu_system_net::net::NetV1;

    let dir = TestDir::new("net-wire-proxy");
    let net = net(&dir);
    net.set_proxy(ProxySettings::Manual {
        url: "10.0.0.9:3128".into(),
        bypass: String::new(),
    });
    let wire = NetV1::serve(Arc::new(NetService(net)));
    let answer = wait(wire.call(
        Caller::default(),
        "proxy_for",
        format!("\"{OUTSIDE}\"").into_bytes(),
        Parts::default(),
    ))
    .unwrap();
    assert_eq!(answer, br#""http://10.0.0.9:3128""#);
    let read: Request =
        serde_json::from_str(r#"{"url":"x","proxy":{"type":"url","url":"h:1"},"noRedirect":true}"#)
            .unwrap();
    assert_eq!(read.proxy, ProxyChoice::Url { url: "h:1".into() });
    assert!(read.no_redirect);
    let plain: Request = serde_json::from_str(r#"{"url":"x"}"#).unwrap();
    assert_eq!((plain.proxy, plain.no_redirect), (ProxyChoice::User, false));
}

#[test]
fn a_redirect_is_handed_back_when_asked_not_to_follow() {
    let dir = TestDir::new("net-no-redirect");
    let net = net(&dir);
    let (other, there) = counted("200 OK", String::new());
    for (status, location) in [
        ("301 Moved Permanently", format!("{other}/a")),
        ("302 Found", "app://back?code=1".to_owned()),
        ("303 See Other", "/next".to_owned()),
        ("307 Temporary Redirect", format!("{other}/b")),
        ("308 Permanent Redirect", format!("{other}/c")),
    ] {
        let (first, here) = counted(status, format!("Location: {location}\r\n"));
        let request = Request {
            method: "POST".into(),
            no_redirect: true,
            body: vec![Part::Text {
                text: "payload".into(),
            }],
            ..get(format!("{first}/start"))
        };
        let (result, chunks) = ask(&net, request);
        result.unwrap();
        let Chunk::Head {
            status: seen,
            url,
            headers,
            ..
        } = &chunks[0]
        else {
            panic!("{chunks:?}");
        };
        assert!(status.starts_with(&seen.to_string()), "{status} {seen}");
        assert_eq!(url, &format!("{first}/start"));
        assert!(headers.contains(&("location".into(), location)));
        assert_eq!(body(&chunks), "ok");
        assert_eq!(here.lock().unwrap().len(), 1);
    }
    assert!(there.lock().unwrap().is_empty());
}

#[test]
fn a_redirect_does_not_lead_from_outside_to_this_machine_or_take_a_body_out_of_it() {
    let dir = TestDir::new("net-redirect-apart");
    let net = net(&dir);
    let (local, at_local) = counted("200 OK", String::new());
    let (proxy, at_proxy) = counted("302 Found", format!("Location: {local}/tags\r\n"));
    assert_eq!(failed(&net, through(OUTSIDE, &proxy)), Code::Failed);
    assert_eq!(at_proxy.lock().unwrap().len(), 1);
    assert!(at_local.lock().unwrap().is_empty());

    let (proxy, at_proxy) = counted("200 OK", String::new());
    let (asked, at_asked) = counted("307 Temporary Redirect", format!("Location: {OUTSIDE}\r\n"));
    let request = Request {
        method: "POST".into(),
        body: vec![Part::Text {
            text: "payload".into(),
        }],
        ..through(&asked, &proxy)
    };
    assert_eq!(failed(&net, request), Code::Failed);
    assert_eq!(at_asked.lock().unwrap().len(), 1);
    assert!(at_proxy.lock().unwrap().is_empty());
    ask(&net, through(&asked, &proxy)).0.unwrap();
    assert_eq!(at_proxy.lock().unwrap().len(), 1);
}

struct Named(Mutex<Option<crate::Changed>>);

impl SystemSource for Named {
    fn environment(&self, _name: &str) -> Option<String> {
        None
    }

    fn detect(&self) -> OsProxy {
        OsProxy::default()
    }

    fn evaluate(&self, _source: &PacSource, _url: &str) -> Option<String> {
        None
    }

    fn resolve(&self, host: &str) -> std::io::Result<Vec<std::net::SocketAddr>> {
        assert_eq!(host, "inner.example");
        Ok(vec![([127, 0, 0, 1], 0).into()])
    }

    fn watch(
        &self,
        changed: crate::Changed,
    ) -> Result<Option<app_system_base::subscription::Subscription>> {
        *self.0.lock().unwrap() = Some(changed);
        Ok(None)
    }
}

#[test]
fn a_name_is_judged_by_the_address_behind_it() {
    let dir = TestDir::new("net-redirect-names");
    let sources = Arc::new(DataFolder(Arc::new({
        let root = dir.path().to_owned();
        move |owner: &str| root.join(owner)
    })));
    let system = Arc::new(Named(Mutex::default()));
    let net = Net::with_system("fuyu-test", sources, silent(), system);
    let named = |address: &str| address.replace("127.0.0.1", "inner.example");
    let (local, at_local) = counted("200 OK", String::new());
    let (outside, at_outside) =
        counted("302 Found", format!("Location: {}/tags\r\n", named(&local)));
    net.set_proxy(ProxySettings::Manual {
        url: outside,
        bypass: "inner.example".into(),
    });
    let (result, _) = ask(&net, get(OUTSIDE.into()));
    let error = result.unwrap_err();
    assert!(error.message.contains("this machine"), "{}", error.message);
    assert_eq!(at_outside.lock().unwrap().len(), 1);
    assert!(at_local.lock().unwrap().is_empty());

    ask(&net, get(named(&local))).0.unwrap();
    assert_eq!(at_local.lock().unwrap().len(), 1);

    let send = |to: String| Request {
        method: "POST".into(),
        body: vec![Part::Text {
            text: "payload".into(),
        }],
        ..get(to)
    };
    let (there, _) = counted(
        "307 Temporary Redirect",
        format!("Location: {}/next\r\n", named(&local)),
    );
    ask(&net, send(named(&there))).0.unwrap();
    assert_eq!(at_local.lock().unwrap().len(), 2);
    let (away, _) = counted("307 Temporary Redirect", format!("Location: {OUTSIDE}\r\n"));
    assert_eq!(failed(&net, send(named(&away))), Code::Failed);
    assert_eq!(at_outside.lock().unwrap().len(), 1);
}

#[test]
fn a_change_of_the_network_drops_what_was_known_of_the_old_one() {
    let dir = TestDir::new("net-network");
    let sources = Arc::new(DataFolder(Arc::new({
        let root = dir.path().to_owned();
        move |owner: &str| root.join(owner)
    })));
    let system = Arc::new(Named(Mutex::default()));
    let net = Net::with_system("fuyu-test", sources, silent(), system.clone());
    net.follow_network_after(Duration::from_millis(100))
        .unwrap();
    let (local, _) = counted("200 OK", String::new());
    ask(&net, get(local)).0.unwrap();
    assert_eq!(net.connections(), 1);
    let changed = system.0.lock().unwrap().clone().unwrap();
    changed();
    let began = std::time::Instant::now();
    while net.connections() > 0 {
        assert!(began.elapsed() < Duration::from_secs(60));
        std::thread::sleep(Duration::from_millis(10));
    }
    drop(net);
    changed();
}

#[test]
fn a_connection_that_times_out_is_one_that_could_not_be_made() {
    let code = |connect, timeout| crate::client::kind(connect, timeout, false)(String::new()).code;
    assert_eq!(
        code(true, true),
        app_system_base::Error::unreachable("").code
    );
    assert_eq!(code(false, true), app_system_base::Error::timeout("").code);
}
