use std::{
    collections::HashMap,
    sync::{
        Arc, Mutex,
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
