use app_kernel::Preferences;
use app_kit::{Lang, form::Value};
use gpui::{Role, TestAppContext, VisualTestContext};
use std::sync::{Arc, Mutex};

use super::{
    lock,
    source::Said,
    window::{has, press, show, wait},
};
use crate::{
    Desk, Proxy, ProxyMode, ProxyPassword, ProxyRoute, ProxyScheme, Source, Target, Word,
    pages::{CHANGED, NETWORK},
    proxy::{Draft, sections},
};

fn text(value: &str) -> Value {
    Value::Text(value.to_owned().into())
}

fn draft(host: &str, port: &str) -> Draft {
    let mut draft = Draft::default();
    for (key, value) in [
        ("proxy/mode", "manual"),
        ("proxy/host", host),
        ("proxy/port", port),
    ] {
        assert!(draft.take(key, &text(value)), "{key}");
    }
    draft
}

fn server(host: &str, port: u16, scheme: ProxyScheme) -> Proxy {
    Proxy {
        mode: ProxyMode::Manual,
        scheme,
        host: host.into(),
        port: Some(port),
        ..Proxy::default()
    }
}

#[test]
fn a_pasted_link_is_taken_apart_and_its_account_is_dropped() {
    let good = [
        (" 127.0.0.1 ", "7890", "127.0.0.1", 7890, ProxyScheme::Http),
        ("proxy.corp:8080", "", "proxy.corp", 8080, ProxyScheme::Http),
        ("proxy.corp:8080", "81", "proxy.corp", 81, ProxyScheme::Http),
        (
            "socks5://bob:p%40ss@10.0.0.1:1080/",
            "",
            "10.0.0.1",
            1080,
            ProxyScheme::Socks5,
        ),
        (
            "https://proxy.corp:443",
            "",
            "proxy.corp",
            443,
            ProxyScheme::Https,
        ),
        (
            "https://127.0.0.1:7890",
            "",
            "127.0.0.1",
            7890,
            ProxyScheme::Http,
        ),
        ("HTTP://[::1]:3128", "", "::1", 3128, ProxyScheme::Http),
        ("fe80::1", "3128", "fe80::1", 3128, ProxyScheme::Http),
    ];
    for (typed, port, host, number, scheme) in good {
        let made = draft(typed, port).checked();
        assert_eq!(made, Ok(server(host, number, scheme)), "{typed}");
    }
}

#[test]
fn what_makes_no_sense_is_refused_by_name() {
    let bad = [
        ("", "80", Word::BadProxyHost),
        ("two words", "80", Word::BadProxyHost),
        ("ftp://a", "80", Word::BadProxyHost),
        ("a:b:c", "80", Word::BadProxyHost),
        ("a", "", Word::BadProxyPort),
        ("a", "0", Word::BadProxyPort),
        ("a", "70000", Word::BadProxyPort),
        ("a:port", "", Word::BadProxyPort),
    ];
    for (host, port, why) in bad {
        assert_eq!(draft(host, port).checked(), Err(why), "{host}:{port}");
    }
}

#[test]
fn a_proxy_behind_https_is_never_spoken_to_in_the_open() {
    let mut draft = draft("https://proxy.corp:443", "");
    assert!(draft.take("proxy/username", &text("bob")));
    let made = draft.checked().unwrap();
    let ProxyRoute::Manual { url, .. } = made.route(Some("pw")) else {
        panic!()
    };
    assert_eq!(url, "https://bob:pw@proxy.corp:443");
    assert!(draft.take("proxy/host", &text("127.0.0.1")));
    assert!(draft.take("proxy/scheme", &text("https")));
    assert!(draft.take("proxy/port", &text("8443")));
    assert_eq!(draft.checked().unwrap().scheme, ProxyScheme::Https);
}

#[test]
fn the_network_is_given_one_address_with_the_account_escaped() {
    let mut proxy = Proxy {
        username: "corp\\bob".into(),
        bypass: "*.corp".into(),
        ..server("::1", 1080, ProxyScheme::Socks5)
    };
    let url = |route: ProxyRoute| match route {
        ProxyRoute::Manual { url, bypass } => Some((url, bypass)),
        _ => None,
    };
    let bypass = "*.corp".to_owned();
    let with = "socks5://corp%5Cbob:p%40s%3As@[::1]:1080".to_owned();
    assert_eq!(
        url(proxy.route(Some("p@s:s"))),
        Some((with, bypass.clone()))
    );
    let without = "socks5://corp%5Cbob@[::1]:1080".to_owned();
    assert_eq!(url(proxy.route(None)), Some((without, bypass.clone())));
    proxy.username.clear();
    let bare = "socks5://[::1]:1080".to_owned();
    assert_eq!(url(proxy.route(Some("left"))), Some((bare, bypass)));
    proxy.host.clear();
    assert!(proxy.route(None) == ProxyRoute::System);
    proxy.mode = ProxyMode::Direct;
    assert!(proxy.route(None) == ProxyRoute::Direct);
}

