use crate::desk::{Desk, engines, translated};
use fuyu_plugin::api::{Inbound, UserAct};
use fuyu_plugin::fake::Fake;
use fuyu_plugin::view::{Level, Tone};
use fuyu_plugin::{Closed, Failure, Point, Surface};
use fuyu_system_capture::pick::{Picked, ScreenPickV1, Then, What};
use fuyu_system_image::Error;
use fuyu_system_input::clipboard::Content;
use fuyu_system_input::selection::Selection;
use translation::{PEEK, RESULT, Translation, surface};

fn line_text(fake: &Fake<Translation>) -> String {
    fake.line(PEEK)
        .map(|line| line.spans.into_iter().map(|span| span.text).collect::<String>())
        .unwrap_or_default()
}

fn failed(fake: &Fake<Translation>) -> String {
    let line = fake.line(PEEK).expect("line");
    assert_eq!(line.level, Level::Urgent);
    assert_eq!(line.spans.first().map(|span| span.tone), Some(Tone::Warn));
    line.spans.into_iter().map(|span| span.text).collect()
}

fn click_line(fake: &mut Fake<Translation>) {
    let line = fake.line(PEEK).expect("line");
    assert!(!line.on.is_empty());
    fake.act(&Surface::new(Point::Line, PEEK), UserAct::new(line.on));
}

fn expire_line(fake: &mut Fake<Translation>) {
    fake.send(Inbound::Closed { surface: Surface::new(Point::Line, PEEK), why: Closed::Expired });
}

fn select(fake: &mut Fake<Translation>, text: &str) {
    fake.command_with("selection", &Selection::text(text));
}

#[test]
fn a_selection_is_shown_on_one_line_for_eight_seconds() {
    let desk = Desk::new();
    desk.translator.answer(&["first line\n\n  second"]);
    let mut fake = desk.start();
    select(&mut fake, "  第一行\n第二行 ");
    assert_eq!(desk.asked(), [("auto".to_owned(), "第一行\n第二行".to_owned())]);
    assert_eq!(line_text(&fake), "first line second");
    let shown = fake.line(PEEK).expect("line");
    assert_eq!((shown.ttl_ms, shown.level), (8_000, Level::Active));
}

#[test]
fn a_long_line_is_cut_but_the_page_gets_all_of_it() {
    let desk = Desk::new();
    let long = "word ".repeat(100);
    desk.translator.answer(&[&long]);
    let mut fake = desk.start();
    select(&mut fake, "原文");
    let cut = line_text(&fake);
    assert!(cut.chars().count() <= 64 && cut.ends_with('…'));
    click_line(&mut fake);
    assert_eq!(desk.island.asked(), [Some("main".to_owned())]);
    assert!(fake.line(PEEK).is_none());
    let texts = fake.texts(&surface());
    assert!(texts.contains(&"原文".to_owned()) && texts.contains(&long));
}

#[test]
fn opening_the_page_while_the_line_is_there_brings_it_along() {
    let desk = Desk::new();
    desk.copy("on the clipboard");
    let mut fake = desk.start();
    select(&mut fake, "picked");
    fake.show(&surface());
    assert!(fake.texts(&surface()).contains(&"[auto]picked".to_owned()));
    assert!(fake.line(PEEK).is_none());

    let mut later = desk.start();
    select(&mut later, "picked");
    expire_line(&mut later);
    later.show(&surface());
    assert!(later.texts(&surface()).contains(&"on the clipboard".to_owned()));
}

#[test]
fn a_draft_is_not_replaced_by_opening_the_page() {
    let desk = Desk::new();
    let mut fake = desk.start();
    fake.type_into(&surface(), "source", "my draft");
    select(&mut fake, "picked");
    fake.show(&surface());
    assert!(fake.texts(&surface()).contains(&"my draft".to_owned()));
    assert!(fake.line(PEEK).is_some());
}

