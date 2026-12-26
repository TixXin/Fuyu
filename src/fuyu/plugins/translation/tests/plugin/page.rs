use std::collections::BTreeMap;
use std::sync::Arc;

use crate::desk::{Desk, OWN, engines, translated};
use fuyu_contracts_ai::codes;
use fuyu_contracts_ai::translator::TranslatorV1;
use fuyu_contracts_island::Hold;
use fuyu_plugin::view::{Action, Node, Tone};
use fuyu_plugin::api::{Edit, UserAct};
use fuyu_plugin::fake::{Fake, assert_texts};
use fuyu_plugin::{Failure, Plugin};
use fuyu_system_base::blob::BlobV1;
use fuyu_system_input::clipboard::{Content, Data};
use fuyu_system_legacy::{FakeLegacy, LegacyV1};
use serde_json::json;
use translation::{Act, Translation, header_surface, surface, window_surface};

fn has(fake: &mut Fake<Translation>, text: &str) -> bool {
    fake.texts(&surface()).iter().any(|shown| shown == text)
}

fn turn(fake: &mut Fake<Translation>, act: &Act, to: &str) {
    let act = UserAct { action: Action::of(act), list: None, row: None, value: Some(to.into()) };
    fake.act(&surface(), act);
}

fn direction(fake: &mut Fake<Translation>) -> String {
    fake.saved().map_or_else(|| "auto".to_owned(), |state| state["direction"].as_str().unwrap_or_default().to_owned())
}

#[test]
fn both_languages_have_the_same_texts() {
    assert_texts(Translation::TEXT);
}

#[test]
fn typed_text_is_translated_on_submit() {
    let desk = Desk::new();
    let mut fake = desk.start();
    fake.type_into(&surface(), "source", " hello ");
    assert!(desk.asked().is_empty());
    assert!(has(&mut fake, "5 字"));
    fake.submit(&surface(), "source", " hello there ");
    assert_eq!(desk.asked(), [("auto".to_owned(), "hello there".to_owned())]);
    assert!(has(&mut fake, "[auto]hello there"));
}

#[test]
fn its_own_window_starts_empty_each_time_but_keeps_what_was_handed_to_it() {
    let desk = Desk::new();
    let mut fake = desk.fake().setting("openIn", "window").setting("pasteClipboardOnOpen", false).start();
    let window = window_surface();
    fake.show(&window);
    fake.submit(&window, "source", "hello");
    assert!(fake.texts(&window).iter().any(|text| text == "[auto]hello"));
    fake.hide(&window);
    fake.show(&window);
    assert!(!fake.texts(&window).iter().any(|text| text == "[auto]hello"));
    fake.hide(&window);
    fake.act(&surface(), UserAct { action: Action::of(&Act::WidgetTyped), value: Some("good day".into()), ..UserAct::default() });
    fake.act(&surface(), UserAct { action: Action::of(&Act::WidgetOpen), ..UserAct::default() });
    let opened: Vec<_> = desk.island.windows_asked().into_iter().map(|asked| asked.window).collect();
    assert_eq!(opened, ["window"]);
    assert!(desk.island.asked().is_empty());
    fake.show(&window);
    fake.click(&window, "翻译");
    assert!(fake.texts(&window).iter().any(|text| text == "[auto]good day"));
}

#[test]
fn nothing_and_too_much_are_not_sent() {
    let desk = Desk::new();
    let mut fake = desk.start();
    fake.click(&surface(), "翻译");
    assert!(has(&mut fake, "先输入要翻译的文字"));
    fake.submit(&surface(), "source", &"字".repeat(5_001));
    assert!(has(&mut fake, "单次最多翻译 5000 个字符。"));
    assert!(desk.asked().is_empty());
    fake.submit(&surface(), "source", &"字".repeat(5_000));
    assert_eq!(desk.asked().len(), 1);
}

