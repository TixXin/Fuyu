use std::{
    collections::HashMap,
    sync::{
        Arc, Mutex, OnceLock, Weak,
        atomic::{AtomicUsize, Ordering},
    },
};

use super::*;

#[derive(Default)]
struct Scripted {
    env: HashMap<&'static str, &'static str>,
    os: Mutex<OsProxy>,
    answer: Option<&'static str>,
    evaluated: AtomicUsize,
}

impl SystemSource for Scripted {
    fn environment(&self, name: &str) -> Option<String> {
        self.env.get(name).map(|value| (*value).to_owned())
    }

    fn detect(&self) -> OsProxy {
        self.os.lock().unwrap().clone()
    }

    fn evaluate(&self, _source: &PacSource, _url: &str) -> Option<String> {
        self.evaluated.fetch_add(1, Ordering::SeqCst);
        self.answer.map(str::to_owned)
    }
}

fn choose(source: Scripted, host: &str) -> Option<String> {
    Proxies::new(Arc::new(source)).choose("https", host, 443)
}

fn os(
    server: Option<&str>,
    bypass: Option<&str>,
    script: Option<&str>,
    auto_detect: bool,
) -> Mutex<OsProxy> {
    let own = |value: Option<&str>| value.map(str::to_owned);
    Mutex::new(OsProxy {
        server: own(server),
        bypass: own(bypass),
        script: own(script),
        auto_detect,
    })
}

#[test]
fn the_environment_wins_over_the_system() {
    let scripted = || Scripted {
        env: HashMap::from([("https_proxy", "env:1"), ("NO_PROXY", "skip.test")]),
        os: os(Some("os:2"), None, None, false),
        ..Scripted::default()
    };
    assert_eq!(
        choose(scripted(), "example.com").as_deref(),
        Some("http://env:1")
    );
    assert_eq!(choose(scripted(), "skip.test"), None);
}

#[test]
fn names_are_still_looked_up_by_a_socks_proxy_written_in_capitals() {
    let scripted = || Scripted {
        env: HashMap::from([("ALL_PROXY", "SOCKS5://127.0.0.1:1080")]),
        ..Scripted::default()
    };
    assert_eq!(
        choose(scripted(), "example.com").as_deref(),
        Some("socks5h://127.0.0.1:1080")
    );
    for host in ["localhost.", "[::ffff:127.0.0.1]"] {
        assert_eq!(choose(scripted(), host), None, "{host}");
    }
}

#[test]
fn a_script_beats_the_typed_server_which_is_used_when_the_script_fails() {
    let with = |answer| Scripted {
        os: os(Some("typed:1"), None, Some("http://wpad/x.pac"), false),
        answer,
        ..Scripted::default()
    };
    assert_eq!(
        choose(with(Some("PROXY script:2")), "example.com").as_deref(),
        Some("http://script:2")
    );
    assert_eq!(choose(with(Some("DIRECT")), "example.com"), None);
    assert_eq!(
        choose(with(None), "example.com").as_deref(),
        Some("http://typed:1")
    );
    assert_eq!(choose(with(Some("PROXY script:2")), "127.0.0.1"), None);
}

#[test]
fn discovery_runs_only_without_a_typed_server_and_answers_are_kept() {
    let source = Arc::new(Scripted {
        os: os(None, None, None, true),
        answer: Some("PROXY found:3"),
        ..Scripted::default()
    });
    let proxies = Proxies::new(source.clone());
    for _ in 0..3 {
        assert_eq!(
            proxies.choose("https", "example.com", 443).as_deref(),
            Some("http://found:3")
        );
    }
    assert_eq!(source.evaluated.load(Ordering::SeqCst), 1);
    proxies.network_changed();
    proxies.choose("https", "example.com", 443);
    assert_eq!(source.evaluated.load(Ordering::SeqCst), 2);
    *source.os.lock().unwrap() = OsProxy {
        server: Some("typed:1".into()),
        auto_detect: true,
        ..OsProxy::default()
    };
    assert_eq!(
        proxies.choose("https", "example.com", 443).as_deref(),
        Some("http://typed:1")
    );
}

