mod common;

use ai_services::choices::Choices;
use ai_services::trouble::Trouble;
use ai_services::{AiServices, PAGE};
use common::{FAKE_KEY, PLUGIN, World, custom, key_of, line, using};
use fuyu_contracts_ai::ai::{Ask, Message};
use fuyu_contracts_ai::translator::Translate;
use fuyu_plugin::api::{Caller, Inbound, Point, Surface, UserAct};
use fuyu_plugin::view::Action;
use fuyu_system_machine::secrets::{Get, Secrets};
use fuyu_system_net::net::SecretHeader;
use serde_json::{Value, json};

fn page() -> Surface {
    Surface::new(Point::Settings, PAGE)
}

fn fill(world: &mut World, row: &str, value: Value) {
    let act = UserAct { action: Action("\"Form\"".to_owned()), list: None, row: Some(row.to_owned()), value: Some(value) };
    world.send(Inbound::Act { surface: page(), act, seq: 0 });
}

fn ask() -> Ask {
    Ask { messages: vec![Message::user("在吗")], ..Ask::default() }
}

fn kept(world: &World, name: &str) -> Option<String> {
    let caller = Caller { path: vec![PLUGIN.into()], ..Caller::default() };
    let mut future = world.secrets.get(caller, Get { name: name.to_owned(), plugin: None });
    match future.as_mut().poll(&mut std::task::Context::from_waker(std::task::Waker::noop())) {
        std::task::Poll::Ready(found) => found.ok().map(|secret| secret.value),
        std::task::Poll::Pending => panic!("the fake answers at once"),
    }
}

#[test]
fn a_key_is_found_nowhere_but_in_the_key_store() {
    let mut world = World::new(using("openai", "gpt"));
    world.send(Inbound::Visible { surface: page(), visible: true });
    fill(&mut world, "key", json!(format!(" {FAKE_KEY} ")));
    assert_eq!(kept(&world, "openai").as_deref(), Some(FAKE_KEY));

    world.streams(&[&line("好"), "data: [DONE]"]);
    world.call("ai/v1", "ask", &ask()).unwrap();
    let start = &FAKE_KEY[..8];
    for (status, body) in [
        (401, json!({ "error": { "message": format!("Incorrect API key provided: {FAKE_KEY}. ") } }).to_string()),
        (400, json!({ "error": { "message": format!("bad header Bearer {FAKE_KEY}") } }).to_string()),
        (500, format!("proxy saw {FAKE_KEY} and {start}****ONLY")),
        (200, json!({ "error": { "code": FAKE_KEY, "message": format!("key={FAKE_KEY}") } }).to_string()),
    ] {
        world.reply(status, &body);
        let failure = world.call("ai/v1", "ask", &ask()).unwrap_err();
        assert!(!failure.message.contains(start) && !failure.code.contains(start), "{failure:?}");
        world.reply(status, &body);
        fill(&mut world, "test", Value::Null);
        world.reply(status, &body);
        fill(&mut world, "fetch", Value::Null);
    }
    world.streams(&[&line("好"), &format!("data: {}", json!({ "error": { "message": format!("lost {FAKE_KEY}") } }))]);
    world.call("ai/v1", "ask", &ask()).unwrap_err();
    world.send(Inbound::Render { id: 7, surface: page(), frame: Default::default() });
    world.secrets.set_unreadable(true);
    fill(&mut world, "key", json!(FAKE_KEY));
    world.send(Inbound::Stop { id: 8 });
    world.result(8).unwrap().unwrap();

    assert!(world.seen.len() > 20);
    for message in &world.seen {
        assert!(!message.contains(start), "{message}");
    }
    let requests = world.net.asked();
    assert!(requests.len() > 10);
    for request in &requests {
        assert_eq!(key_of(request), Some(("openai", "api.openai.com:443")), "only the name of the key is sent along");
    }
    let state = world.state.map(|state| state.to_string()).unwrap_or_default();
    assert!(!state.contains(start));
}