#[test]
fn languages_are_chosen_and_swapped_and_only_they_are_kept() {
    let desk = Desk::new();
    let mut fake = desk.start();
    fake.submit(&surface(), "source", "secret words");
    turn(&mut fake, &Act::Source, "en");
    assert_eq!(direction(&mut fake), "en-zh");
    turn(&mut fake, &Act::Target, "ja");
    fake.click(&surface(), "互换语言");
    fake.click(&surface(), "翻译");
    assert_eq!(desk.asked().last().map(|one| one.0.as_str()), Some("ja-en"));
    assert_eq!(fake.stop(), json!({ "direction": "ja-en" }));
}

#[test]
fn a_broken_direction_becomes_automatic() {
    let desk = Desk::new();
    let mut fake = desk.fake().state(json!({ "direction": "xx-yy" })).start();
    fake.submit(&surface(), "source", "hi");
    assert_eq!(desk.asked()[0].0, "auto");
}

#[test]
fn a_new_translation_cancels_the_one_before() {
    let desk = Desk::new();
    let mut fake = desk.without_translator().start();
    let engines_call = fake.calls()[0].id;
    fake.reply(engines_call, &engines(true));
    fake.submit(&surface(), "source", "one");
    let first = fake.calls()[0].id;
    fake.submit(&surface(), "source", "one two");
    let calls = fake.calls().to_vec();
    assert_eq!(calls.len(), 1, "the first call is cancelled");
    assert_ne!(calls[0].id, first);
    assert_eq!(calls[0].body["text"], "one two");
    fake.reply(first, &translated("late"));
    assert!(!has(&mut fake, "late"));
    fake.reply(calls[0].id, &translated("done"));
    assert!(has(&mut fake, "done"));
}

#[test]
fn clearing_or_turning_drops_what_is_on_its_way() {
    let desk = Desk::new();
    for swap in [false, true] {
        let mut fake = desk.without_translator().start();
        let engines_call = fake.calls()[0].id;
        fake.reply(engines_call, &engines(true));
        fake.submit(&surface(), "source", "one");
        assert!(has(&mut fake, "正在翻译…"));
        if swap {
            turn(&mut fake, &Act::Target, "fr");
        } else {
            fake.click(&surface(), "清空原文和译文");
            assert!(matches!(fake.take_edits().last(), Some((_, _, Edit::Set(text))) if text.is_empty()));
        }
        assert!(fake.calls().is_empty());
        assert!(!has(&mut fake, "正在翻译…"));
    }
}

#[test]
fn a_failure_says_why_and_can_be_tried_again() {
    let desk = Desk::new();
    let mut fake = desk.start();
    desk.translator.fail(Failure::new(codes::RATE_LIMITED, "DeepSeek 请求太频繁"));
    fake.submit(&surface(), "source", "hi");
    assert!(has(&mut fake, "DeepSeek 请求太频繁"));
    fake.click(&surface(), "重试");
    assert!(has(&mut fake, "[auto]hi"));
    assert!(!has(&mut fake, "DeepSeek 请求太频繁"));
    desk.translator.fail(Failure::new(Failure::NOT_READY, "internal words"));
    fake.click(&surface(), "翻译");
    assert!(has(&mut fake, "AI 服务当前不可用"));
    assert!(!has(&mut fake, "internal words"));
}

#[test]
fn without_a_key_it_says_where_to_add_one_and_sends_nothing() {
    let desk = Desk::new();
    desk.translator.set_engines(engines(false));
    let mut fake = desk.fake().setting("autoTranslate", true).start();
    assert!(has(&mut fake, "还没有配置深度求索的密钥"));
    fake.submit(&surface(), "source", "hi");
    assert!(has(&mut fake, "在「设置 → AI 服务」里填好密钥就能翻译"));
    assert!(desk.asked().is_empty());
    assert!(desk.timer.waits().is_empty());

    desk.translator.set_engines(engines(true));
    fake.emit(TranslatorV1::changed(), &());
    assert!(!has(&mut fake, "还没有配置深度求索的密钥"));
    assert!(has(&mut fake, "[auto]hi"));
}

