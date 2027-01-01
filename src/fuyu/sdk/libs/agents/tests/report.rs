use fuyu_contracts_agents::harness::HarnessV1;
use fuyu_libs_agents::{Desk, Found, Harness, HookContext, Uninstall};
use fuyu_plugin::{Movable, Texts, fake::Fake};

#[derive(Default)]
struct Demo;

impl Harness for Demo {
    const AGENT: &'static str = "demo";
    const CHANNELS: &'static [&'static str] = &[];
    const CONFIG_ENV: &'static str = "CONFIG";
    const TEXT: Texts = Texts::NONE;
    const APPROVES: bool = false;

    fn name(_: &str) -> &'static str {
        "Demo"
    }

    fn path(_: &str, _: &str, _: &str) -> String {
        String::new()
    }

    fn check(_: HookContext) -> impl Future<Output = Found> + Movable + 'static {
        std::future::ready(Found::Missing)
    }

    fn install(_: HookContext) -> impl Future<Output = Result<Vec<String>, String>> + Movable + 'static {
        std::future::ready(Ok(Vec::new()))
    }

    fn uninstall(_: Uninstall) -> impl Future<Output = Result<(), String>> + Movable + 'static {
        std::future::ready(Ok(()))
    }
}

fn call(host: &Fake<Desk<Demo>>, method: &str) -> u64 {
    host.calls().iter().find(|c| c.method == method).unwrap().id
}

#[test]
fn failed_reports_are_resent_after_waiting_without_a_second_wanted_event() {
    let mut host = Fake::<Desk<Demo>>::new().strict().start();
    assert_eq!(host.emit(HarnessV1::wanted(), &()), 1);
    for method in ["put", "approvals"] {
        let id = call(&host, method);
        host.fail(id, "not-ready", "offline");
        assert!(!host.calls().iter().any(|c| c.method == method));
        let wait = call(&host, "wait");
        assert_eq!(host.calls().iter().find(|c| c.id == wait).unwrap().body["millis"], 5_000);
        host.pass(5_000);
        host.reply(wait, &());
        let retry = call(&host, method);
        assert_ne!(id, retry);
        host.reply(retry, &());
    }
    host.change_settings(Default::default());
    assert!(!host.calls().iter().any(|c| matches!(c.method.as_str(), "put" | "approvals" | "wait")));
}

const OWN_WORDS: &str = r#"
[trail]
confirm = "{name} confirm"
waiting = "waiting"
working = "working {count}"
[banner]
tool = "{tool} {folder} {name}"
more = "more {count}"
[card]
tool = "{tool} {name}"
handBack = "back"
deny = "deny"
allow = "allow"
truncated = "truncated"
scroll = "scroll {count}"
byPhone = "{phone} allowed {tool}"
expired = "expired"
refused = "refused"
away = "away"
notUser = "notUser"
[approve]
label = "approve"
on = "on"
off = "off"
[hooks]
checking = "checking"
missing = "missing"
install = "install"
[sessions]
title = "sessions"
empty = "empty"
emptyHint = "hint"
"#;

#[derive(Default)]
struct OwnDemo;

impl Harness for OwnDemo {
    const AGENT: &'static str = "opencode";
    const AGENTS: &'static [&'static str] = &["opencode", "mimo"];
    const CHANNELS: &'static [&'static str] = &["approval"];
    const CONFIG_ENV: &'static str = "XDG_CONFIG_HOME";
    const TEXT: Texts = Texts { zh: OWN_WORDS, en: OWN_WORDS };
    const OWN_ANSWERS: bool = true;

    fn name(_: &str) -> &'static str {
        "OwnDemo"
    }

    fn path(_: &str, _: &str, _: &str) -> String {
        String::new()
    }

    fn check(_: HookContext) -> impl Future<Output = Found> + Movable + 'static {
        std::future::ready(Found::Missing)
    }

    fn install(_: HookContext) -> impl Future<Output = Result<Vec<String>, String>> + Movable + 'static {
        std::future::ready(Ok(Vec::new()))
    }

    fn uninstall(_: Uninstall) -> impl Future<Output = Result<(), String>> + Movable + 'static {
        std::future::ready(Ok(()))
    }
}

