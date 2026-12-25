mod common;

use std::sync::Arc;

use ai_services::choices::{Choices, Effort};
use ai_services::{AiServices, PAGE};
use common::{FAKE_KEY, completion, custom, head, sent, using};
use fuyu_contracts_ai::engines::Engine;
use fuyu_plugin::{Node, Point, Surface, view};
use fuyu_plugin::fake::{Fake, assert_texts};
use fuyu_system_base::blob::{BlobV1, FakeBlob};
use fuyu_system_base::timer::{FakeTimer, TimerV1};
use fuyu_system_machine::secrets::{FakeSecrets, SecretsV1};
use fuyu_system_net::net::{Chunk, FakeNet, NetV1};
use fuyu_plugin::view::{Control, Field};
use serde_json::{Value, json};

struct Page {
    fake: Fake<AiServices>,
    net: Arc<FakeNet>,
    secrets: Arc<FakeSecrets>,
}

fn surface() -> Surface {
    Surface::new(Point::Settings, PAGE)
}

fn open_in(locale: &str, state: Value, keys: &[&str]) -> Page {
    let (net, secrets) = (Arc::<FakeNet>::default(), Arc::<FakeSecrets>::default());
    for key in keys {
        secrets.put("test-plugin", key, FAKE_KEY);
    }
    let fake = Fake::new()
        .manifest(include_str!("../Cargo.toml"))
        .locale(locale)
        .serve::<NetV1>(net.clone())
        .serve::<SecretsV1>(secrets.clone())
        .serve::<BlobV1>(Arc::<FakeBlob>::default())
        .serve::<TimerV1>(Arc::<FakeTimer>::default())
        .state(state)
        .start();
    let mut page = Page { fake, net, secrets };
    page.fake.show(&surface());
    page
}

fn open(choices: Choices, keys: &[&str]) -> Page {
    open_in("zh-CN", json!({ "choices": choices }), keys)
}

impl Page {
    fn fields(&mut self) -> Vec<Field> {
        let node = self.fake.render(&surface());
        view::check(&node).unwrap();
        let Node::Form(form) = node else { panic!("the page is a form") };
        form.sections.into_iter().flat_map(|section| section.rows).collect()
    }

    fn field(&mut self, key: &str) -> Option<Field> {
        self.fields().into_iter().find(|field| field.key == key)
    }

    fn options(&mut self, key: &str) -> Vec<String> {
        match self.field(key).unwrap().control {
            Control::Select { options, .. } | Control::Multi { options, .. } => options.into_iter().map(|option| option.id).collect(),
            other => panic!("{other:?}"),
        }
    }

    fn status(&mut self, key: &str) -> Option<String> {
        self.field(key).map(|field| match field.control {
            Control::Status { text, .. } => text,
            other => panic!("{other:?}"),
        })
    }

    fn fill(&mut self, row: &str, value: impl Into<Value>) {
        self.fake.fill(&surface(), row, value);
    }

    fn choices(&self) -> &Choices {
        &self.fake.plugin().choices
    }

    fn reply(&self, body: &str) {
        self.net.answer(vec![head(200, "application/json"), Chunk::Text { text: body.to_owned() }]);
    }
}

#[test]
fn both_languages_have_the_same_words() {
    assert_texts(fuyu_plugin::Texts { zh: include_str!("../text/zh.toml"), en: include_str!("../text/en.toml") });
}

#[test]
fn no_word_is_missing_on_the_page_in_either_language() {
    for locale in ["zh-CN", "en-US"] {
        let mut state = custom("https://one.example.com/v1");
        state.save_profile("", "x");
        state.mark_images("custom", "model-a", true);
        for choices in [state, using("openai", "gpt"), Choices::default()] {
            let mut page = open_in(locale, json!({ "choices": choices }), &["custom", "openai"]);
            page.fill("translate", "openai");
            for text in page.fake.texts(&surface()) {
                let looks_like_a_key = text.split_once('.').is_some_and(|(section, name)| {
                    !section.is_empty() && section.bytes().all(|byte| byte.is_ascii_lowercase()) && name.bytes().all(|byte| byte.is_ascii_alphabetic())
                });
                assert!(!looks_like_a_key && !text.contains('{'), "{locale}: {text}");
            }
        }
    }
}