#[test]
fn the_way_to_the_key_and_back_keeps_the_text() {
    let desk = Desk::new();
    desk.translator.set_engines(engines(false));
    let mut fake = desk.start();
    fake.show(&surface());
    fake.click(&surface(), "去设置");
    assert_eq!(desk.island.settings_asked(), ["@fuyu/ai-services"]);
    assert!(desk.timer.waits().is_empty(), "nothing to keep");

    fake.submit(&surface(), "source", "hi");
    fake.click(&surface(), "去设置");
    assert_eq!(desk.timer.waits(), [3_600_000]);
    fake.hide(&surface());
    desk.translator.set_engines(engines(true));
    fake.click(&surface(), "重试");
    assert!(has(&mut fake, "[auto]hi"), "even when nobody told that the key is there");
    assert!(!has(&mut fake, "去设置"));

    desk.translator.fail(Failure::new(codes::KEY_REJECTED, "DeepSeek 没有接受 API 密钥"));
    fake.click(&surface(), "翻译");
    assert!(has(&mut fake, "DeepSeek 没有接受 API 密钥") && has(&mut fake, "去设置"));
    fake.show(&surface());
    assert!(has(&mut fake, "hi"));
    fake.click(&surface(), "重试");
    assert!(has(&mut fake, "[auto]hi"));
}

#[test]
fn retrying_without_a_key_says_so_again() {
    let desk = Desk::new();
    desk.translator.set_engines(engines(false));
    let mut fake = desk.start();
    fake.submit(&surface(), "source", "hi");
    desk.translator.fail(Failure::new(codes::NO_KEY, "no key"));
    fake.click(&surface(), "重试");
    assert!(has(&mut fake, "还没有配置深度求索的密钥") && has(&mut fake, "重试") && has(&mut fake, "hi"));
}

#[test]
fn the_text_is_kept_while_the_settings_are_open_and_let_go_on_return() {
    let desk = Desk::new();
    desk.translator.set_engines(engines(false));
    let mut fake = Fake::<Translation>::new()
        .serve::<TranslatorV1>(desk.translator.clone())
        .serve::<fuyu_contracts_island::IslandV1>(desk.island.clone())
        .serve::<LegacyV1>(Arc::new(FakeLegacy::default()))
        .start();
    fake.submit(&surface(), "source", "hi");
    fake.click(&surface(), "去设置");
    assert_eq!(fake.calls().iter().map(|call| call.method.as_str()).collect::<Vec<_>>(), ["wait"]);
    fake.show(&surface());
    assert!(fake.calls().is_empty() && has(&mut fake, "hi"));
}

#[test]
fn settings_that_stay_shut_are_mentioned() {
    let desk = Desk::new();
    desk.translator.set_engines(engines(false));
    let mut fake = Fake::<Translation>::new()
        .serve::<TranslatorV1>(desk.translator.clone())
        .serve::<LegacyV1>(Arc::new(FakeLegacy::default()))
        .start();
    fake.submit(&surface(), "source", "hi");
    fake.click(&surface(), "去设置");
    let opening = fake.calls().iter().find(|call| call.method == "settings").map(|call| call.id).unwrap_or_default();
    fake.fail(opening, "not-found", "off");
    assert!(has(&mut fake, "打不开设置，请从托盘打开「设置 → AI 服务」"));
    assert!(fake.calls().is_empty() && has(&mut fake, "hi"));
}

