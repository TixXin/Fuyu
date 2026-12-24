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

use app_system_base::{Code, Result, oneshot::wait, test_dir::TestDir, trace::silent};
use fuyu_system_net::net::{Chunk, MAX_RUNNING, Part, Receive, Request, Validators};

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
    let net = Net::with_system("fuyu-test", sources, silent(), Arc::new(Untouched));
    net.set_reach(local_allowed(Vec::new()));
    net
}

fn any_public() -> Reach {
    Reach {
        hosts: Some(Arc::new(|_| vec!["*".into()])),
        local: None,
    }
}

fn local_allowed(own: Vec<u16>) -> Reach {
    Reach {
        local: Some(Local {
            allows: Arc::new(|_| true),
            own_ports: Arc::new(move || own.clone()),
        }),
        ..any_public()
    }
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

fn port_of(address: &str) -> u16 {
    address.rsplit_once(':').unwrap().1.parse().unwrap()
}

#[test]
fn this_computer_and_the_local_network_are_refused_unless_granted() {
    let dir = TestDir::new("net-local");
    let net = net(&dir);
    net.set_reach(any_public());
    let (server, heads) = counted("200 OK", String::new());
    let port = port_of(&server);
    for host in [
        "127.0.0.1",
        "localhost",
        "localhost.",
        "app.localhost",
        "2130706433",
        "0.0.0.0",
        "[::1]",
        "[::ffff:127.0.0.1]",
        "10.0.0.1",
        "192.168.1.1",
        "169.254.169.254",
        "nas",
        "printer.local",
    ] {
        let (result, chunks) = ask(&net, get(format!("http://{host}:{port}/")));
        assert_eq!(result.unwrap_err().code, Code::Invalid, "{host}");
        assert!(chunks.is_empty(), "{host}");
    }
    assert!(heads.lock().unwrap().is_empty());
}

#[test]
fn a_public_address_still_goes_through_a_local_proxy() {
    let dir = TestDir::new("net-proxy-local");
    let net = net(&dir);
    net.set_reach(any_public());
    let (proxy, heads) = counted("200 OK", String::new());
    net.set_proxy(ProxySettings::Manual {
        url: proxy.replace("127.0.0.1", "localhost"),
        bypass: String::new(),
    });
    ask(&net, get("http://198.51.100.7/a".into())).0.unwrap();
    assert_eq!(heads.lock().unwrap().len(), 1);
}

#[test]
fn every_redirect_is_judged_again() {
    let dir = TestDir::new("net-redirect-own");
    let net = net(&dir);
    let (inside, reached) = counted("200 OK", String::new());
    let (outside, _) = counted("302 Found", format!("Location: {inside}/private\r\n"));
    let own = port_of(&inside);
    net.set_reach(local_allowed(vec![own]));
    for url in [format!("{inside}/private"), format!("{outside}/start")] {
        let (result, _) = ask(&net, get(url));
        assert_eq!(result.unwrap_err().code, Code::Invalid);
    }
    assert!(reached.lock().unwrap().is_empty());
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
    assert!(arrived.contains("x-kept: 1") && !arrived.contains("authorization"));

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
    request.headers = vec![("Authorization".into(), "Bearer t".into())];
    request.body = vec![Part::Text {
        text: "payload".into(),
    }];
    ask(&net, request).0.unwrap();
    let turns = turns.lock().unwrap();
    assert!(turns[1].0.starts_with("put /b ") && turns[1].0.contains("authorization: bearer t"));
    assert_eq!(turns[1].1, b"payload");

    let (looping, rounds) = counted("302 Found", "Location: /again\r\n".into());
    let (result, _) = ask(&net, get(format!("{looping}/again")));
    assert_eq!(result.unwrap_err().code, Code::Failed);
    assert_eq!(rounds.lock().unwrap().len(), 11);
}

#[test]
fn addresses_are_told_apart_by_where_they_lead() {
    let local = [
        "127.1.2.3",
        "10.1.1.1",
        "172.31.0.1",
        "192.168.0.1",
        "169.254.1.1",
        "100.100.0.1",
        "224.0.0.1",
        "255.255.255.255",
        "::",
        "::1",
        "fe80::1",
        "fec0::1",
        "fd12::1",
        "ff02::1",
        "::ffff:10.0.0.1",
        "64:ff9b::7f00:1",
        "2002:c0a8:101::1",
    ];
    for address in local {
        assert!(guard::is_local(address.parse().unwrap()), "{address}");
    }
    let public = [
        "1.1.1.1",
        "172.32.0.1",
        "100.128.0.1",
        "198.18.0.5",
        "2606:4700::1111",
        "::ffff:1.1.1.1",
        "2002:101:101::1",
    ];
    for address in public {
        assert!(!guard::is_local(address.parse().unwrap()), "{address}");
    }
}

#[test]
fn a_plugin_reaches_only_the_hosts_it_lists() {
    let listed = |entries: &[&str], url: &str| {
        let entries: Vec<String> = entries.iter().map(ToString::to_string).collect();
        let reach = Reach {
            hosts: Some(Arc::new(move |_| entries.clone())),
            local: None,
        };
        reach
            .listed("@a/b", &reqwest::Url::parse(url).unwrap(), false)
            .is_ok()
    };
    assert!(listed(&["api.github.com"], "https://API.github.com./x"));
    assert!(!listed(&["api.github.com"], "https://github.com/x"));
    assert!(!listed(
        &["api.github.com"],
        "https://api.github.com.evil.example/x"
    ));
    assert!(listed(&["*.example.com"], "https://example.com/"));
    assert!(listed(&["*.example.com"], "https://a.b.example.com/"));
    assert!(!listed(&["*.example.com"], "https://badexample.com/"));
    assert!(!listed(&["*.51.7"], "https://198.51.51.7/"));
    assert!(listed(&["198.51.100.7"], "http://198.51.100.7/"));
    assert!(listed(&["*"], "https://anywhere.example/"));
    assert!(!listed(&[], "https://anywhere.example/"));
}

#[test]
fn without_a_host_list_nothing_is_requested_and_a_redirect_cannot_leave_it() {
    let dir = TestDir::new("net-hosts");
    let net = net(&dir);
    net.set_reach(Reach::default());
    let (result, _) = ask(&net, get("http://198.51.100.7/a".into()));
    assert_eq!(result.unwrap_err().code, Code::Invalid);

    let (server, heads) = counted(
        "302 Found",
        "Location: http://198.51.100.7/elsewhere\r\n".into(),
    );
    net.set_reach(Reach {
        hosts: None,
        ..local_allowed(Vec::new())
    });
    let (result, _) = ask(&net, get(format!("{server}/start")));
    assert!(result.unwrap_err().message.contains("list"));
    assert_eq!(heads.lock().unwrap().len(), 1);
}