#[test]
fn a_custom_key_stays_with_the_address_it_was_typed_for() {
    let mut world = World::new(custom("https://one.example.com/v1"));
    fill(&mut world, "key", json!(FAKE_KEY));
    let translate = Translate { text: "hello".to_owned(), ..Translate::default() };
    world.said("你好");
    world.call("translator/v1", "translate", &translate).unwrap();
    fill(&mut world, "address", json!("https://one.example.com/v2"));
    world.said("你好");
    world.call("translator/v1", "translate", &translate).unwrap();
    let before = world.net.asked().len();

    for moved in ["https://two.example.com/v1", "https://one.example.com:8443/v1", "https://one.example.com.evil.example/v1"] {
        fill(&mut world, "address", json!(moved));
        let failure = world.call("translator/v1", "translate", &translate).unwrap_err();
        assert_eq!(failure.code, "translation.keyAddressChanged", "{moved}");
        fill(&mut world, "test", Value::Null);
        fill(&mut world, "fetch", Value::Null);
        assert_eq!(world.net.asked().len(), before, "nothing goes to {moved}");
        assert_eq!(kept(&world, "custom"), None, "{moved}");
        fill(&mut world, "address", json!("https://one.example.com/v1"));
        assert_eq!(world.code("translator/v1", "translate", &translate), "translation.keyAddressChanged", "the key is gone for good");
        fill(&mut world, "key", json!(FAKE_KEY));
    }

    fill(&mut world, "address", json!("http://localhost:1234/v1"));
    assert_eq!(kept(&world, "custom"), None);
    world.said("你好");
    world.call("translator/v1", "translate", &translate).unwrap();
    assert_eq!(key_of(&world.asked()), None, "a key is not sent to this computer unless it was typed for it");
    fill(&mut world, "key", json!(FAKE_KEY));
    world.said("你好");
    world.call("translator/v1", "translate", &translate).unwrap();
    assert_eq!(key_of(&world.asked()), Some(("custom", "localhost:1234")));

    fill(&mut world, "address", json!("https://two.example.com/v1"));
    fill(&mut world, "key", json!("ANOTHER-FAKE-KEY-FOR-TESTS"));
    world.said("你好");
    world.call("translator/v1", "translate", &translate).unwrap();
    assert_eq!(key_of(&world.asked()), Some(("custom", "two.example.com:443")));
    assert_eq!(kept(&world, "custom").as_deref(), Some("ANOTHER-FAKE-KEY-FOR-TESTS"));
    fill(&mut world, "address", json!("https://one.example.com/v1"));
    assert_eq!(world.code("translator/v1", "translate", &translate), "translation.keyAddressChanged");
}

#[test]
fn a_key_from_before_the_rule_goes_nowhere_until_the_user_says_where() {
    let translate = Translate { text: "hello".to_owned(), ..Translate::default() };
    let mut world = World::new(custom("https://one.example.com/v1")).with_key("custom");
    let failure = world.call("translator/v1", "translate", &translate).unwrap_err();
    assert_eq!(failure.code, "translation.keyAddressUnknown");
    assert!(failure.message.contains("https://one.example.com"));
    fill(&mut world, "address", json!("http://127.0.0.1:8080/v1"));
    world.said("你好");
    world.call("translator/v1", "translate", &translate).unwrap();
    assert_eq!(key_of(&world.asked()), None);
    assert_eq!((kept(&world, "custom").as_deref(), kept(&world, "custom-key-origins")), (Some(FAKE_KEY), None));

    fill(&mut world, "address", json!("https://two.example.com/v1"));
    fill(&mut world, "confirm@https://one.example.com", Value::Null);
    assert_eq!(kept(&world, "custom-key-origins"), None);
    fill(&mut world, "confirm@https://two.example.com", Value::Null);
    assert_eq!(kept(&world, "custom-key-origins").as_deref(), Some("[\"https://two.example.com\"]"));
    world.said("你好");
    world.call("translator/v1", "translate", &translate).unwrap();
    assert_eq!(key_of(&world.asked()), Some(("custom", "two.example.com:443")));
    fill(&mut world, "address", json!("https://one.example.com/v1"));
    fill(&mut world, "confirm@https://one.example.com", Value::Null);
    assert_eq!(kept(&world, "custom"), None);
    assert_eq!(world.code("translator/v1", "translate", &translate), "translation.keyAddressChanged");
    fill(&mut world, "forget", Value::Null);
    assert_eq!((kept(&world, "custom"), kept(&world, "custom-key-origins")), (None, None));
    assert_eq!(world.code("translator/v1", "translate", &translate), "translation.noKey");
}

