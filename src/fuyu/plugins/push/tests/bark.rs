use std::future::Future;
use std::pin::pin;
use std::sync::Arc;
use std::task::{Context, Poll, Waker};

use fuyu_plugin::fake::Fake;
use fuyu_plugin::{Point, Surface};
use fuyu_system_base::timer::{FakeTimer, TimerV1};
use fuyu_system_legacy::{FakeLegacy, LegacyV1};
use fuyu_system_machine::power::{FakePower, PowerV1};
use fuyu_system_machine::secrets::{FakeSecrets, SecretsV1};
use fuyu_system_net::net::{Chunk, FakeNet, NetV1, Part, ProxyChoice, Validators};
use push::bark::{
    BarkError, MAX_FIELD_CHARS, PUSH_GROUP, SECRET_NAME, delete_key, has_key, normalize_key,
    push_body, push_url, save_key, validate_key,
};
use push::{Push, SETTINGS_PAGE, StatusNote};
use serde_json::{Value, json};

const CARGO: &str = include_str!("../Cargo.toml");

fn now<T>(future: impl Future<Output = T>) -> T {
    match pin!(future).poll(&mut Context::from_waker(Waker::noop())) {
        Poll::Ready(value) => value,
        Poll::Pending => panic!("fake service must resolve immediately"),
    }
}

fn head(status: u16) -> Chunk {
    Chunk::Head {
        status,
        url: String::new(),
        headers: Vec::new(),
        not_modified: false,
        validators: Validators::default(),
    }
}

fn reply(status: u16, body: &str) -> Vec<Chunk> {
    vec![
        head(status),
        Chunk::Text { text: body.to_owned() },
        Chunk::End { bytes: body.len() as u64 },
    ]
}

fn build_fake(net: Arc<FakeNet>, secrets: Arc<FakeSecrets>, server: &str) -> Fake<Push> {
    Fake::<Push>::new()
        .manifest(CARGO)
        .at(1_800_000_000_000)
        .setting("enabled", true)
        .setting("server", server)
        .serve::<NetV1>(net)
        .serve::<SecretsV1>(secrets)
        .serve::<PowerV1>(Arc::new(FakePower::default()))
        .serve::<TimerV1>(Arc::new(FakeTimer::default()))
        .serve::<LegacyV1>(Arc::new(FakeLegacy::default()))
        .start()
}

#[test]
fn push_url_defaults_and_validates_self_hosted_servers() {
    assert_eq!(push_url("").unwrap(), "https://api.day.app/push");
    assert_eq!(push_url("   ").unwrap(), "https://api.day.app/push");
    assert_eq!(push_url("http://192.168.1.5:8080/ ").unwrap(), "http://192.168.1.5:8080/push");
    assert_eq!(push_url("HTTPS://bark.example.com/sub/").unwrap(), "https://bark.example.com/sub/push");
    assert_eq!(push_url("http://[::1]:8080/").unwrap(), "http://[::1]:8080/push");
    assert_eq!(
        push_url("https://user:pass@bark.example.com:8443/sub/").unwrap(),
        "https://user:pass@bark.example.com:8443/sub/push"
    );
    assert_eq!(push_url("ftp://x").unwrap_err(), BarkError::Scheme);
    assert_eq!(push_url("ftp://x").unwrap_err().code(), "bark.scheme");
    assert_eq!(push_url("not a url").unwrap_err(), BarkError::Server);
    assert_eq!(push_url("not a url").unwrap_err().code(), "bark.server");
    assert_eq!(push_url("https://").unwrap_err(), BarkError::Server);
    assert_eq!(push_url("https://bad host/a").unwrap_err(), BarkError::Server);
    assert_eq!(push_url("https://api.day.app:99999").unwrap_err(), BarkError::Server);
    assert_eq!(push_url("https://api.day.app?foo=1").unwrap_err(), BarkError::Server);
    assert_eq!(push_url("https://@api.day.app").unwrap_err(), BarkError::Server);
    assert_eq!(push_url("https://a@b@api.day.app").unwrap_err(), BarkError::Server);
    assert_eq!(push_url(r"https://api.day.app\sub").unwrap_err(), BarkError::Server);
}

#[test]
fn normalize_key_accepts_bare_key_or_bark_url_and_rejects_bad_input() {
    assert_eq!(normalize_key(" abcDEF123_- ").as_deref(), Some("abcDEF123_-"));
    assert_eq!(
        normalize_key("https://api.day.app/abcDEF123/这里改成你自己的推送内容").as_deref(),
        Some("abcDEF123")
    );
    assert_eq!(normalize_key("https://api.day.app/abcDEF123?group=test").as_deref(), Some("abcDEF123"));
    assert_eq!(normalize_key("https://api.day.app/"), None);
    assert_eq!(normalize_key("has space"), None);
    assert_eq!(normalize_key(""), None);
    assert_eq!(normalize_key(&"a".repeat(129)), None);
    assert_eq!(normalize_key(&"a".repeat(128)).as_deref(), Some("a".repeat(128).as_str()));
    assert_eq!(validate_key("bad key!").unwrap_err(), BarkError::Key);
    assert_eq!(validate_key("bad key!").unwrap_err().code(), "bark.key");
}

