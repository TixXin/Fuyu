mod common;

use std::collections::BTreeMap;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};

use ai_services::choices::{Choices, Effort, Other, Purpose};
use ai_services::{AiServices, PAGE};
use common::{FAKE_KEY, PLUGIN, World, completion, key_of, line, sent, using};
use fuyu_contracts_ai::ai::{Ask, Message, Which};
use fuyu_contracts_ai::translator::Translate;
use fuyu_plugin::api::{BoxFuture, Caller, Failure, Inbound, Point, Surface, UserAct};
use fuyu_plugin::fake::Fake;
use fuyu_plugin::view::{Action, Control, Field};
use fuyu_plugin::{Node, view};
use fuyu_system_base::blob::{BlobV1, FakeBlob};
use fuyu_system_base::timer::{FakeTimer, TimerV1};
use fuyu_system_legacy::{FakeLegacy, Home, Legacy, LegacyV1, Settings, Wanted};
use fuyu_system_machine::secrets::{FakeSecrets, Get, Secrets, SecretsV1};
use fuyu_system_net::net::{FakeNet, NetV1};
use serde_json::{Value, json};

const OLD_KEY: &str = "fuyu-translation-settings";
const CARGO: &str = include_str!("../Cargo.toml");

struct OldBridge {
    inner: FakeLegacy,
    target: Arc<FakeSecrets>,
    plugin: &'static str,
    old_secrets: Mutex<Vec<(&'static str, &'static str)>>,
    fail_settings: AtomicBool,
    fail_secrets: AtomicBool,
    secret_calls: AtomicUsize,
}

impl OldBridge {
    fn new(plugin: &'static str, target: Arc<FakeSecrets>) -> Arc<Self> {
        Arc::new(Self {
            inner: FakeLegacy::default(),
            target,
            plugin,
            old_secrets: Mutex::new(Vec::new()),
            fail_settings: AtomicBool::new(false),
            fail_secrets: AtomicBool::new(false),
            secret_calls: AtomicUsize::new(0),
        })
    }

    fn put_setting(&self, key: &str, value: &str) {
        self.inner.put(key, value);
    }

    fn put_secret(&self, name: &'static str, value: &'static str) {
        self.old_secrets.lock().unwrap().push((name, value));
    }

    fn adopt_into_target(&self) -> Vec<String> {
        let entries = self.old_secrets.lock().unwrap().clone();
        let existing: Vec<String> = {
            let caller = Caller::of(&Arc::from(self.plugin));
            let mut list = self.target.list(caller, Default::default());
            match list.as_mut().poll(&mut std::task::Context::from_waker(std::task::Waker::noop())) {
                std::task::Poll::Ready(Ok(names)) => names.names,
                _ => Vec::new(),
            }
        };
        let mut moved = Vec::new();
        let mut moved_custom = false;
        for &(name, value) in &entries {
            if name == "custom-key-origins" {
                continue;
            }
            if existing.iter().any(|held| held == name) {
                continue;
            }
            if name == "custom" && existing.iter().any(|held| held == "custom-key-origins") {
                continue;
            }
            self.target.put(self.plugin, name, value);
            moved.push(name.to_owned());
            if name == "custom" {
                moved_custom = true;
            }
        }
        if moved_custom
            && let Some((_, origins)) = entries.iter().find(|(name, _)| *name == "custom-key-origins").copied()
            && !existing.iter().any(|held| held == "custom-key-origins")
        {
            self.target.put(self.plugin, "custom-key-origins", origins);
            moved.push("custom-key-origins".to_owned());
        }
        moved
    }
}

impl Legacy for OldBridge {
    fn home(&self, caller: Caller, (): ()) -> BoxFuture<'_, Result<Home, Failure>> {
        self.inner.home(caller, ())
    }

    fn settings(&self, caller: Caller, wanted: Wanted) -> BoxFuture<'_, Result<Settings, Failure>> {
        if self.fail_settings.load(Ordering::SeqCst) {
            return Box::pin(async { Err(Failure::new("failed", "old settings unavailable")) });
        }
        self.inner.settings(caller, wanted)
    }

    fn adopt_secrets(&self, _: Caller, (): ()) -> BoxFuture<'_, Result<Vec<String>, Failure>> {
        self.secret_calls.fetch_add(1, Ordering::SeqCst);
        if self.fail_secrets.load(Ordering::SeqCst) {
            return Box::pin(async { Err(Failure::new("os-permission", "the credential store is locked")) });
        }
        let moved = self.adopt_into_target();
        Box::pin(async move { Ok(moved) })
    }

    fn adopt_settings(&self, caller: Caller, values: BTreeMap<String, Value>) -> BoxFuture<'_, Result<Vec<String>, Failure>> {
        self.inner.adopt_settings(caller, values)
    }
}