#[test]
fn it_translates_after_a_pause_only_when_asked_to() {
    let desk = Desk::new();
    let mut fake = desk.fake().setting("autoTranslate", true).start();
    fake.type_into(&surface(), "source", "hi");
    assert_eq!(desk.asked(), [("auto".to_owned(), "hi".to_owned())]);
    assert_eq!(desk.timer.waits(), [200]);
    for unchanged in ["hi ", &"x".repeat(5_001), "  "] {
        fake.type_into(&surface(), "source", unchanged);
    }
    assert_eq!(desk.asked().len(), 1);
    fake.type_into(&surface(), "source", "hi");
    turn(&mut fake, &Act::Target, "fr");
    assert_eq!(desk.asked().last(), Some(&("auto-fr".to_owned(), "hi".to_owned())));

    let quiet = Desk::new();
    let mut fake = quiet.start();
    fake.type_into(&surface(), "source", "hi");
    assert!(quiet.timer.waits().is_empty() && quiet.asked().is_empty());
}

#[test]
fn typing_on_starts_the_pause_again() {
    let desk = Desk::new();
    let mut fake = Fake::<Translation>::new()
        .setting("autoTranslate", true)
        .serve::<TranslatorV1>(desk.translator.clone())
        .serve::<LegacyV1>(Arc::new(FakeLegacy::default()))
        .start();
    fake.type_into(&surface(), "source", "h");
    let first = fake.calls()[0].id;
    fake.type_into(&surface(), "source", "hi");
    let calls = fake.calls().to_vec();
    assert_eq!((calls.len(), calls[0].method.as_str()), (1, "wait"));
    fake.reply(first, &());
    assert!(desk.asked().is_empty());
    fake.reply(calls[0].id, &());
    assert_eq!(desk.asked(), [("auto".to_owned(), "hi".to_owned())]);
}

#[test]
fn opening_fills_an_empty_page_from_the_clipboard() {
    let desk = Desk::new();
    desk.copy("copied words");
    let mut fake = desk.start();
    fake.show(&surface());
    assert!(has(&mut fake, "copied words"));
    fake.hide(&surface());
    desk.copy("newer");
    fake.show(&surface());
    assert!(has(&mut fake, "copied words") && !has(&mut fake, "newer"));

    let mut off = desk.fake().setting("pasteClipboardOnOpen", false).start();
    off.show(&surface());
    assert!(!has(&mut off, "newer"));
}

#[test]
fn what_looks_like_a_key_is_filled_in_but_not_sent_by_itself() {
    let desk = Desk::new();
    let mut fake = desk.fake().setting("autoTranslate", true).start();
    let key = format!("sk-{}", "a1B2".repeat(6));
    desk.copy(&key);
    fake.show(&surface());
    assert!(has(&mut fake, &key));
    assert!(desk.asked().is_empty());
    fake.click(&surface(), "翻译");
    assert_eq!(desk.asked().len(), 1);

    let mut fake = desk.fake().setting("autoTranslate", true).start();
    desk.copy("ordinary words");
    fake.show(&surface());
    assert_eq!(desk.asked().len(), 2);
}

#[test]
fn private_content_is_pasted_by_hand_only() {
    let desk = Desk::new();
    desk.clipboard.copy(Content::text("hidden"), true);
    let mut fake = desk.start();
    fake.show(&surface());
    assert!(!has(&mut fake, "hidden"));
    assert!(!has(&mut fake, "剪贴板中没有可粘贴的文本。"));
    fake.click(&surface(), "粘贴最新剪贴板内容");
    assert!(has(&mut fake, "hidden"));
}

#[test]
fn a_copied_picture_is_read_and_let_go() {
    let desk = Desk::new();
    desk.sees("words in a picture");
    let blob = desk.copy_picture();
    let mut fake = desk.start();
    fake.show(&surface());
    assert!(has(&mut fake, "words in a picture"));
    assert!(!desk.holds(blob));
}

#[test]
fn long_copied_text_comes_through_a_blob() {
    let desk = Desk::new();
    let blob = desk.blob.put(OWN, "长".repeat(30_000).into_bytes());
    desk.clipboard.copy(Content { text: Some(Data::Blob(blob)), ..Content::default() }, false);
    let mut fake = desk.start();
    fake.show(&surface());
    assert!(has(&mut fake, "20000 字"));
    assert!(!desk.holds(blob));
}