#[test]
fn the_app_setting_replaces_the_system_one() {
    let proxies = Proxies::new(Arc::new(Scripted {
        os: os(Some("os:2"), Some("os.skip"), None, false),
        ..Scripted::default()
    }));
    assert_eq!(proxies.choose("https", "os.skip", 443), None);
    proxies.set(ProxySettings::Direct);
    assert_eq!(proxies.choose("https", "example.com", 443), None);
    proxies.set(ProxySettings::Manual {
        url: "socks5://user:pass@mine:4".into(),
        bypass: "mine.skip".into(),
    });
    assert_eq!(
        proxies.choose("https", "example.com", 443).as_deref(),
        Some("socks5h://user:pass@mine:4")
    );
    assert_eq!(proxies.choose("https", "mine.skip", 443), None);
    assert_eq!(proxies.choose("https", "localhost", 443), None);
}

type During = dyn Fn(&Proxies) + Send + Sync;

struct Moving {
    proxies: OnceLock<Weak<Proxies>>,
    during: Box<During>,
    answers: Mutex<Vec<Option<&'static str>>>,
}

impl SystemSource for Moving {
    fn environment(&self, _name: &str) -> Option<String> {
        None
    }

    fn detect(&self) -> OsProxy {
        OsProxy {
            script: Some("http://wpad/x.pac".into()),
            ..OsProxy::default()
        }
    }

    fn evaluate(&self, _source: &PacSource, _url: &str) -> Option<String> {
        let mut answers = self.answers.lock().unwrap();
        if answers.len() == 2 {
            (self.during)(&self.proxies.get().unwrap().upgrade().unwrap());
        }
        answers.pop().unwrap().map(str::to_owned)
    }
}

fn after_a_change(old: Option<&'static str>, during: Box<During>) -> Option<String> {
    let source = Arc::new(Moving {
        proxies: OnceLock::new(),
        during,
        answers: Mutex::new(vec![Some("PROXY new:2"), old]),
    });
    let proxies = Arc::new(Proxies::new(source.clone()));
    source.proxies.set(Arc::downgrade(&proxies)).unwrap();
    proxies.choose("https", "example.com", 443);
    proxies.choose("https", "example.com", 443)
}

#[test]
fn an_answer_from_before_a_change_is_not_kept_after_it() {
    for old in [Some("PROXY old:1"), None] {
        let moved = after_a_change(old, Box::new(Proxies::network_changed));
        assert_eq!(moved.as_deref(), Some("http://new:2"));
        let set = after_a_change(old, Box::new(|proxies| proxies.set(ProxySettings::System)));
        assert_eq!(set.as_deref(), Some("http://new:2"));
    }
}

#[test]
fn a_script_that_cannot_be_reached_holds_up_one_site_and_not_each() {
    let source = Arc::new(Scripted {
        os: os(Some("typed:1"), None, Some("http://wpad/x.pac"), false),
        ..Scripted::default()
    });
    let proxies = Proxies::new(source.clone());
    for host in ["one.test", "two.test", "three.test"] {
        assert_eq!(
            proxies.choose("https", host, 443).as_deref(),
            Some("http://typed:1")
        );
    }
    assert_eq!(source.evaluated.load(Ordering::SeqCst), 1);
}

#[test]
fn old_and_excessive_pac_answers_and_failures_are_discarded() {
    let system = Arc::new(Scripted {
        answer: Some("DIRECT"),
        ..Scripted::default()
    });
    let proxies = Proxies::new(system);
    for n in 0..=MAX_ANSWERS {
        proxies
            .answer(PacSource::Discover, format!("https://{n}.test/"))
            .unwrap();
    }
    let mut answers = lock(&proxies.answers);
    assert_eq!(answers.routes.len(), MAX_ANSWERS);
    let now = Instant::now();
    answers
        .failures
        .insert(PacSource::Script("old".into()), now);
    answers.prune(now + ANSWER_TTL);
    assert!(answers.routes.is_empty() && answers.failures.is_empty());
}