fn page() -> Surface {
    Surface::new(Point::Settings, PAGE)
}

fn fill_world(world: &mut World, row: &str, value: Value) {
    let act = UserAct { action: Action("\"Form\"".to_owned()), list: None, row: Some(row.to_owned()), value: Some(value) };
    world.send(Inbound::Act { surface: page(), act, seq: 0 });
}

fn stop_world_or(world: &mut World, unchanged: Value) -> Value {
    world.send(Inbound::Stop { id: 999 });
    world.result(999).unwrap().unwrap();
    world.state.clone().unwrap_or(unchanged)
}

fn stop_world(world: &mut World) -> Value {
    stop_world_or(world, serde_json::to_value(AiServices::default()).unwrap())
}

fn kept(secrets: &FakeSecrets, plugin: &str, name: &str) -> Option<String> {
    let caller = Caller::of(&Arc::from(plugin));
    let mut future = secrets.get(caller, Get { name: name.to_owned(), plugin: None });
    match future.as_mut().poll(&mut std::task::Context::from_waker(std::task::Waker::noop())) {
        std::task::Poll::Ready(found) => found.ok().map(|secret| secret.value),
        std::task::Poll::Pending => panic!("the fake answers at once"),
    }
}

fn rich_old_settings() -> Value {
    json!({
        "shortcut": "Ctrl+Shift+F",
        "selectionShortcut": "Ctrl+Alt+T",
        "direction": "en-zh",
        "pasteClipboardOnOpen": true,
        "autoTranslate": false,
        "keepOpenWithContent": true,
        "provider": "openai",
        "customBaseUrl": "https://relay.example.com/v1",
        "models": {
            "openai": "gpt-4.1",
            "deepseek": "deepseek-reasoner",
            "custom": "qwen3-coder",
            "ecdict": "v1"
        },
        "imageModels": ["openai:gpt-4.1", "custom:qwen3-coder"],
        "reasoningEfforts": {
            "openai:gpt-4.1": "medium",
            "deepseek:deepseek-reasoner": "high"
        },
        "overrides": {
            "translate": { "provider": "deepseek", "model": "deepseek-chat" },
            "ask": { "provider": "openai", "model": "gpt-4.1-mini" },
            "vision": { "provider": "openai", "model": "gpt-4.1" }
        },
        "customProfiles": [
            {
                "id": "ai-old-1",
                "name": "Relay One",
                "baseUrl": "https://relay.example.com/v1",
                "model": "qwen3-coder",
                "enabled": true,
                "images": true,
                "reasoningEffort": "low"
            },
            {
                "id": "ai-old-2",
                "name": "Disabled Relay",
                "baseUrl": "https://off.example.com/v1",
                "model": "m2",
                "enabled": false,
                "images": false,
                "reasoningEffort": "default"
            }
        ],
        "activeCustomProfileId": "ai-old-1",
        "disabledProviders": ["moonshot", "volcengine"]
    })
}

fn fake_with(legacy: Arc<OldBridge>, secrets: Arc<FakeSecrets>, state: Option<Value>) -> Fake<AiServices> {
    let mut fake = Fake::<AiServices>::new()
        .manifest(CARGO)
        .serve::<LegacyV1>(legacy)
        .serve::<SecretsV1>(secrets)
        .serve::<NetV1>(Arc::<FakeNet>::default())
        .serve::<BlobV1>(Arc::<FakeBlob>::default())
        .serve::<TimerV1>(Arc::<FakeTimer>::default());
    if let Some(state) = state {
        fake = fake.state(state);
    }
    fake.start()
}

fn fields(fake: &mut Fake<AiServices>) -> Vec<Field> {
    let node = fake.render(&page());
    view::check(&node).unwrap();
    let Node::Form(form) = node else { panic!("the page is a form") };
    form.sections.into_iter().flat_map(|section| section.rows).collect()
}