#[test]
fn a_saved_key_shows_only_that_it_is_saved() {
    let mut page = open(using("openai", "gpt"), &[]);
    assert!(page.field("test").is_none() && page.field("forget").is_none());
    page.fill("key", format!(" {FAKE_KEY}\n"));
    let key = page.field("key").unwrap();
    assert!(matches!(key.control, Control::Secret { kept: true, .. }) && key.help == "已保存", "{key:?}");
    assert_eq!(page.status("note").as_deref(), Some("新密钥已保存"));
    assert!(!page.fake.texts(&surface()).concat().contains(FAKE_KEY));
    page.fill("forget", Value::Null);
    assert_eq!(page.status("note").as_deref(), Some("密钥已删除"));
    assert!(matches!(page.field("key").unwrap().control, Control::Secret { kept: false, .. }));
    for bad in ["", "  ", "两个字", "has space"] {
        page.fill("key", bad);
        assert_eq!(page.status("note").as_deref(), Some("请输入有效的 API 密钥。"), "{bad}");
    }
    page.secrets.set_unreadable(true);
    page.fill("key", FAKE_KEY);
    assert!(page.status("note").unwrap().starts_with("读不到或存不进"));
}

#[test]
fn the_page_says_when_a_custom_key_has_to_be_typed_or_confirmed() {
    let mut page = open(custom("https://one.example.com/v1"), &["custom"]);
    assert!(page.status("unknown").unwrap().contains("确认"));
    assert!(page.field("test").is_none(), "nothing can be tried before");
    let label = |page: &mut Page| match page.field("confirm@https://one.example.com").unwrap().control {
        Control::Button { label } => label,
        other => panic!("{other:?}"),
    };
    assert_eq!(label(&mut page), "用在 https://one.example.com");
    page.fill("confirm@https://one.example.com", Value::Null);
    assert_eq!(page.status("note").as_deref(), Some("已确认，密钥只会发给这个地址"));
    assert!(page.field("unknown").is_none() && page.field("confirm@https://one.example.com").is_none() && page.field("test").is_some());

    page.fill("address", "https://one.example.com/v2");
    assert!(page.field("moved").is_none());
    page.fill("address", "https://");
    assert!(matches!(page.field("key").unwrap().control, Control::Secret { kept: true, .. }), "half an address clears nothing");
    page.fill("address", "https://two.example.com/v1");
    assert_eq!(page.status("moved").as_deref(), Some("地址改了，请重新填密钥"));
    assert!(matches!(page.field("key").unwrap().control, Control::Secret { kept: false, .. }));
    assert!(page.field("test").is_none());
    page.fill("key", FAKE_KEY);
    assert!(page.field("moved").is_none() && page.field("test").is_some());
}

#[test]
fn testing_translates_one_word_and_its_result_stays_with_its_service() {
    let mut choices = using("deepseek", "");
    choices.set_effort("deepseek", "", Effort::High);
    let mut page = open(choices, &["deepseek", "openai"]);
    page.reply(&completion("你好"));
    page.fill("test", Value::Null);
    assert_eq!(page.status("note").as_deref(), Some("连接正常"));
    let body = sent(&page.net.asked()[0]);
    assert_eq!((&body["messages"][1]["content"], &body["reasoning_effort"]), (&json!("Hello"), &json!("high")));
    page.fill("test", Value::Null);
    let note = page.status("note").unwrap();
    assert!(note.starts_with("连不上 DeepSeek。") && note.contains("思考深度"), "{note}");
    page.fill("provider", "openai");
    assert_eq!(page.status("note"), None);
    page.fill("provider", "deepseek");
    assert!(page.status("note").is_some());
}

#[test]
fn a_local_address_can_be_tested_without_a_key() {
    let mut page = open(custom("http://localhost:11434/v1"), &[]);
    assert!(page.field("test").is_some());
    page.fill("address", "https://one.example.com/v1");
    assert!(page.field("test").is_none());
}