#[test]
fn the_later_selection_wins() {
    let desk = Desk::new();
    let mut fake = desk.without_translator().start();
    let engines_call = fake.calls()[0].id;
    fake.reply(engines_call, &engines(true));
    select(&mut fake, "one");
    let first = fake.calls()[0].id;
    select(&mut fake, "two");
    let calls = fake.calls().to_vec();
    assert_eq!(calls.len(), 1);
    fake.reply(first, &translated("late"));
    assert!(fake.line(PEEK).is_none());
    fake.reply(calls[0].id, &translated("zwei"));
    assert_eq!(line_text(&fake), "zwei");
}

#[test]
fn what_could_not_be_read_is_explained_and_the_clipboard_left_alone() {
    let desk = Desk::new();
    desk.copy("old words");
    let mut fake = desk.start();
    fake.command_with("selection", &Selection::Elevated);
    assert_eq!(failed(&fake), "那个窗口以管理员身份运行，读不到选中的文字");
    fake.command_with("selection", &Selection::Unsaved);
    assert_eq!(failed(&fake), "没有取选中的文字：会弄丢剪贴板里的内容");
    fake.command_with("selection", &Selection::Busy);
    assert_eq!(failed(&fake), "没有取选中的文字：会弄丢剪贴板里的内容");
    select(&mut fake, " \n ");
    assert_eq!(failed(&fake), "没有可翻译的文字");
    assert!(desk.asked().is_empty());
}

#[test]
fn an_unknown_or_broken_selection_never_reads_the_clipboard() {
    let desk = Desk::new();
    desk.copy("copied words");
    let mut fake = desk.start();
    fake.command_with("selection", &serde_json::json!({"got":"protected"}));
    fake.command_with("selection", &serde_json::json!({"got":"text","text":17}));
    fake.command_with("selection", &serde_json::Value::Null);
    assert!(desk.asked().is_empty());
    assert!(fake.line(PEEK).is_none());
}

#[test]
fn without_a_selection_the_copied_text_is_translated_in_ordinary_windows() {
    let desk = Desk::new();
    desk.copy("copied words");
    let mut fake = desk.start();
    fake.command_with("selection", &Selection::Nothing);
    assert_eq!(line_text(&fake), "[auto]copied words");
    for file in ["WindowsTerminal.exe", "KeePassXC.exe"] {
        desk.front(file);
        fake.command_with("selection", &Selection::Nothing);
        assert_eq!(failed(&fake), "没有可翻译的文字");
    }
    assert_eq!(desk.asked().len(), 1);
}

#[test]
fn private_and_secret_copies_are_never_sent_instead_of_a_selection() {
    let desk = Desk::new();
    let mut fake = desk.start();
    let key = format!("sk-{}", "a1B2".repeat(6));
    for (text, private) in [("hidden", true), (key.as_str(), false), ("", false)] {
        desk.clipboard.copy(Content::text(text), private);
        fake.command_with("selection", &Selection::Nothing);
        assert_eq!(failed(&fake), "没有可翻译的文字");
    }
    desk.copy_picture();
    fake.command_with("selection", &Selection::Nothing);
    assert_eq!(failed(&fake), "没有可翻译的文字");
    assert!(desk.asked().is_empty());
}

#[test]
fn without_a_key_the_text_waits_for_the_page() {
    let desk = Desk::new();
    desk.translator.set_engines(engines(false));
    let mut fake = desk.start();
    select(&mut fake, "picked");
    assert_eq!(failed(&fake), "先在「设置 → AI 服务」里配置密钥");
    assert!(desk.asked().is_empty());
    fake.show(&surface());
    assert!(fake.texts(&surface()).contains(&"picked".to_owned()));
}

#[test]
fn a_picked_area_is_read_translated_and_let_go() {
    let desk = Desk::new();
    desk.sees("on the screen");
    let mut fake = desk.start();
    fake.command("region");
    assert!(desk.pick.opens()[0].quick);
    let blob = desk.shoot(&mut fake, 1);
    assert_eq!(line_text(&fake), "[auto]on the screen");
    assert!(!desk.holds(blob));
    let finishes = desk.pick.finishes();
    assert!(finishes.len() == 1 && finishes[0].session == 1 && finishes[0].then == Then::Close);
    assert_eq!(desk.clipboard.content(), Content::default());
}