#[test]
fn old_choices_and_secrets_come_over_once_and_work_at_once() {
    let secrets = Arc::<FakeSecrets>::default();
    let legacy = OldBridge::new(PLUGIN, secrets.clone());
    let old_raw = rich_old_settings().to_string();
    legacy.put_setting(OLD_KEY, &old_raw);
    legacy.put_secret("openai", "FAKE-OLD-OPENAI-KEY");
    legacy.put_secret("deepseek", "FAKE-OLD-DEEPSEEK-KEY");

    let mut world = World::starting_with(None, legacy.clone(), secrets.clone(), &["timer/v1"], &[]);
    assert_eq!(legacy.secret_calls.load(Ordering::SeqCst), 1);
    assert_eq!(kept(&secrets, PLUGIN, "openai").as_deref(), Some("FAKE-OLD-OPENAI-KEY"));
    assert_eq!(kept(&secrets, PLUGIN, "deepseek").as_deref(), Some("FAKE-OLD-DEEPSEEK-KEY"));

    let status = world.call("ai/v1", "status", &Which::default()).unwrap();
    assert_eq!((&status["ready"], &status["engine"]), (&json!(true), &json!("openai")));

    world.reply(200, &completion("你好"));
    let translated = world.call("translator/v1", "translate", &Translate { text: "hello".into(), direction: "en-zh".into(), choice: None }).unwrap();
    assert_eq!(translated, json!({ "text": "你好", "engine": "deepseek" }));
    let trans_req = world.asked();
    assert_eq!(key_of(&trans_req), Some(("deepseek", "api.deepseek.com:443")));
    assert_eq!(sent(&trans_req)["model"], json!("deepseek-chat"));

    world.streams(&[&line("答复"), "data: [DONE]"]);
    world.call("ai/v1", "ask", &Ask { messages: vec![Message::user("在吗")], ..Ask::default() }).unwrap();
    let ask_req = world.asked();
    assert_eq!(key_of(&ask_req), Some(("openai", "api.openai.com:443")));
    assert_eq!(sent(&ask_req)["model"], json!("gpt-4.1-mini"));

    let saved = stop_world(&mut world);
    assert_eq!(saved["imported"], json!(true));
    assert_eq!(saved["keys_owed"], json!(false));
    let choices: Choices = serde_json::from_value(saved["choices"].clone()).unwrap();
    assert_eq!(choices.provider, "openai");
    assert_eq!(choices.custom_base_url, "https://relay.example.com/v1");
    assert_eq!(choices.model("ecdict"), "v1");
    assert!(choices.sees_images("openai", "gpt-4.1"));
    assert_eq!(choices.effort("openai", "gpt-4.1"), Effort::Medium);
    assert_eq!(choices.effort("deepseek", "deepseek-reasoner"), Effort::High);
    assert_eq!(choices.custom_profiles.len(), 2);
    assert_eq!(choices.active_profile.as_deref(), Some("ai-old-1"));
    assert_eq!(choices.disabled, ["moonshot", "volcengine"]);
    assert_eq!(choices.overrides.vision, Some(Other { provider: "openai".into(), model: "gpt-4.1".into() }));
    assert_eq!(choices.pick(Purpose::Vision, None).model.as_deref(), Some("gpt-4.1"));

    let mut second = World::starting_with(Some(saved), legacy.clone(), secrets.clone(), &["timer/v1"], &[]);
    assert_eq!(legacy.secret_calls.load(Ordering::SeqCst), 1);
    fill_world(&mut second, "provider", json!("siliconflow"));
    fill_world(&mut second, "forget", Value::Null);
    fill_world(&mut second, "provider", json!("openai"));
    fill_world(&mut second, "forget", Value::Null);
    assert_eq!(kept(&secrets, PLUGIN, "openai"), None);
    let after_edits = stop_world(&mut second);

    let mut third = World::starting_with(Some(after_edits.clone()), legacy.clone(), secrets.clone(), &["timer/v1"], &[]);
    assert_eq!(legacy.secret_calls.load(Ordering::SeqCst), 1);
    assert_eq!(kept(&secrets, PLUGIN, "openai"), None);
    let saved_third = stop_world_or(&mut third, after_edits);
    assert_eq!(saved_third["choices"]["provider"], json!("openai"));

    let legacy_effort = json!({
        "provider": "deepseek",
        "models": { "deepseek": "deepseek-chat" },
        "reasoningEffort": "low"
    });
    let secrets2 = Arc::<FakeSecrets>::default();
    let bridge2 = OldBridge::new("test-plugin", secrets2.clone());
    bridge2.put_setting(OLD_KEY, &format!("\u{feff}{legacy_effort}"));
    let fake = fake_with(bridge2, secrets2, None);
    assert_eq!(fake.plugin().choices.effort("deepseek", "deepseek-chat"), Effort::Low);
}