#[test]
fn a_slow_picture_does_not_replace_what_was_typed_meanwhile() {
    let desk = Desk::new();
    let mut fake = Fake::<Translation>::new()
        .setting("pasteClipboardOnOpen", true)
        .serve::<fuyu_system_input::clipboard::ClipboardV1>(desk.clipboard.clone())
        .serve::<BlobV1>(desk.blob.clone())
        .serve::<TranslatorV1>(desk.translator.clone())
        .serve::<LegacyV1>(Arc::new(FakeLegacy::default()))
        .start();
    desk.copy_picture();
    fake.show(&surface());
    let reading = fake.calls()[0].clone();
    assert_eq!(reading.service, "ocr/v1");
    fake.type_into(&surface(), "source", "typed");
    fake.reply(reading.id, &json!({ "text": "from the picture" }));
    assert!(has(&mut fake, "typed") && !has(&mut fake, "from the picture"));
}

#[test]
fn an_empty_clipboard_is_mentioned_when_pasting_by_hand() {
    let desk = Desk::new();
    let mut fake = desk.start();
    fake.click(&surface(), "粘贴最新剪贴板内容");
    assert!(has(&mut fake, "剪贴板中没有可粘贴的文本。"));
}

#[test]
fn the_translation_is_copied_and_the_mark_goes_with_the_next_one() {
    let desk = Desk::new();
    let mut fake = desk.start();
    fake.submit(&surface(), "source", "hi");
    fake.click(&surface(), "复制译文");
    assert_eq!(desk.clipboard.content(), Content::text("[auto]hi"));
    assert!(has(&mut fake, "已复制"));
    fake.submit(&surface(), "source", "again");
    assert!(!has(&mut fake, "已复制") && has(&mut fake, "复制译文"));
}

#[test]
fn a_copy_that_did_not_work_is_mentioned() {
    let desk = Desk::new();
    let mut fake = Fake::<Translation>::new()
        .serve::<TranslatorV1>(desk.translator.clone())
        .serve::<LegacyV1>(Arc::new(FakeLegacy::default()))
        .start();
    fake.submit(&surface(), "source", "hi");
    fake.click(&surface(), "复制译文");
    let writing = fake.calls().last().map(|call| (call.id, call.method.clone())).unwrap_or_default();
    assert_eq!(writing.1, "write");
    fake.fail(writing.0, "failed", "locked");
    assert!(has(&mut fake, "无法复制译文。") && has(&mut fake, "[auto]hi"));
    assert!(!has(&mut fake, "已复制"));
}

#[test]
fn another_service_drops_what_the_old_one_was_doing() {
    let desk = Desk::new();
    let mut fake = desk.without_translator().start();
    fake.reply(fake.calls()[0].id, &engines(true));
    fake.submit(&surface(), "source", "one");
    fake.emit(TranslatorV1::changed(), &());
    let asked: Vec<_> = fake.calls().iter().map(|call| (call.method.clone(), call.id)).collect();
    assert_eq!(asked.iter().map(|call| call.0.as_str()).collect::<Vec<_>>(), ["translate", "engines"]);
    let mut other = engines(true);
    other.engines[0].id = "openai".to_owned();
    other.chosen = "openai".to_owned();
    fake.reply(asked[1].1, &other);
    assert!(fake.calls().is_empty());
}

#[test]
fn the_page_is_a_tree_the_main_program_takes_in_every_state() {
    let desk = Desk::new();
    let mut fake = desk.fake().locale("en").system("macos").start();
    let Node::Stack(page) = fake.render(&surface()) else {
        panic!("a column expected");
    };
    let source = page.children.iter().find_map(|node| if let Node::Textarea(area) = node { Some(area) } else { None });
    assert!(source.is_some_and(|area| area.enter_submits && area.autofocus));
    assert!(has(&mut fake, "Your translation will appear here"));
}