#[test]
fn models_are_fetched_and_picked() {
    let mut page = open(using("siliconflow", ""), &["siliconflow"]);
    page.reply(r#"{"data":[{"id":"b"},{"id":"a"}]}"#);
    page.fill("fetch", Value::Null);
    assert_eq!(page.options("pick"), ["", "a", "b"]);
    page.fill("pick", "b");
    assert_eq!((page.options("pick"), page.choices().model("siliconflow")), (vec!["a".to_owned(), "b".to_owned()], "b"));
    page.fill("fetch", Value::Null);
    assert!(page.field("pick").is_none(), "a failed fetch clears the list");
    assert_eq!(page.status("note").as_deref(), Some("连不上 硅基流动。"));
    page.reply(r#"{"data":[]}"#);
    page.fill("fetch", Value::Null);
    assert!(page.status("fetched").is_some());
    page.fill("provider", "openai");
    assert!(page.field("fetched").is_none());
}

#[test]
fn local_models_fill_in_the_address_and_the_model() {
    let mut page = open(using("deepseek", ""), &[]);
    page.reply(r#"{"models":[{"name":"qwen3:8b"},{"name":"nomic-embed-text"}]}"#);
    page.fill("detect", Value::Null);
    let asked = page.net.asked();
    assert_eq!(asked.iter().map(|request| request.url.as_str()).collect::<Vec<_>>(), ["http://127.0.0.1:11434/api/tags", "http://127.0.0.1:1234/v1/models"]);
    assert!(asked.iter().all(|request| (request.connect_timeout_ms, request.total_timeout_ms) == (900, 900) && request.secret_headers.is_empty()));
    assert_eq!(page.options("local"), ["", "Ollama\nqwen3:8b"]);
    page.fill("local", "Ollama\nqwen3:8b");
    let choices = page.choices();
    assert_eq!((choices.provider.as_str(), choices.custom_base_url.as_str(), choices.model("custom")), ("custom", "http://127.0.0.1:11434/v1", "qwen3:8b"));
    page.fill("detect", Value::Null);
    assert!(page.status("nothing").unwrap().starts_with("没找到"));
}

#[test]
fn purposes_list_only_what_can_be_used() {
    let mut choices = using("deepseek", "");
    choices.mark_images("openai", "gpt-4o", true);
    choices.mark_images("moonshot", "kimi", true);
    let word = |id: &str, ready: bool| json!({ "plugin": "@fuyu/ecdict", "engine": Engine { id: id.to_owned(), ready, ..Engine::default() } });
    let state = json!({ "choices": choices, "engines": [word("ecdict", true), word("sleepy", false)] });
    let mut page = open_in("zh-CN", state, &["openai", "deepseek"]);
    assert_eq!(page.options("translate"), ["", "deepseek", "openai", "ecdict"]);
    assert_eq!(page.options("ask"), ["", "deepseek", "openai"], "an added engine only translates");
    assert_eq!(page.options("vision"), ["", "openai:gpt-4o"]);
    page.fill("translate", "ecdict");
    page.fill("translateModel", " v1 ");
    let other = page.choices().overrides.translate.clone().unwrap();
    assert_eq!((other.provider.as_str(), other.model.as_str()), ("ecdict", "v1"));
    page.fill("vision", "openai:gpt-4o");
    page.fill("ask", "openai");
    page.fill("translate", "");
    assert!(page.choices().overrides.translate.is_none() && page.field("translateModel").is_none());
    let saved = page.fake.saved().unwrap().clone();
    assert_eq!(saved["choices"], serde_json::to_value(page.choices()).unwrap());
}

#[test]
fn profiles_and_switches_work_from_the_page() {
    let mut page = open(custom("https://one.example.com/v1"), &[]);
    page.fill("profileSave", Value::Null);
    assert_eq!(page.choices().custom_profiles[0].name, "one.example.com · model-a");
    page.fill("profileCopy", Value::Null);
    assert_eq!(page.options("profile").len(), 2);
    page.fill("profileRemove", Value::Null);
    assert_eq!(page.choices().custom_profiles.len(), 1);
    let id = page.choices().custom_profiles[0].id.clone();
    page.fill("profile", id.as_str());
    page.fill("images", true);
    page.fill("effort", "low");
    let profile = &page.choices().custom_profiles[0];
    assert_eq!((profile.images, profile.effort), (true, Effort::Low));
    page.fill("profiles", json!([]));
    assert!(page.choices().active_profile.is_none());

    page.fill("providers", json!(["openai", "deepseek"]));
    let mut shown = page.options("provider");
    shown.sort();
    assert_eq!(shown, ["deepseek", "openai"]);
    page.fill("providers", json!([]));
    assert_eq!(page.options("provider").len(), 1);
}