#[test]
fn the_server_is_asked_for_only_when_it_is_typed_by_hand() {
    let count = |draft: &Draft| {
        let made = sections(&Proxy::default(), draft, Some(false), Lang::Zh);
        made.iter()
            .map(|section| section.fields.len())
            .sum::<usize>()
    };
    assert_eq!(count(&Draft::default()), 1);
    assert_eq!(count(&draft("a", "1")), 8);
}

#[test]
fn a_user_name_without_a_password_asks_for_it_again() {
    let asks = |username: &str, has: Option<bool>| {
        let kept = Proxy {
            username: username.into(),
            ..server("a", 1, ProxyScheme::Http)
        };
        let made = sections(&kept, &Draft::of(&kept), has, Lang::Zh);
        let mut fields = made.iter().flat_map(|section| &section.fields);
        fields.any(|field| field.help.contains("重新填一次"))
    };
    assert!(asks("me", Some(false)));
    assert!(!asks("me", Some(true)));
    assert!(!asks("me", None));
    assert!(!asks("", Some(false)));
}

#[derive(Default)]
struct Kept(Mutex<Option<String>>);

impl ProxyPassword for Kept {
    fn is_kept(&self) -> bool {
        lock(&self.0).is_some()
    }

    fn keep(&self, password: Option<&str>) -> Result<(), String> {
        *lock(&self.0) = password.map(str::to_owned);
        Ok(())
    }
}

#[test]
fn the_password_never_reaches_the_file_and_the_old_shape_is_read() {
    let path = std::env::temp_dir().join(format!("fuyu-proxy-{}.json", std::process::id()));
    std::fs::write(
        &path,
        r#"{"proxy":{"mode":"manual","scheme":"socks5","host":"a","port":1,"username":"u"}}"#,
    )
    .unwrap();
    let (kept, trouble) = Preferences::open(path.clone());
    assert!(trouble.is_none());
    let desk = Desk::new(kept);
    assert_eq!(desk.facts().proxy_password, None);
    assert!(desk.set_proxy_password(Some("hunter2")).is_err());
    let password = Arc::new(Kept::default());
    desk.passwords_ready(password);
    let old = Proxy {
        username: "u".into(),
        ..server("a", 1, ProxyScheme::Socks5)
    };
    assert_eq!(desk.proxy(), (old.clone(), None));
    desk.set_proxy_password(Some("hunter2")).unwrap();
    desk.set_proxy(&Proxy {
        port: Some(2),
        ..old
    })
    .unwrap();
    assert_eq!(desk.facts().proxy_password, Some(true));
    let written = std::fs::read_to_string(&path).unwrap();
    let _ = std::fs::remove_file(&path);
    assert!(written.contains("socks5") && !written.contains("hunter2"));
}

fn type_in(cx: &mut VisualTestContext, name: &str, words: &str) {
    press(cx, Role::TextInput, name);
    cx.simulate_input(words);
}

#[gpui::test]
fn a_server_is_used_only_after_it_was_saved(cx: &mut TestAppContext) {
    let (told, _, cx) = show(cx, Target::Page(NETWORK), 980.0);
    cx.update(|window, _| window.activate_window());
    press(cx, Role::RadioButton, "Manual");
    assert!(told.take().is_empty());
    press(cx, Role::Button, "Save and use");
    let missing = format!("Not saved: {}", Word::BadProxyHost.text(Lang::En));
    assert!(has(cx, &missing));
    wait(cx);
    type_in(cx, "Host", "127.0.0.1");
    type_in(cx, "Port", "7890");
    press(cx, Role::PasswordInput, "Password");
    cx.simulate_input("hunter2");
    cx.run_until_parked();
    assert!(told.take().is_empty());
    cx.simulate_keystrokes("enter");
    cx.run_until_parked();
    assert_eq!(told.take(), [Said::ProxyPassword(Some("hunter2".into()))]);
    press(cx, Role::PasswordInput, "Password");
    cx.simulate_input("unconfirmed");
    press(cx, Role::Button, "Save and use");
    let wanted = server("127.0.0.1", 7890, ProxyScheme::Http);
    assert_eq!(told.take(), [Said::Proxy(wanted.clone())]);
    press(cx, Role::RadioButton, "No proxy");
    let off = Proxy {
        mode: ProxyMode::Direct,
        ..wanted
    };
    assert_eq!(told.take(), [Said::Proxy(off)]);
}

#[gpui::test]
fn what_was_not_saved_is_forgotten_on_another_page(cx: &mut TestAppContext) {
    let (told, shown, cx) = show(cx, Target::Page(NETWORK), 980.0);
    press(cx, Role::RadioButton, "Manual");
    press(cx, Role::Tab, "Home");
    press(cx, Role::Tab, "Changed by me");
    assert_eq!(shown.read_with(cx, |shown, _| shown.page()), CHANGED);
    assert!(has(cx, "Everything is at its default"));
    assert!(told.take().is_empty());
}
