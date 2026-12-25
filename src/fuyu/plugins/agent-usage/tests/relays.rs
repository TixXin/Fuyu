mod support;

use std::sync::{
    Arc,
    atomic::{AtomicUsize, Ordering},
};

use agent_usage::relay::{
    format_balance, newapi_balance, normalize_url, openrouter_credits, openrouter_key_left,
    parse_sub2api_input, sub2api_me_balance, sub2api_refresh_tokens, sub2api_usage_balance,
    truncate_amount,
};
use fuyu_contracts_ai::usage::Problem;
use fuyu_plugin::api::{BoxFuture, Caller, Failure, Out};
use fuyu_plugin::fake::Fake;
use fuyu_system_base::timer::{FakeTimer, TimerV1};
use fuyu_system_data::db::{DbV1, FakeDb};
use fuyu_system_data::fs::{FakeFs, FsV1, KnownDirs};
use fuyu_system_input::clipboard::{ClipboardV1, FakeClipboard};
use fuyu_system_integration::shell::{FakeShellIntegration, ShellIntegrationV1};
use fuyu_system_legacy::{FakeLegacy, LegacyV1};
use fuyu_system_machine::process::{FakeProcess, ProcessV1};
use fuyu_system_machine::secrets::{FakeSecrets, Get, List, Names, Remove, Secret, Secrets, SecretsV1, Set};
use fuyu_system_net::net::{Chunk, Net, NetV1, Request, Validators};
use serde_json::json;
use support::{CARGO, PROXY, Stage, World, printed};

const MINUTE: u64 = 60_000;

fn only(setting: &'static str) -> Stage {
    Stage::new()
        .set("claude", false)
        .set("codex", false)
        .set("antigravity", false)
        .set(setting, true)
}

#[test]
fn wallet_amounts_are_truncated_to_two_decimals_without_rounding_up() {
    assert_eq!(truncate_amount("56.8285536000000000"), "56.82");
    assert_eq!(truncate_amount("-1.239"), "-1.23");
    assert_eq!(truncate_amount("12.3"), "12.3");
    assert_eq!(truncate_amount("12"), "12");
    assert_eq!(format_balance(37.655), "37.65");
    assert_eq!(format_balance(17.875), "17.87");
    assert_eq!(format_balance(10.0 - 9.88), "0.12");
    assert_eq!(format_balance(-0.001), "0.00");
}