#[test]
fn environment_and_system_proxies_route_by_request_scheme() {
    let env_both = Proxies::new(Arc::new(Scripted {
        env: HashMap::from([("HTTP_PROXY", "http-env:8080"), ("HTTPS_PROXY", "https-env:8443")]),
        ..Scripted::default()
    }));
    assert_eq!(
        env_both.choose("http", "example.com", 80).as_deref(),
        Some("http://http-env:8080")
    );
    assert_eq!(
        env_both.choose("https", "example.com", 443).as_deref(),
        Some("http://https-env:8443")
    );
    assert_eq!(
        env_both.choose("ws", "example.com", 80).as_deref(),
        Some("http://http-env:8080")
    );
    assert_eq!(
        env_both.choose("wss", "example.com", 443).as_deref(),
        Some("http://https-env:8443")
    );

    let env_https_only = Proxies::new(Arc::new(Scripted {
        env: HashMap::from([("HTTPS_PROXY", "https-env:8443")]),
        ..Scripted::default()
    }));
    assert_eq!(env_https_only.choose("http", "example.com", 80), None);
    assert_eq!(
        env_https_only.choose("https", "example.com", 443).as_deref(),
        Some("http://https-env:8443")
    );

    let os_both = Proxies::new(Arc::new(Scripted {
        os: os(Some("http=a:1;https=b:2"), None, None, false),
        ..Scripted::default()
    }));
    assert_eq!(
        os_both.choose("http", "example.com", 80).as_deref(),
        Some("http://a:1")
    );
    assert_eq!(
        os_both.choose("https", "example.com", 443).as_deref(),
        Some("http://b:2")
    );

    let os_http_only = Proxies::new(Arc::new(Scripted {
        os: os(Some("http=a:1"), None, None, false),
        ..Scripted::default()
    }));
    assert_eq!(
        os_http_only.choose("http", "example.com", 80).as_deref(),
        Some("http://a:1")
    );
    assert_eq!(os_http_only.choose("https", "example.com", 443), None);

    let os_http_and_socks = Proxies::new(Arc::new(Scripted {
        os: os(Some("http=a:1;socks=c:3"), None, None, false),
        ..Scripted::default()
    }));
    assert_eq!(
        os_http_and_socks.choose("http", "example.com", 80).as_deref(),
        Some("http://a:1")
    );
    assert_eq!(
        os_http_and_socks.choose("https", "example.com", 443).as_deref(),
        Some("socks5h://c:3")
    );
}

#[test]
fn pac_evaluates_websocket_schemes_as_http_without_poisoning_failures() {
    struct StrictWinHttpPac {
        seen: Mutex<Vec<String>>,
    }

    impl SystemSource for StrictWinHttpPac {
        fn environment(&self, _: &str) -> Option<String> {
            None
        }

        fn detect(&self) -> OsProxy {
            OsProxy {
                script: Some("http://wpad/proxy.pac".into()),
                ..OsProxy::default()
            }
        }

        fn evaluate(&self, _: &PacSource, url: &str) -> Option<String> {
            self.seen.lock().unwrap().push(url.to_owned());
            if url.starts_with("http://") {
                Some("PROXY ws-http:8080".into())
            } else if url.starts_with("https://") {
                Some("PROXY wss-https:8443".into())
            } else {
                None
            }
        }
    }

    let source = Arc::new(StrictWinHttpPac {
        seen: Mutex::new(Vec::new()),
    });
    let proxies = Proxies::new(Arc::clone(&source) as _);
    assert_eq!(
        proxies.choose("ws", "chat.example.com", 80).as_deref(),
        Some("http://ws-http:8080")
    );
    assert_eq!(
        proxies.choose("wss", "chat.example.com", 443).as_deref(),
        Some("http://wss-https:8443")
    );
    assert_eq!(
        proxies.choose("https", "api.example.com", 443).as_deref(),
        Some("http://wss-https:8443")
    );
    assert_eq!(
        *source.seen.lock().unwrap(),
        [
            "http://chat.example.com:80/",
            "https://chat.example.com:443/",
            "https://api.example.com:443/",
        ]
    );
}