#[test]
fn a_list_of_addresses_that_cannot_be_read_approves_none() {
    let mut world = World::new(custom("https://one.example.com/v1")).with_key("custom");
    world.secrets.put(PLUGIN, "custom-key-origins", "not a list");
    let translate = Translate { text: "hello".to_owned(), ..Translate::default() };
    assert_eq!(world.code("translator/v1", "translate", &translate), "translation.keyAddressChanged");
    assert!(world.net.asked().is_empty());
}

#[test]
fn old_settings_bring_no_key_along() {
    let old = json!({ "provider": "custom", "customBaseUrl": "https://one.example.com/v1", "models": { "custom": "m" }, "secret": FAKE_KEY });
    let state = serde_json::to_string(&AiServices::from_old(&old.to_string())).unwrap();
    assert!(!state.contains(FAKE_KEY) && state.contains("one.example.com"));
    assert_eq!(serde_json::from_str::<AiServices>(&state).unwrap().choices, Choices::from_old(&old.to_string()));
}

#[test]
fn a_reason_is_dropped_when_the_key_cannot_be_read_to_hide_it() {
    let mut world = World::holding(using("openai", "gpt"), &["net/v1", "timer/v1"]).with_key("openai");
    let id = world.begin("@fuyu/ask", "ai/v1", "ask", &ask());
    let net = world.held("net/v1");
    world.part(net, &common::head(400, "application/json"));
    world.part(net, &fuyu_system_net::net::Chunk::Text { text: json!({ "error": { "message": format!("odd {FAKE_KEY}") } }).to_string() });
    world.secrets.set_unreadable(true);
    world.finish(net);
    let failure = world.result(id).unwrap().unwrap_err();
    assert_eq!(failure.message, "OpenAI 返回 HTTP 400，请检查密钥、模型名称或额度。");
}

#[test]
fn an_answer_that_comes_never_reads_the_key() {
    let mut world = World::holding(using("openai", "gpt"), &["secrets/v1"]);
    world.streams(&[&line("好"), "data: [DONE]"]);
    let id = world.begin("@fuyu/ask", "ai/v1", "ask", &ask());
    let call = world.waiting.pop().unwrap();
    assert_eq!(call.method, "list");
    let names = fuyu_plugin::api::raw(&json!({ "names": ["openai"] })).unwrap();
    world.send(Inbound::Done { id: call.id, body: names });
    assert_eq!(world.result(id), Some(Ok(Value::Null)));
    assert!(world.waiting.is_empty());
}

#[test]
fn a_reply_about_a_key_that_is_gone_is_not_repeated() {
    let world = World::new(using("openai", "gpt"));
    let sent = SecretHeader { name: "authorization".to_owned(), secret: "openai".to_owned(), host: "api.openai.com:443".to_owned(), prefix: "Bearer ".to_owned() };
    let trouble = Trouble { raw: format!("no such key {FAKE_KEY}"), ..Trouble::new("translation.key") };
    let mut future = std::pin::pin!(ai_services::keys::clean(world.secrets.as_ref(), Some(&sent), trouble));
    let std::task::Poll::Ready(cleaned) = std::future::Future::poll(future.as_mut(), &mut std::task::Context::from_waker(std::task::Waker::noop())) else { panic!("the fake answers at once") };
    assert_eq!((cleaned.said.as_str(), cleaned.raw.as_str()), ("", ""));
}

#[test]
fn an_address_holding_a_login_or_a_key_is_not_written_down() {
    let mut world = World::new(using("custom", "m"));
    world.send(Inbound::Visible { surface: page(), visible: true });
    fill(&mut world, "address", json!("https://one.example.com/v1"));
    for typed in ["https://me:pw-FAKE@two.example.com/v1", "https://two.example.com/v1?key=pw-FAKE", FAKE_KEY] {
        fill(&mut world, "address", json!(typed));
    }
    world.send(Inbound::Stop { id: 9 });
    let written = format!("{:?}{:?}", world.result(9), world.seen);
    assert!(written.contains("one.example.com"), "{written}");
    assert!(!written.contains("pw-FAKE") && !written.contains(FAKE_KEY), "{written}");
}

#[test]
fn emptying_the_key_field_forgets_the_key() {
    let mut world = World::new(using("openai", "gpt"));
    world.send(Inbound::Visible { surface: page(), visible: true });
    fill(&mut world, "key", json!(FAKE_KEY));
    assert_eq!(kept(&world, "openai").as_deref(), Some(FAKE_KEY));
    fill(&mut world, "key", json!(""));
    assert_eq!(kept(&world, "openai"), None);
}
