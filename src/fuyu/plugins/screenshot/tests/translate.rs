mod desk;

use std::sync::Arc;

use desk::Desk;
use fuyu_contracts_ai::codes;
use fuyu_contracts_ai::fake::FakeTranslator;
use fuyu_contracts_ai::translator::{MAX_CHARS, TranslatorV1};
use fuyu_plugin::Failure;
use fuyu_plugin::fake::Fake;
use fuyu_system_capture::pick::{Patching, Then, What};
use fuyu_system_capture::screen::Rect;
use fuyu_system_image::ocr::{Line, Paragraph, Recognized};
use screenshot::Screenshot;

fn read(paragraphs: &[&str]) -> Recognized {
    let paragraphs = paragraphs
        .iter()
        .zip(0..)
        .map(|(text, at)| {
            let bounds = fuyu_system_image::Rect { x: 10, y: 10 + at * 100, width: 300, height: 20 };
            Paragraph { text: (*text).to_owned(), bounds, lines: vec![Line { text: (*text).to_owned(), bounds, words: Vec::new() }] }
        })
        .collect();
    Recognized { text: "x".to_owned(), paragraphs, latin_missing: false }
}

fn start(paragraphs: &[&str]) -> (Desk, Arc<FakeTranslator>, Fake<Screenshot>) {
    let desk = Desk::new();
    let translator = Arc::new(FakeTranslator::default());
    desk.ocr.set_text(read(paragraphs));
    let mut fake = desk.fake().serve::<TranslatorV1>(translator.clone()).start();
    fake.command("region");
    (desk, translator, fake)
}

fn notices(desk: &Desk) -> Vec<String> {
    desk.pick
        .finishes()
        .into_iter()
        .filter_map(|finish| match finish.then {
            Then::GoOn { notice } => Some(notice),
            Then::Close => None,
        })
        .collect()
}

fn texts(patching: &Patching) -> Vec<&str> {
    patching.patches.iter().map(|patch| patch.text.as_str()).collect()
}

#[test]
fn translate_reads_the_picture_sends_the_text_and_lays_the_answer_over_each_paragraph() {
    let (desk, translator, mut fake) = start(&["Hello there", "Second paragraph"]);
    translator.answer(&["你好\n第二段"]);
    desk.press(&mut fake, "translate");

    let sent = translator.translated();
    assert_eq!(sent.len(), 1);
    assert_eq!((sent[0].text.as_str(), sent[0].direction.as_str()), ("Hello there\nSecond paragraph", "auto"));
    assert_eq!(notices(&desk), ["正在翻译…"]);
    let laid = desk.pick.patchings().remove(0);
    assert_eq!(texts(&laid), ["你好", "第二段"]);
    assert_eq!(laid.patches[0].area, Rect { x: 7, y: 7, width: 306, height: 26 });
    assert_eq!(laid.patches[0].size, 20);
    assert!(laid.notice.is_empty());
    assert!(desk.blob.saved().is_empty());

    desk.press(&mut fake, "translate");
    assert_eq!(translator.translated().len(), 1, "switching back and forth sends nothing again");
    assert_eq!(desk.pick.patchings().len(), 2);
    assert_eq!(desk.pick.patchings()[1], laid);
}

#[test]
fn an_answer_with_other_lines_is_asked_again_one_paragraph_at_a_time() {
    let (desk, translator, mut fake) = start(&["one", "two"]);
    translator.answer(&["合成了一行"]);
    translator.answer(&["一"]);
    translator.answer(&["二"]);
    desk.press(&mut fake, "translate");
    let sent: Vec<_> = translator.translated().into_iter().map(|sent| sent.text).collect();
    assert_eq!(sent, ["one\ntwo", "one", "two"]);
    assert_eq!(texts(&desk.pick.patchings()[0]), ["一", "二"]);
}

#[test]
fn a_part_that_failed_is_named_and_only_that_part_is_sent_again() {
    let long = "word ".repeat(MAX_CHARS / 5 - 10);
    let other = "more ".repeat(100);
    let (desk, translator, mut fake) = start(&[long.trim(), other.trim()]);
    translator.answer(&["长段"]);
    translator.fail(Failure::new(codes::RATE_LIMITED, "请求太多了"));
    desk.press(&mut fake, "translate");
    assert_eq!(translator.translated().len(), 2, "each request stays within the limit");
    let laid = desk.pick.patchings().remove(0);
    assert_eq!(texts(&laid), ["长段"]);
    assert_eq!(laid.notice, "有 1 段没译出来（请求太多了），再点一次翻译只补这几段");

    translator.answer(&["另一段"]);
    desk.press(&mut fake, "translate");
    let sent = translator.translated();
    assert_eq!(sent.len(), 3);
    assert_eq!(sent[2].text, other.trim());
    assert_eq!(texts(&desk.pick.patchings()[1]), ["长段", "另一段"]);
}

#[test]
fn nothing_is_laid_when_all_fails_or_there_is_nothing_to_read() {
    let (desk, translator, mut fake) = start(&["Hello"]);
    translator.fail(Failure::new(codes::NO_KEY, "还没有填密钥"));
    desk.press(&mut fake, "translate");
    assert!(desk.pick.patchings().is_empty());
    assert_eq!(notices(&desk), ["正在翻译…", "还没有填密钥"]);

    let (desk, translator, mut fake) = start(&[]);
    desk.press(&mut fake, "translate");
    assert!(translator.translated().is_empty() && desk.pick.patchings().is_empty());
    assert_eq!(notices(&desk), ["正在翻译…", "截图里没有识别到文字"]);
}

#[test]
fn a_picture_is_read_again_after_the_cover_is_gone() {
    let (desk, translator, mut fake) = start(&["Hello"]);
    desk.press(&mut fake, "translate");
    desk.tell(&mut fake, What::Cancelled);
    fake.command("region");
    desk.press(&mut fake, "translate");
    assert_eq!(translator.translated().len(), 2);
}