#[test]
fn a_picture_without_text_or_without_a_language_is_explained() {
    let desk = Desk::new();
    let mut fake = desk.start();
    fake.command("region");
    desk.shoot(&mut fake, 1);
    assert_eq!(failed(&fake), "没有可翻译的文字");
    desk.ocr.set_failure(Some(Error::unsupported("no language")));
    fake.command("region");
    desk.shoot(&mut fake, 2);
    assert_eq!(failed(&fake), "认不了字：Windows 没装文字识别的语言，解决办法在设置的「截图」里");
}

#[test]
fn with_the_ai_services_off_a_picked_area_says_so() {
    let desk = Desk::new();
    desk.sees("words");
    let mut fake = desk.start();
    fake.command("region");
    desk.translator.fail(Failure::new(Failure::NOT_READY, "off"));
    desk.shoot(&mut fake, 1);
    assert_eq!(failed(&fake), "AI 服务当前不可用，暂时无法翻译截图");
    desk.translator.fail(Failure::new(Failure::NOT_READY, "off"));
    select(&mut fake, "words");
    assert_eq!(failed(&fake), "AI 服务当前不可用");
}

#[test]
fn a_missing_screen_recording_permission_is_named() {
    let said = [
        ("zh", "先在「系统设置 → 隐私与安全性」里允许浮屿「屏幕录制」"),
        ("en", "Allow Screen Recording for Fuyu in System Settings first"),
    ];
    for (locale, body) in said {
        let desk = Desk::new();
        let mut fake = desk.without_pick().locale(locale).system("macos").start();
        fake.command("region");
        let open = fake.calls()[0].id;
        fake.fail(open, "os-permission", "screen recording is not allowed");
        assert_eq!(failed(&fake), body);

        fake.command("region");
        let open = fake.calls()[0].id;
        fake.fail(open, "failed", "the screen is locked");
        assert!(!failed(&fake).is_empty() && failed(&fake) != body);
    }
}

#[test]
fn giving_up_and_pictures_nobody_waits_for_change_nothing() {
    let desk = Desk::new();
    desk.sees("words");
    let mut fake = desk.start();
    fake.command("region");
    fake.emit(ScreenPickV1::picked(), &Picked::new(1, What::Cancelled));
    let stray = desk.shoot(&mut fake, 9);
    assert!(!desk.holds(stray));
    assert!(fake.line(PEEK).is_none() && desk.asked().is_empty());
    desk.pick.set_busy(true);
    fake.command("region");
    assert!(fake.line(PEEK).is_none());
}

#[test]
fn neither_the_text_nor_the_translation_is_kept() {
    let desk = Desk::new();
    let mut fake = desk.start();
    select(&mut fake, "picked");
    fake.submit(&surface(), "source", "typed");
    assert_eq!(fake.stop(), serde_json::json!({ "direction": "auto" }));
}

#[test]
fn without_the_permission_it_says_where_to_give_it_and_leaves_the_clipboard_alone() {
    for (locale, said) in [("zh", "先在「系统设置 → 隐私与安全性 → 辅助功能」里允许浮屿"), ("en", "Allow Accessibility for Fuyu in System Settings first")] {
        let desk = Desk::new();
        desk.copy("old words");
        let mut fake = desk.fake().system("macos").locale(locale).start();
        fake.command_with("selection", &Selection::Unpermitted);
        assert_eq!(failed(&fake), said);
        assert!(desk.asked().is_empty());
    }
}

#[test]
fn the_translation_can_come_up_by_the_pointer_and_still_opens_in_full() {
    let desk = Desk::new();
    desk.translator.answer(&["first line\n\n  second"]);
    let mut fake = desk.fake().setting("resultIn", "pointer").start();
    select(&mut fake, "原文");
    assert!(fake.line(PEEK).is_none());
    let said = fake.banner(RESULT).expect("a banner");
    assert_eq!((said.title.as_str(), said.near_pointer), ("first line second", true));
    fake.act(&Surface::new(Point::Banner, RESULT), UserAct::new(said.on));
    assert_eq!(desk.island.asked(), [Some("main".to_owned())]);
    assert!(fake.banner(RESULT).is_none());
}