#[test]
fn push_body_truncates_fields_to_300_chars_and_keeps_group() {
    let long_title = "标".repeat(500);
    let long_body = "正".repeat(420);
    let body = push_body("devKey1", &long_title, &long_body, PUSH_GROUP);
    assert_eq!(body["title"].as_str().unwrap().chars().count(), MAX_FIELD_CHARS);
    assert_eq!(body["body"].as_str().unwrap().chars().count(), MAX_FIELD_CHARS);
    assert_eq!(body["device_key"], "devKey1");
    assert_eq!(body["group"], PUSH_GROUP);
}

#[test]
fn send_reports_no_key_and_invalid_server_before_network() {
    let page = Surface::new(Point::Settings, SETTINGS_PAGE);

    let net = Arc::new(FakeNet::default());
    let secrets = Arc::new(FakeSecrets::default());
    let mut no_key = build_fake(net.clone(), secrets, "");
    no_key.fill(&page, "test", Value::Null);
    assert_eq!(no_key.plugin().status, Some(StatusNote::Error(BarkError::NoKey)));
    assert!(net.asked().is_empty());

    let net = Arc::new(FakeNet::default());
    let secrets = Arc::new(FakeSecrets::default());
    secrets.put("test-plugin", SECRET_NAME, "validKey123");
    let mut bad_scheme = build_fake(net.clone(), secrets.clone(), "ftp://bad");
    bad_scheme.fill(&page, "test", Value::Null);
    assert_eq!(bad_scheme.plugin().status, Some(StatusNote::Error(BarkError::Scheme)));
    assert!(net.asked().is_empty());

    let net = Arc::new(FakeNet::default());
    let mut bad_server = build_fake(net.clone(), secrets, "not a url");
    bad_server.fill(&page, "test", Value::Null);
    assert_eq!(bad_server.plugin().status, Some(StatusNote::Error(BarkError::Server)));
    assert!(net.asked().is_empty());
}

#[test]
fn send_with_plugin_caller_uses_fake_net_and_classifies_bark_errors() {
    let net = Arc::new(FakeNet::default());
    let secrets = Arc::new(FakeSecrets::default());
    secrets.put("test-plugin", SECRET_NAME, "SECRET_DEVICE_KEY_999");

    net.answer(reply(200, r#"{"code":200,"message":"success"}"#));
    let mut fake = build_fake(net.clone(), secrets, "");

    let page = Surface::new(Point::Settings, SETTINGS_PAGE);
    fake.fill(&page, "test", Value::Null);
    let asked = net.asked();
    assert_eq!(asked.len(), 1);
    assert_eq!(asked[0].method, "POST");
    assert_eq!(asked[0].url, "https://api.day.app/push");
    assert_eq!(asked[0].proxy, ProxyChoice::User);
    assert_eq!(asked[0].total_timeout_ms, 10_000);
    let Part::Text { text } = &asked[0].body[0] else { panic!("expected text body") };
    let parsed: Value = serde_json::from_str(text).unwrap();
    assert_eq!(parsed["device_key"], "SECRET_DEVICE_KEY_999");
    assert_eq!(parsed["group"], "Fuyu");
    assert_eq!(fake.plugin().status, Some(StatusNote::TestSent));

    net.answer(reply(400, &json!({ "code": 400, "message": "failed to get device token: SECRET_DEVICE_KEY_999" }).to_string()));
    fake.fill(&page, "test", Value::Null);
    assert_eq!(fake.plugin().status, Some(StatusNote::Error(BarkError::UnknownKey)));
    let tree = serde_json::to_string(&fake.render(&page)).unwrap();
    assert!(!tree.contains("SECRET_DEVICE_KEY_999"), "key leaked into UI tree: {tree}");

    let mut multi_mb_chunks = vec![head(502)];
    let piece = "x".repeat(512 * 1024);
    for _ in 0..8 {
        multi_mb_chunks.push(Chunk::Text { text: piece.clone() });
    }
    multi_mb_chunks.push(Chunk::End { bytes: 4 * 1024 * 1024 });
    net.answer(multi_mb_chunks);
    fake.fill(&page, "test", Value::Null);
    assert_eq!(fake.plugin().status, Some(StatusNote::Error(BarkError::Status(502))));

    fake.fill(&page, "test", Value::Null);
    assert_eq!(fake.plugin().status, Some(StatusNote::Error(BarkError::Unreachable)));

    let saved_state = fake.stop().to_string();
    assert!(!saved_state.contains("SECRET_DEVICE_KEY_999"), "key leaked into saved state: {saved_state}");
}

#[test]
fn secret_helpers_reject_unreadable_store_and_bad_keys() {
    let secrets = Arc::new(FakeSecrets::default());
    secrets.set_unreadable(true);
    assert_eq!(now(has_key(secrets.clone())).unwrap_err(), BarkError::KeyStore);
    assert_eq!(now(save_key(secrets.clone(), "abc123".into())).unwrap_err(), BarkError::KeyStore);
    assert_eq!(now(delete_key(secrets.clone())).unwrap_err(), BarkError::KeyStore);
    assert_eq!(now(save_key(secrets, "has space".into())).unwrap_err(), BarkError::Key);
}
