use super::*;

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
    SecretHeader::new("Authorization".into(), secret.into(), host.into()).with_prefix("Bearer ".into())
}

fn with_secret(url: String, one: SecretHeader) -> Request {
    get(url).with_secret_headers(vec![one])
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
    let with = |id: u64, base64: bool| get(url.clone()).with_method("POST".into()).with_body(vec![Part::Blob { id, base64 }]);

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
    get(url.into())
        .with_proxy(ProxyChoice::Url { url: proxy.into() })
        .with_connect_timeout_ms(2000)
        .with_total_timeout_ms(4000)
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
    let direct = through(other, &named).with_proxy(ProxyChoice::Direct);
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
        let request = get(format!("{first}/start"))
            .with_method("POST".into())
            .with_no_redirect(true)
            .with_body(vec![Part::Text {
                text: "payload".into(),
            }]);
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
    let request = through(&asked, &proxy)
        .with_method("POST".into())
        .with_body(vec![Part::Text {
            text: "payload".into(),
        }]);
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

    let send = |to: String| get(to)
        .with_method("POST".into())
        .with_body(vec![Part::Text {
            text: "payload".into(),
        }]);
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