#[test]
fn own_answers_allow_from_phone_uses_relay_allow_and_respects_phone_body_limit() {
    use std::sync::Arc;
    use fuyu_contracts_agents::{
        approvals::{Approval, Decide, Verdict},
        harness::{Answered, Rules},
    };
    use fuyu_system_data::fs::{FakeFs, FsV1};
    use fuyu_system_legacy::{FakeLegacy, LegacyV1};
    use fuyu_system_relay::{Asked, FakeRelay, Gone, RelayV1, Reply};
    use serde_json::json;

    let relay = Arc::new(FakeRelay::default());
    let mut host = Fake::<Desk<OwnDemo>>::new()
        .serve::<RelayV1>(relay.clone())
        .serve::<FsV1>(Arc::new(FakeFs::default()))
        .serve::<LegacyV1>(Arc::new(FakeLegacy::default()))
        .start();

    assert_eq!(host.emit(HarnessV1::rules(), &Rules::new(true)), 1);
    let ask = |host: &mut Fake<Desk<OwnDemo>>, id: &str, agent: &str, body: String| {
        let asked = Asked::new()
            .with_id(id.to_owned())
            .with_channel("approval".to_owned())
            .with_args(vec![agent.to_owned()])
            .with_body(body)
            .with_digest(format!("d-{id}"));
        assert_eq!(host.emit(RelayV1::asked(), &asked), 1);
    };
    let latest_cards = |host: &Fake<Desk<OwnDemo>>| -> Vec<Approval> {
        let last = host.calls().iter().rfind(|c| c.method == "approvals").unwrap();
        serde_json::from_value(last.body["approvals"].clone()).unwrap()
    };

    let small = json!({ "session_id": "s", "tool_name": "Bash", "tool_input": { "command": "ls" } }).to_string();
    ask(&mut host, "0", "opencode", small.clone());
    assert!(latest_cards(&host)[0].can_decide);
    let deny = Decide::new("0".into(), "d-0".into(), Verdict::Deny).with_message("no".into());
    assert_eq!(host.emit(HarnessV1::decide(), &deny), 1);
    assert_eq!(relay.answered()[0].reply, Reply::Deny(Some("no".into())));

    relay.choose();
    ask(&mut host, "1", "opencode", small);
    assert!(latest_cards(&host)[0].can_decide);
    let decide = Decide::new("1".into(), "d-1".into(), Verdict::Allow).with_phone("Phone".into());
    assert_eq!(host.emit(HarnessV1::decide(), &decide), 1);
    assert_eq!(relay.answered()[1].reply, Reply::Allow);

    let over_phone = json!({
        "session_id": "s",
        "tool_name": "Write",
        "tool_input": { "content": "x".repeat(60_500) }
    })
    .to_string();
    ask(&mut host, "2", "opencode", over_phone);
    assert!(!latest_cards(&host)[0].can_decide);
    let rejected = Decide::new("2".into(), "d-2".into(), Verdict::Allow).with_phone("Phone".into());
    assert_eq!(host.emit(HarnessV1::decide(), &rejected), 1);
    let last_answered = host.calls().iter().rfind(|c| c.method == "answered").unwrap();
    let answered: Answered = serde_json::from_value(last_answered.body.clone()).unwrap();
    assert_eq!((answered.id.as_str(), answered.failure.as_deref()), ("2", Some("unsupported")));
    assert_eq!(host.emit(RelayV1::gone(), &Gone::new("2".into())), 1);
}

#[test]
fn out_of_order_approval_snapshots_resend_latest_empty_list() {
    use std::sync::Arc;
    use fuyu_contracts_agents::harness::Rules;
    use fuyu_system_data::fs::{FakeFs, FsV1};
    use fuyu_system_legacy::{FakeLegacy, LegacyV1};
    use fuyu_system_relay::{Asked, FakeRelay, Gone, RelayV1};
    use serde_json::json;

    let mut host = Fake::<Desk<OwnDemo>>::new()
        .serve::<RelayV1>(Arc::new(FakeRelay::default()))
        .serve::<FsV1>(Arc::new(FakeFs::default()))
        .serve::<LegacyV1>(Arc::new(FakeLegacy::default()))
        .start();
    assert_eq!(host.emit(HarnessV1::rules(), &Rules::new(true)), 1);
    let initial: Vec<u64> = host.calls().iter().filter(|c| c.method == "approvals").map(|c| c.id).collect();
    for id in initial {
        host.reply(id, &());
    }
    let body = json!({ "session_id": "s", "tool_name": "Bash", "tool_input": { "command": "ls" } }).to_string();
    let asked = Asked::new()
        .with_id("1".into())
        .with_channel("approval".into())
        .with_args(vec!["opencode".into()])
        .with_body(body)
        .with_digest("d-1".into());
    assert_eq!(host.emit(RelayV1::asked(), &asked), 1);
    let with_card = host.calls().iter().find(|c| c.method == "approvals").unwrap().id;
    assert_eq!(host.emit(RelayV1::gone(), &Gone::new("1".into())), 1);
    let cleared = host
        .calls()
        .iter()
        .find(|c| c.method == "approvals" && c.id != with_card)
        .unwrap()
        .id;
    host.reply(cleared, &());
    host.reply(with_card, &());
    let (resent_id, resent_body) = host
        .calls()
        .iter()
        .find(|c| c.method == "approvals")
        .map(|c| (c.id, c.body["approvals"].clone()))
        .expect("resent latest snapshot");
    assert_eq!(resent_body, json!([]));
    host.reply(resent_id, &());
    assert!(!host.calls().iter().any(|c| c.method == "approvals"));
}