#[test]
fn choices_or_keys_already_set_in_the_new_version_are_left_alone() {
    let secrets = Arc::<FakeSecrets>::default();
    let legacy = OldBridge::new(PLUGIN, secrets.clone());
    legacy.put_setting(OLD_KEY, &rich_old_settings().to_string());
    legacy.put_secret("openai", "FAKE-OLD-OPENAI");
    let pre_chosen = json!({ "choices": using("moonshot", "kimi-k2") });
    let mut world = World::starting_with(Some(pre_chosen), legacy.clone(), secrets.clone(), &["timer/v1"], &[]);
    let saved = stop_world(&mut world);
    assert_eq!(saved["choices"]["provider"], json!("moonshot"));
    assert_eq!(saved["choices"]["models"]["moonshot"], json!("kimi-k2"));
    assert_eq!(saved["imported"], json!(true));

    let secrets = Arc::<FakeSecrets>::default();
    secrets.put(PLUGIN, "siliconflow", "FAKE-NEW-SF");
    secrets.put(PLUGIN, "openai", "FAKE-NEW-OA");
    let legacy = OldBridge::new(PLUGIN, secrets.clone());
    legacy.put_setting(OLD_KEY, &rich_old_settings().to_string());
    legacy.put_secret("openai", "FAKE-OLD-OA");
    let mut world = World::starting_with(None, legacy, secrets.clone(), &["timer/v1"], &[]);
    let saved = stop_world(&mut world);
    assert_eq!(saved["choices"]["provider"], json!("siliconflow"));
    assert_eq!(kept(&secrets, PLUGIN, "siliconflow").as_deref(), Some("FAKE-NEW-SF"));
    assert_eq!(kept(&secrets, PLUGIN, "openai").as_deref(), Some("FAKE-NEW-OA"));

    let secrets = Arc::<FakeSecrets>::default();
    let legacy = OldBridge::new(PLUGIN, secrets.clone());
    legacy.put_setting(OLD_KEY, &rich_old_settings().to_string());
    legacy.inner.set_incomplete(true);
    let mut world = World::starting_with(None, legacy.clone(), secrets.clone(), &["timer/v1"], &[]);
    fill_world(&mut world, "key", json!(FAKE_KEY));
    let mid_state = stop_world(&mut world);
    assert_eq!(mid_state["imported"], json!(false));
    assert_eq!(mid_state["chosen"], json!(true));

    legacy.inner.set_incomplete(false);
    let mut restarted = World::starting_with(Some(mid_state), legacy, secrets.clone(), &["timer/v1"], &[]);
    let final_state = stop_world(&mut restarted);
    assert_eq!(final_state["imported"], json!(true));
    assert_eq!(final_state["choices"]["provider"], json!("siliconflow"));
    assert_eq!(kept(&secrets, PLUGIN, "siliconflow").as_deref(), Some(FAKE_KEY));
}

#[test]
fn incomplete_or_unreadable_old_settings_wait_for_the_next_start() {
    let secrets = Arc::<FakeSecrets>::default();
    let legacy = OldBridge::new(PLUGIN, secrets.clone());
    legacy.put_setting(OLD_KEY, &json!({ "provider": "dashscope", "models": { "dashscope": "qwen-max" } }).to_string());
    legacy.put_secret("dashscope", "FAKE-DASH-KEY");
    legacy.inner.set_incomplete(true);

    let mut first = World::starting_with(None, legacy.clone(), secrets.clone(), &["timer/v1"], &[]);
    let state1 = stop_world(&mut first);
    assert_eq!(state1["imported"], json!(false));
    assert_eq!(state1["choices"]["provider"], json!("siliconflow"));
    assert_eq!(legacy.secret_calls.load(Ordering::SeqCst), 0);

    legacy.inner.set_incomplete(false);
    legacy.fail_settings.store(true, Ordering::SeqCst);
    let mut second = World::starting_with(Some(state1), legacy.clone(), secrets.clone(), &["timer/v1"], &[]);
    let state2 = stop_world(&mut second);
    assert_eq!(state2["imported"], json!(false));
    assert_eq!(legacy.secret_calls.load(Ordering::SeqCst), 0);

    legacy.fail_settings.store(false, Ordering::SeqCst);
    let mut third = World::starting_with(Some(state2), legacy.clone(), secrets.clone(), &["timer/v1"], &[]);
    let state3 = stop_world(&mut third);
    assert_eq!(state3["imported"], json!(true));
    assert_eq!(state3["choices"]["provider"], json!("dashscope"));
    assert_eq!(state3["choices"]["models"]["dashscope"], json!("qwen-max"));
    assert_eq!(kept(&secrets, PLUGIN, "dashscope").as_deref(), Some("FAKE-DASH-KEY"));
}