#[test]
fn relay_urls_and_parsers_follow_contract() {
    assert_eq!(
        normalize_url(" https://api.example.com/ ").as_deref(),
        Some("https://api.example.com")
    );
    assert_eq!(
        normalize_url("https://relay.example.com/v1/").as_deref(),
        Some("https://relay.example.com")
    );
    assert_eq!(
        normalize_url("https://sub.example.com/api/v1/").as_deref(),
        Some("https://sub.example.com")
    );
    assert_eq!(
        normalize_url("http://127.0.0.1:3000").as_deref(),
        Some("http://127.0.0.1:3000")
    );
    for bad in [
        "",
        "api.example.com",
        "ftp://example.com",
        "http://relay.example.com",
        "https://user@example.com",
        "https://example.com/?key=1",
    ] {
        assert_eq!(normalize_url(bad), None, "{bad}");
    }
    assert_eq!(
        openrouter_credits(r#"{"data":{"total_credits":25,"total_usage":7.125}}"#),
        Ok(17.875)
    );
    assert_eq!(
        openrouter_key_left(r#"{"data":{"limit_remaining":"4.5"}}"#),
        Ok(4.5)
    );
    assert_eq!(
        openrouter_key_left(r#"{"data":{"limit_remaining":null}}"#),
        Err(Problem::Forbidden)
    );
    assert_eq!(
        newapi_balance(r#"{"hard_limit_usd":50}"#, r#"{"total_usage":1234.5}"#),
        Ok(37.655)
    );
    assert_eq!(
        sub2api_me_balance(r#"{"code":0,"data":{"balance":18.759,"currency":"USD"}}"#),
        Ok((18.759, "USD".to_owned()))
    );
    assert_eq!(
        sub2api_usage_balance(r#"{"remaining":12.3,"unit":"cny"}"#),
        Ok((12.3, "CNY".to_owned()))
    );
    let (key, refresh) = parse_sub2api_input(
        r#"{"access_token":"eyJ.a.b","refresh_token":"rt-123"}"#,
        None,
    )
    .expect("parsed");
    assert_eq!((key.as_str(), refresh.as_deref()), ("eyJ.a.b", Some("rt-123")));
    let (next_key, next_refresh) =
        sub2api_refresh_tokens(r#"{"data":{"access_token":"jwt-new","refresh_token":"rt-new"}}"#)
            .expect("tokens");
    assert_eq!(next_key.as_bytes(), b"jwt-new");
    assert_eq!(next_refresh.as_ref().map(|s| s.as_bytes()), Some(b"rt-new".as_slice()));
}

#[test]
fn openrouter_reads_credits_and_falls_back_to_key_limit_truncated() {
    let stage = only("openrouter")
        .answer(
            "openrouter.ai/api/v1/credits",
            200,
            &json!({ "data": { "total_credits": 25.0, "total_usage": 7.125 } }).to_string(),
        );
    stage
        .secrets
        .put("test-plugin", "openrouter", "sk-or-FAKE-1");
    let mut world = stage.start();
    assert!(world.shows("余额 $17.87"), "{:?}", world.texts());
    let asked = world.asked();
    assert_eq!(asked.len(), 1);
    assert!(asked[0].no_redirect);
    assert_eq!(asked[0].secret_headers[0].host, "openrouter.ai");
    assert_eq!(asked[0].secret_headers[0].secret, "openrouter");
    assert!(!format!("{:?}", asked).contains("sk-or-FAKE-1"));

    let fallback_stage = only("openrouter")
        .answer("openrouter.ai/api/v1/credits", 403, "{}")
        .answer(
            "openrouter.ai/api/v1/key",
            200,
            &json!({ "data": { "limit_remaining": 4.599 } }).to_string(),
        );
    fallback_stage
        .secrets
        .put("test-plugin", "openrouter", "sk-or-FAKE-2");
    let mut fallback_world = fallback_stage.start();
    assert!(
        fallback_world.shows("余额 $4.59"),
        "{:?}",
        fallback_world.texts()
    );
}

#[test]
fn newapi_subtracts_cents_usage_and_updates_when_key_changes() {
    let mut world = only("newapi")
        .answer(
            "billing/subscription",
            200,
            &json!({ "hard_limit_usd": 50.0 }).to_string(),
        )
        .answer(
            "billing/usage",
            200,
            &json!({ "total_usage": 1234.5 }).to_string(),
        )
        .start();
    assert!(world.shows("还没有配置 API Key"), "{:?}", world.texts());

    world
        .fake
        .fill(&World::page(), "newapi.url", "https://relay.example.com/v1/");
    world
        .fake
        .fill(&World::page(), "newapi", "sk-newapi-FAKE-1");
    assert!(world.shows("余额 $37.65"), "{:?}", world.texts());
    let state = serde_json::to_string(&world.fake.saved()).expect("state");
    assert!(!state.contains("sk-newapi-FAKE-1"));

    world.click_row("newapi.forget");
    assert!(
        !world.shows("$37.65") && world.shows("还没有配置 API Key"),
        "{:?}",
        world.texts()
    );
}

#[test]
fn a_saved_key_is_not_carried_to_another_host() {
    let mut world = only("newapi").answer("billing/", 401, "").start();
    world.fake.fill(&World::page(), "newapi.url", "https://relay.example.com");
    world.fake.fill(&World::page(), "newapi", "sk-newapi-FAKE-1");
    world.fake.fill(&World::page(), "newapi.url", "https://relay.example.com/v1");
    assert_eq!(futures_secret(&world.stage.secrets, "newapi").as_deref(), Some("sk-newapi-FAKE-1"));
    let asked = world.urls().len();
    world.fake.fill(&World::page(), "newapi.url", "https://other.example.com");
    assert_eq!(futures_secret(&world.stage.secrets, "newapi"), None);
    assert_eq!(world.urls().len(), asked);
    let tree = serde_json::to_string(&world.fake.render(&World::page())).expect("tree");
    assert!(tree.contains("请重新填"), "{tree}");
}

#[test]
fn a_new_sub2api_key_does_not_keep_the_old_refresh_token() {
    let mut world = only("sub2api").start();
    world.fake.fill(&World::page(), "sub2api.url", "https://sub.example.com");
    world.fake.fill(&World::page(), "sub2api", r#"{"access_token":"first-FAKE","refresh_token":"first-refresh-FAKE"}"#);
    assert_eq!(futures_secret(&world.stage.secrets, "sub2api.refresh").as_deref(), Some("first-refresh-FAKE"));
    world.fake.fill(&World::page(), "sub2api", "second-FAKE");
    assert_eq!(futures_secret(&world.stage.secrets, "sub2api").as_deref(), Some("second-FAKE"));
    assert_eq!(futures_secret(&world.stage.secrets, "sub2api.refresh"), None);
}

#[test]
fn a_key_kept_for_one_address_is_not_sent_to_another_that_is_typed_later() {
    let stage = only("newapi").answer("billing/", 200, "{}");
    stage.secrets.put("test-plugin", "newapi", "sk-newapi-FAKE-1");
    stage
        .secrets
        .put("test-plugin", "newapi.origin", "relay.example.com");
    let mut world = stage.start();
    world.fake.fill(&World::page(), "newapi.url", "https://other.example.com");
    assert_eq!(futures_secret(&world.stage.secrets, "newapi"), None);
    assert_eq!(futures_secret(&world.stage.secrets, "newapi.origin"), None);
    assert!(
        world.urls().iter().all(|url| !url.contains("other.example.com")),
        "{:?}",
        world.urls()
    );
}

#[test]
fn a_key_typed_before_its_address_belongs_to_the_first_one_typed() {
    let mut world = only("newapi").answer("billing/", 401, "").start();
    world.fake.fill(&World::page(), "newapi", "sk-newapi-FAKE-1");
    assert_eq!(futures_secret(&world.stage.secrets, "newapi.origin"), None);
    assert!(world.urls().is_empty(), "{:?}", world.urls());
    world.fake.fill(&World::page(), "newapi.url", "https://relay.example.com");
    assert!(futures_secret(&world.stage.secrets, "newapi.origin").is_some());
    assert!(!world.urls().is_empty());
    world.click_row("newapi.forget");
    assert_eq!(futures_secret(&world.stage.secrets, "newapi.origin"), None);
}

struct Sub2ApiNet {
    secrets: Arc<FakeSecrets>,
    hits: AtomicUsize,
    moved_away: bool,
}

impl Net for Sub2ApiNet {
    fn request(
        &self,
        _caller: Caller,
        request: Request,
        out: Out<Chunk>,
    ) -> BoxFuture<'_, Result<(), Failure>> {
        self.hits.fetch_add(1, Ordering::SeqCst);
        let (status, body) = if request.url.ends_with("/api/v1/auth/me") {
            let current = futures_secret(&self.secrets, "sub2api");
            if current.as_deref() == Some("fresh-jwt-FAKE") {
                (200, r#"{"code":0,"data":{"balance":23.459,"currency":"USD"}}"#)
            } else {
                (401, r#"{"error":"expired"}"#)
            }
        } else if request.url.ends_with("/api/v1/auth/refresh") {
            let text = format!("{:?}", request.body);
            assert!(text.contains("old-refresh-FAKE"));
            if self.moved_away {
                drop_secret(&self.secrets, "sub2api.refresh");
                drop_secret(&self.secrets, "sub2api");
            }
            (
                200,
                r#"{"code":0,"data":{"access_token":"fresh-jwt-FAKE","refresh_token":"fresh-refresh-FAKE"}}"#,
            )
        } else {
            (404, "{}")
        };
        Box::pin(async move {
            out.send(&Chunk::Head {
                status,
                url: String::new(),
                headers: Vec::new(),
                not_modified: false,
                validators: Validators::default(),
            })?;
            out.send(&Chunk::Text {
                text: body.to_owned(),
            })
        })
    }

    fn proxy_for(
        &self,
        _caller: Caller,
        _url: String,
    ) -> BoxFuture<'_, Result<Option<String>, Failure>> {
        Box::pin(async { Ok(None) })
    }
}

fn drop_secret(secrets: &FakeSecrets, name: &str) {
    use std::future::Future;
    use std::pin::pin;
    use std::task::{Context, Poll, Waker};
    let caller = Caller::of(&Arc::from("test-plugin"));
    let gone = secrets.remove(caller, Remove { name: name.to_owned() });
    assert!(matches!(pin!(gone).poll(&mut Context::from_waker(Waker::noop())), Poll::Ready(Ok(()))));
}

fn futures_secret(secrets: &FakeSecrets, name: &str) -> Option<String> {
    use std::future::Future;
    use std::pin::pin;
    use std::task::{Context, Poll, Waker};
    let caller = Caller::of(&Arc::from("test-plugin"));
    let fut = secrets.get(
        caller,
        Get {
            name: name.to_owned(),
            plugin: None,
        },
    );
    match pin!(fut).poll(&mut Context::from_waker(Waker::noop())) {
        Poll::Ready(Ok(secret)) => Some(secret.value),
        _ => None,
    }
}

#[test]
fn sub2api_refreshes_on_401_writes_new_tokens_and_retries_auth_me() {
    let fs = Arc::new(FakeFs::default());
    fs.set_known(KnownDirs {
        home: Some("C:\\home".to_owned()),
        temp: Some("C:\\temp".to_owned()),
        ..KnownDirs::default()
    });
    let process = Arc::new(FakeProcess::default());
    process.set_output("cmd", printed(""));
    process.set_output("reg", printed(PROXY));
    let secrets = Arc::new(FakeSecrets::default());
    let net = Arc::new(Sub2ApiNet {
        secrets: secrets.clone(),
        hits: AtomicUsize::new(0),
        moved_away: false,
    });
    let mut fake = Fake::<agent_usage::Limits>::new()
        .manifest(CARGO)
        .setting("claude", false)
        .setting("codex", false)
        .setting("antigravity", false)
        .setting("sub2api", true)
        .serve::<FsV1>(fs)
        .serve::<DbV1>(Arc::new(FakeDb::default()))
        .serve::<ProcessV1>(process)
        .serve::<ShellIntegrationV1>(Arc::new(FakeShellIntegration::default()))
        .serve::<SecretsV1>(secrets.clone())
        .serve::<TimerV1>(Arc::new(FakeTimer::default()))
        .serve::<ClipboardV1>(Arc::new(FakeClipboard::default()))
        .serve::<LegacyV1>(Arc::new(FakeLegacy::default()))
        .serve::<NetV1>(net.clone())
        .start();

    let page = World::page();
    fake.fill(&page, "sub2api.url", "https://sub.example.com/api/v1/");
    fake.fill(
        &page,
        "sub2api",
        r#"{"access_token":"expired-jwt-FAKE","refresh_token":"old-refresh-FAKE"}"#,
    );

    let texts = fake.texts(&page);
    assert!(
        texts.iter().any(|text| text.contains("余额 $23.45")),
        "{texts:?}"
    );
    assert_eq!(net.hits.load(Ordering::SeqCst), 3);
    assert_eq!(
        futures_secret(&secrets, "sub2api").as_deref(),
        Some("fresh-jwt-FAKE")
    );
    assert_eq!(
        futures_secret(&secrets, "sub2api.refresh").as_deref(),
        Some("fresh-refresh-FAKE")
    );
    let saved = serde_json::to_string(&fake.saved()).expect("saved");
    assert!(!saved.contains("fresh-jwt-FAKE") && !saved.contains("fresh-refresh-FAKE"));
}

#[test]
fn sub2api_refresh_follows_the_login_still_in_use() {
    let fs = Arc::new(FakeFs::default());
    fs.set_known(KnownDirs {
        home: Some("C:\\home".to_owned()),
        temp: Some("C:\\temp".to_owned()),
        ..KnownDirs::default()
    });
    let process = Arc::new(FakeProcess::default());
    process.set_output("cmd", printed(""));
    process.set_output("reg", printed(PROXY));
    let secrets = Arc::new(FakeSecrets::default());
    let net = Arc::new(Sub2ApiNet {
        secrets: secrets.clone(),
        hits: AtomicUsize::new(0),
        moved_away: true,
    });
    let mut fake = Fake::<agent_usage::Limits>::new()
        .manifest(CARGO)
        .setting("claude", false)
        .setting("codex", false)
        .setting("antigravity", false)
        .setting("sub2api", true)
        .serve::<FsV1>(fs)
        .serve::<DbV1>(Arc::new(FakeDb::default()))
        .serve::<ProcessV1>(process)
        .serve::<ShellIntegrationV1>(Arc::new(FakeShellIntegration::default()))
        .serve::<SecretsV1>(secrets.clone())
        .serve::<TimerV1>(Arc::new(FakeTimer::default()))
        .serve::<ClipboardV1>(Arc::new(FakeClipboard::default()))
        .serve::<LegacyV1>(Arc::new(FakeLegacy::default()))
        .serve::<NetV1>(net.clone())
        .start();

    let page = World::page();
    fake.fill(&page, "sub2api.url", "https://sub.example.com/api/v1/");
    fake.fill(
        &page,
        "sub2api",
        r#"{"access_token":"expired-jwt-FAKE","refresh_token":"old-refresh-FAKE"}"#,
    );

    fake.texts(&page);
    assert_eq!(net.hits.load(Ordering::SeqCst), 2);
    assert_eq!(futures_secret(&secrets, "sub2api"), None);
    assert_eq!(futures_secret(&secrets, "sub2api.refresh"), None);
}

#[test]
fn sub2api_falls_back_to_v1_usage_without_refresh_token() {
    let mut world = only("sub2api")
        .answer("/api/v1/auth/me", 401, r#"{"error":"jwt required"}"#)
        .answer("/v1/usage", 200, r#"{"remaining":88.599,"unit":"USD"}"#)
        .start();
    world
        .fake
        .fill(&World::page(), "sub2api.url", "https://sub.example.com");
    world.fake.fill(&World::page(), "sub2api", "sk-sub-FAKE");
    assert!(world.shows("余额 $88.59"), "{:?}", world.texts());
}

struct CountingSecrets {
    inner: FakeSecrets,
    lists: AtomicUsize,
}

impl Secrets for CountingSecrets {
    fn get(&self, caller: Caller, request: Get) -> BoxFuture<'_, Result<Secret, Failure>> {
        self.inner.get(caller, request)
    }

    fn set(&self, caller: Caller, request: Set) -> BoxFuture<'_, Result<(), Failure>> {
        self.inner.set(caller, request)
    }

    fn remove(&self, caller: Caller, request: Remove) -> BoxFuture<'_, Result<(), Failure>> {
        self.inner.remove(caller, request)
    }

    fn list(&self, caller: Caller, request: List) -> BoxFuture<'_, Result<Names, Failure>> {
        self.lists.fetch_add(1, Ordering::SeqCst);
        self.inner.list(caller, request)
    }
}

#[test]
fn missing_relay_key_is_remembered_for_five_minutes_without_rechecking_secrets() {
    let fs = Arc::new(FakeFs::default());
    fs.set_known(KnownDirs {
        home: Some("C:\\home".to_owned()),
        temp: Some("C:\\temp".to_owned()),
        ..KnownDirs::default()
    });
    let process = Arc::new(FakeProcess::default());
    process.set_output("cmd", printed(""));
    process.set_output("reg", printed(PROXY));
    let secrets = Arc::new(CountingSecrets {
        inner: FakeSecrets::default(),
        lists: AtomicUsize::new(0),
    });
    let mut fake = Fake::<agent_usage::Limits>::new()
        .manifest(CARGO)
        .setting("claude", false)
        .setting("codex", false)
        .setting("antigravity", false)
        .setting("openrouter", true)
        .serve::<FsV1>(fs)
        .serve::<DbV1>(Arc::new(FakeDb::default()))
        .serve::<ProcessV1>(process)
        .serve::<ShellIntegrationV1>(Arc::new(FakeShellIntegration::default()))
        .serve::<SecretsV1>(secrets.clone())
        .serve::<TimerV1>(Arc::new(FakeTimer::default()))
        .serve::<ClipboardV1>(Arc::new(FakeClipboard::default()))
        .serve::<LegacyV1>(Arc::new(FakeLegacy::default()))
        .serve::<NetV1>(Arc::new(support::Web::default()))
        .start();

    assert_eq!(secrets.lists.load(Ordering::SeqCst), 1);
    fake.pass(MINUTE);
    let at = i64::try_from(fake.now()).expect("time");
    fake.emit(
        TimerV1::due(),
        &fuyu_system_base::timer::Due {
            id: "tick".to_owned(),
            seq: 1,
            due_ms: at,
            fired_ms: at,
            missed: false,
        },
    );
    assert_eq!(secrets.lists.load(Ordering::SeqCst), 1);
    fake.pass(4 * MINUTE);
    let at = i64::try_from(fake.now()).expect("time");
    fake.emit(
        TimerV1::due(),
        &fuyu_system_base::timer::Due {
            id: "tick".to_owned(),
            seq: 2,
            due_ms: at,
            fired_ms: at,
            missed: false,
        },
    );
    assert_eq!(secrets.lists.load(Ordering::SeqCst), 2);
}

#[test]
fn an_old_relay_login_is_taken_apart_before_anything_is_sent() {
    let stage = only("newapi").answer("billing/", 401, "");
    stage.secrets.put(
        "test-plugin",
        "newapi",
        r#"{"key":"sk-newapi-FAKE-1","url":"https://relay.example.com/v1/"}"#,
    );
    stage.secrets.put(
        "test-plugin",
        "sub2api",
        r#"{"key":"jwt-FAKE","url":"https://sub.example.com","refresh_token":"rt-FAKE"}"#,
    );
    stage.secrets.put("test-plugin", "openrouter", r#"{"token":"#);
    let legacy = stage.legacy.clone();
    let world = stage.start();
    let secret = |name: &str| futures_secret(&world.stage.secrets, name);
    assert_eq!(secret("newapi").as_deref(), Some("sk-newapi-FAKE-1"));
    assert_eq!(secret("newapi.origin").as_deref(), Some("relay.example.com"));
    assert_eq!(secret("sub2api").as_deref(), Some("jwt-FAKE"));
    assert_eq!(secret("sub2api.refresh").as_deref(), Some("rt-FAKE"));
    assert_eq!(secret("openrouter"), None);
    assert_eq!(legacy.carried()["newapi"], true);
    assert_eq!(legacy.carried()["sub2api"], true);
    assert!(!legacy.carried().contains_key("openrouter"));
    let state = serde_json::to_string(&world.fake.saved()).expect("state");
    assert!(state.contains("https://relay.example.com"), "{state}");
    for marker in ["sk-newapi-FAKE-1", "jwt-FAKE", "rt-FAKE"] {
        assert!(!state.contains(marker), "{marker}");
    }
}

#[test]
fn old_keys_are_asked_for_only_once() {
    let stage = only("newapi").state(json!({ "keys_taken": true }));
    let legacy = stage.legacy.clone();
    let _world = stage.start();
    assert_eq!(legacy.asked(), 0);
}