#[test]
fn the_shortcut_folds_translation_when_it_is_already_there() {
    let desk = Desk::new();
    let mut fake = desk.start();
    fake.show(&surface());
    fake.command("open");
    assert!(desk.island.asked().is_empty());
    fake.pass(1_000);
    fake.command("open");
    assert_eq!(desk.island.asked(), [None]);
    fake.hide(&surface());
    fake.pass(1_000);
    fake.command("open");
    assert_eq!(desk.island.asked(), [None]);
}

#[test]
fn keep_open_with_content_holds_the_island_only_while_there_is_text() {
    let hold = |held| Hold { page: "main".to_owned(), held };
    let desk = Desk::new();
    let mut fake = desk.start();
    fake.submit(&surface(), "source", "hi");
    assert!(desk.island.held().is_empty());

    let desk = Desk::new();
    let mut fake = desk.fake().setting("keepOpenWithContent", true).start();
    fake.type_into(&surface(), "source", "   ");
    assert!(desk.island.held().is_empty());
    fake.type_into(&surface(), "source", "hello");
    fake.type_into(&surface(), "source", "hello world");
    assert_eq!(desk.island.held(), [hold(true)]);
    fake.click(&surface(), "清空原文和译文");
    assert_eq!(desk.island.held(), [hold(true), hold(false)]);
    fake.submit(&surface(), "source", "again");
    assert_eq!(desk.island.held(), [hold(true), hold(false), hold(true)]);
    fake.change_settings(BTreeMap::from([("keepOpenWithContent".to_owned(), json!(false))]));
    assert_eq!(desk.island.held(), [hold(true), hold(false), hold(true), hold(false)]);
    fake.change_settings(BTreeMap::from([("keepOpenWithContent".to_owned(), json!(true))]));
    assert_eq!(desk.island.held(), [hold(true), hold(false), hold(true), hold(false), hold(true)]);
}

#[test]
fn header_button_opens_the_page_and_marks_when_open() {
    let desk = Desk::new();
    let mut fake = desk.start();
    let Node::Button(idle) = fake.render(&header_surface()) else {
        panic!("header button expected");
    };
    assert_eq!(idle.tone, Tone::Plain);
    fake.click(&header_surface(), "翻译");
    assert_eq!(desk.island.asked(), [Some("main".to_owned())]);
    fake.show(&surface());
    let Node::Button(active) = fake.render(&header_surface()) else {
        panic!("header button expected");
    };
    assert_eq!(active.tone, Tone::Accent);
}

#[test]
fn open_command_is_listed_in_the_tray() {
    let manifest = include_str!("../../Cargo.toml");
    assert!(manifest.contains(r#"id = "open""#) && manifest.contains("in_tray = true"));
}

#[test]
fn settings_that_stay_shut_are_found_where_this_system_keeps_fuyu() {
    for (system, there, elsewhere) in [("windows", "从托盘打开", "菜单栏"), ("macos", "从菜单栏图标打开", "托盘")] {
        let desk = Desk::new();
        desk.translator.set_engines(engines(false));
        let mut fake = Fake::<Translation>::new()
            .system(system)
            .serve::<TranslatorV1>(desk.translator.clone())
            .serve::<LegacyV1>(Arc::new(FakeLegacy::default()))
            .start();
        fake.submit(&surface(), "source", "hi");
        fake.click(&surface(), "去设置");
        let opening = fake.calls().iter().find(|call| call.method == "settings").map(|call| call.id).unwrap_or_default();
        fake.fail(opening, "not-found", "off");
        let texts = fake.texts(&surface()).join(" ");
        assert!(texts.contains(there) && !texts.contains(elsewhere), "{texts}");
    }
}