#[test]
fn keys_that_fail_to_move_do_not_hold_back_choices_and_retry_until_moved() {
    let secrets = Arc::<FakeSecrets>::default();
    let legacy = OldBridge::new(PLUGIN, secrets.clone());
    legacy.put_setting(OLD_KEY, &json!({ "provider": "volcengine", "models": { "volcengine": "doubao-pro" } }).to_string());
    legacy.put_secret("volcengine", "FAKE-VOLC-KEY");
    legacy.fail_secrets.store(true, Ordering::SeqCst);

    let mut first = World::starting_with(None, legacy.clone(), secrets.clone(), &["timer/v1"], &[]);
    let missing = first.call("ai/v1", "status", &Which::default()).unwrap();
    assert_eq!((&missing["engine"], &missing["missing"]), (&json!("volcengine"), &json!("translation.noKey")));
    let state1 = stop_world(&mut first);
    assert_eq!(state1["imported"], json!(true));
    assert_eq!(state1["keys_owed"], json!(true));
    assert_eq!(state1["choices"]["provider"], json!("volcengine"));
    assert_eq!(legacy.secret_calls.load(Ordering::SeqCst), 1);

    let mut second = World::starting_with(Some(state1), legacy.clone(), secrets.clone(), &["timer/v1"], &[]);
    fill_world(&mut second, "model", json!("doubao-1.5-pro"));
    let state2 = stop_world(&mut second);
    assert_eq!(state2["keys_owed"], json!(true));
    assert_eq!(legacy.secret_calls.load(Ordering::SeqCst), 2);

    legacy.fail_secrets.store(false, Ordering::SeqCst);
    let mut third = World::starting_with(Some(state2), legacy.clone(), secrets.clone(), &["timer/v1"], &[]);
    let ready = third.call("ai/v1", "status", &Which::default()).unwrap();
    assert_eq!((&ready["ready"], &ready["engine"]), (&json!(true), &json!("volcengine")));
    let state3 = stop_world(&mut third);
    assert_eq!(state3["keys_owed"], json!(false));
    assert_eq!(state3["choices"]["models"]["volcengine"], json!("doubao-1.5-pro"));
    assert_eq!(kept(&secrets, PLUGIN, "volcengine").as_deref(), Some("FAKE-VOLC-KEY"));
    assert_eq!(legacy.secret_calls.load(Ordering::SeqCst), 3);

    let _fourth = World::starting_with(Some(state3), legacy.clone(), secrets, &["timer/v1"], &[]);
    assert_eq!(legacy.secret_calls.load(Ordering::SeqCst), 3);
}

#[test]
fn damaged_old_settings_fall_back_safely_and_still_adopt_keys() {
    for broken in ["{broken json", "[1, 2, 3]", "42", "\"plain\""] {
        let secrets = Arc::<FakeSecrets>::default();
        let legacy = OldBridge::new("test-plugin", secrets.clone());
        legacy.put_setting(OLD_KEY, broken);
        legacy.put_secret("siliconflow", "FAKE-SF-KEY");

        let mut fake = fake_with(legacy.clone(), secrets.clone(), None);
        fake.show(&page());
        let rendered = fields(&mut fake);
        let key_field = rendered.iter().find(|field| field.key == "key").unwrap();
        assert!(matches!(key_field.control, Control::Secret { kept: true, .. }), "{broken}");
        assert_eq!(fake.plugin().choices.provider, "siliconflow", "{broken}");
        assert!(fake.plugin().imported && !fake.plugin().keys_owed, "{broken}");
        assert_eq!(kept(&secrets, "test-plugin", "siliconflow").as_deref(), Some("FAKE-SF-KEY"));
    }
}

