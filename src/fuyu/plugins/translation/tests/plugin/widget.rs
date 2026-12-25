use std::sync::Arc;

use crate::desk::{Desk, engines, translated};
use fuyu_contracts_ai::translator::TranslatorV1;
use fuyu_plugin::api::UserAct;
use fuyu_plugin::fake::Fake;
use fuyu_plugin::view::Action;
use fuyu_system_input::clipboard::Content;
use fuyu_system_legacy::{FakeLegacy, LegacyV1};
use serde_json::json;
use translation::{Act, Translation, WIDGET_INPUT, surface, widget_surface};

fn has(fake: &mut Fake<Translation>, text: &str) -> bool {
    fake.texts(&widget_surface()).iter().any(|shown| shown == text)
}

#[test]
fn widget_translates_copies_and_hands_off_to_the_page() {
    let desk = Desk::new();
    desk.translator.answer(&["first line\nsecond line"]);
    let mut fake = desk.start();
    fake.submit(&widget_surface(), WIDGET_INPUT, "  hello  ");
    assert_eq!(desk.asked(), [("auto".to_owned(), "hello".to_owned())]);
    assert!(has(&mut fake, "first line second line"));

    fake.click(&widget_surface(), "first line second line");
    assert_eq!(desk.clipboard.content(), Content::text("first line\nsecond line"));
    assert!(has(&mut fake, "已复制"));

    fake.click(&widget_surface(), "在翻译页打开");
    assert_eq!(desk.island.asked(), [Some("main".to_owned())]);
    let page_texts = fake.texts(&surface());
    assert!(page_texts.contains(&"hello".to_owned()));
    assert!(page_texts.contains(&"first line\nsecond line".to_owned()));
}

#[test]
fn widget_cuts_long_text_at_five_thousand_chars_and_shows_direction() {
    let desk = Desk::new();
    let mut fake = desk.start();
    assert!(has(&mut fake, "自动"));
    let turn = UserAct { action: Action::of(&Act::Target), value: Some("ja".into()), ..UserAct::default() };
    fake.act(&surface(), turn);
    assert!(has(&mut fake, "自动 → 日语"));

    let long = "字".repeat(5_200);
    fake.submit(&widget_surface(), WIDGET_INPUT, &long);
    assert_eq!(desk.asked().len(), 1);
    assert_eq!(desk.asked()[0].0, "auto-ja");
    assert_eq!(desk.asked()[0].1.chars().count(), 5_000);
}

#[test]
fn widget_hands_off_untranslated_text_and_cancels_stale_requests() {
    let desk = Desk::new();
    let mut fake = desk.without_translator().start();
    let engines_call = fake.calls()[0].id;
    fake.reply(engines_call, &engines(true));
    fake.submit(&widget_surface(), WIDGET_INPUT, "one");
    let first = fake.calls()[0].id;
    assert!(has(&mut fake, "正在翻译…"));
    fake.submit(&widget_surface(), WIDGET_INPUT, "two");
    let second = fake.calls()[0].id;
    assert_eq!(fake.calls().len(), 1);
    fake.reply(first, &translated("late"));
    assert!(!has(&mut fake, "late"));
    fake.reply(second, &translated("fresh"));
    assert!(has(&mut fake, "fresh"));

    let desk = Desk::new();
    let mut fake = desk.start();
    fake.type_into(&widget_surface(), WIDGET_INPUT, "  draft  ");
    fake.click(&widget_surface(), "在翻译页打开");
    assert_eq!(desk.island.asked(), [Some("main".to_owned())]);
    assert!(fake.texts(&surface()).contains(&"draft".to_owned()));
}

#[test]
fn widget_reports_missing_key_and_copy_failure_without_keeping_text() {
    let desk = Desk::new();
    desk.translator.set_engines(engines(false));
    let mut fake = desk.start();
    fake.submit(&widget_surface(), WIDGET_INPUT, "secret");
    assert!(has(&mut fake, "先在「设置 → AI 服务」里配置密钥"));
    assert!(desk.asked().is_empty());
    let drawn = serde_json::to_string(&fake.render(&widget_surface())).expect("a tree");
    assert!(drawn.contains(r#""lines":2"#), "{drawn}");

    let desk = Desk::new();
    let mut fake = Fake::<Translation>::new()
        .serve::<TranslatorV1>(desk.translator.clone())
        .serve::<LegacyV1>(Arc::new(FakeLegacy::default()))
        .start();
    fake.submit(&widget_surface(), WIDGET_INPUT, "secret");
    fake.click(&widget_surface(), "[auto]secret");
    let write = fake.calls().last().expect("write call").id;
    fake.fail(write, "failed", "locked");
    assert!(has(&mut fake, "无法复制译文。"));
    assert_eq!(fake.stop(), json!({ "direction": "auto" }));
}