#[test]
fn a_clean_computer_with_no_old_fuyu_keeps_new_install_defaults() {
    let secrets = Arc::<FakeSecrets>::default();
    let legacy = OldBridge::new("test-plugin", secrets.clone());
    let mut fake = fake_with(legacy.clone(), secrets, None);
    fake.show(&page());
    assert!(!fields(&mut fake).is_empty());
    assert_eq!(fake.plugin().choices, Choices::default());
    assert!(fake.plugin().imported && !fake.plugin().keys_owed);
    assert_eq!(legacy.secret_calls.load(Ordering::SeqCst), 1);

    let saved = fake.stop();
    let _again = fake_with(legacy.clone(), Arc::<FakeSecrets>::default(), Some(saved));
    assert_eq!(legacy.secret_calls.load(Ordering::SeqCst), 1);
}

#[test]
fn an_old_custom_key_without_recorded_origins_waits_for_confirmation_while_a_pinned_one_works() {
    let old_custom = json!({
        "provider": "custom",
        "customBaseUrl": "https://relay.example.com/v1",
        "models": { "custom": "model-x" }
    })
    .to_string();

    let secrets = Arc::<FakeSecrets>::default();
    let legacy = OldBridge::new(PLUGIN, secrets.clone());
    legacy.put_setting(OLD_KEY, &old_custom);
    legacy.put_secret("custom", FAKE_KEY);

    let mut world = World::starting_with(None, legacy, secrets.clone(), &["timer/v1"], &[]);
    let status = world.call("ai/v1", "status", &Which::default()).unwrap();
    assert_eq!((&status["ready"], &status["missing"]), (&json!(false), &json!("translation.keyAddressUnknown")));
    let translate = Translate { text: "hello".into(), direction: "en-zh".into(), choice: None };
    assert_eq!(world.code("translator/v1", "translate", &translate), "translation.keyAddressUnknown");
    assert!(world.net.asked().is_empty());
    assert_eq!(kept(&secrets, PLUGIN, "custom-key-origins"), None);

    fill_world(&mut world, "address", json!("http://127.0.0.1:11434/v1"));
    world.reply(200, &completion("你好"));
    world.call("translator/v1", "translate", &translate).unwrap();
    assert_eq!(key_of(&world.asked()), None);
    assert_eq!(kept(&secrets, PLUGIN, "custom-key-origins"), None);

    fill_world(&mut world, "address", json!("https://relay.example.com/v1"));
    fill_world(&mut world, "confirm@https://relay.example.com", Value::Null);
    assert_eq!(kept(&secrets, PLUGIN, "custom-key-origins").as_deref(), Some("[\"https://relay.example.com\"]"));
    world.reply(200, &completion("你好"));
    world.call("translator/v1", "translate", &translate).unwrap();
    assert_eq!(key_of(&world.asked()), Some(("custom", "relay.example.com:443")));

    let secrets_page = Arc::<FakeSecrets>::default();
    let legacy_page = OldBridge::new("test-plugin", secrets_page.clone());
    legacy_page.put_setting(OLD_KEY, &old_custom);
    legacy_page.put_secret("custom", FAKE_KEY);
    let mut fake = fake_with(legacy_page, secrets_page, None);
    fake.show(&page());
    let rows = fields(&mut fake);
    assert!(rows.iter().any(|field| field.key == "unknown"));
    assert!(rows.iter().any(|field| field.key.starts_with("confirm@")));
    assert!(!rows.iter().any(|field| field.key == "test"));

    let secrets_pinned = Arc::<FakeSecrets>::default();
    let legacy_pinned = OldBridge::new(PLUGIN, secrets_pinned.clone());
    legacy_pinned.put_setting(OLD_KEY, &old_custom);
    legacy_pinned.put_secret("custom", FAKE_KEY);
    legacy_pinned.put_secret("custom-key-origins", r#"["https://relay.example.com"]"#);
    let mut pinned = World::starting_with(None, legacy_pinned, secrets_pinned.clone(), &["timer/v1"], &[]);
    pinned.reply(200, &completion("你好"));
    pinned.call("translator/v1", "translate", &translate).unwrap();
    assert_eq!(key_of(&pinned.asked()), Some(("custom", "relay.example.com:443")));
    fill_world(&mut pinned, "address", json!("https://elsewhere.example.com/v1"));
    assert_eq!(pinned.code("translator/v1", "translate", &translate), "translation.keyAddressChanged");
    assert_eq!(kept(&secrets_pinned, PLUGIN, "custom"), None);
}
