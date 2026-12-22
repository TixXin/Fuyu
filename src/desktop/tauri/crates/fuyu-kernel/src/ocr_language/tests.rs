use super::merge::{is_latin_line, merge, wants_latin, ReadLine};
use super::{latin_recognizer, readable_size, reads_cjk, status, OcrWord, Recognizer, Recognizers};

const ROW: f32 = 30.0;

#[test]
fn a_long_screenshot_keeps_its_letters_readable() {
    assert_eq!(readable_size(1080, 14_000), (1080, 14_000));
    assert_eq!(readable_size(3840, 2160), (3840, 2160));
    assert_eq!(readable_size(800, 20_000), (640, 16_000));
    let (width, height) = readable_size(12_000, 8_000);
    assert!(u64::from(width) * u64::from(height) <= 16_000_000 && width > 4_800);
    assert_eq!(readable_size(40_000, 1), (16_000, 1));
}

fn word(text: &str, x: f32, row: f32) -> OcrWord {
    OcrWord { text: text.to_string(), x, y: row * ROW, width: text.chars().count() as f32 * 10.0, height: 20.0 }
}

fn line(row: f32, x: f32, words: &[&str]) -> ReadLine {
    let mut left = x;
    let words: Vec<OcrWord> = words
        .iter()
        .map(|text| {
            let placed = word(text, left, row);
            left += placed.width + 10.0;
            placed
        })
        .collect();
    ReadLine { text: words.iter().map(|word| word.text.as_str()).collect::<Vec<_>>().join(" "), words }
}

fn texts(lines: &[ReadLine]) -> Vec<&str> {
    lines.iter().map(|line| line.text.as_str()).collect()
}

fn recognizers(engine: Option<&str>, installed: &[&str]) -> Recognizers {
    Recognizers {
        engine: engine.map(str::to_string),
        installed: installed.iter().map(|tag| Recognizer { tag: tag.to_string(), name: tag.to_uppercase() }).collect(),
    }
}

#[test]
fn chinese_japanese_and_korean_engines_are_the_ones_that_need_help() {
    assert!(reads_cjk("zh-Hans-CN"));
    assert!(reads_cjk("zh-TW"));
    assert!(reads_cjk("ja"));
    assert!(reads_cjk("ko-KR"));
    assert!(!reads_cjk("en-US"));
    assert!(!reads_cjk("ru-RU"));
}

#[test]
fn english_is_picked_before_other_latin_recognizers() {
    assert_eq!(latin_recognizer(["zh-Hans-CN", "fr-FR", "en-GB", "en-US"]), Some("en-GB"));
    assert_eq!(latin_recognizer(["zh-Hans-CN", "de-DE", "fr-FR"]), Some("fr-FR"));
    assert_eq!(latin_recognizer(["zh-Hans-CN", "ja-JP", "ru-RU"]), None);
    assert_eq!(latin_recognizer([]), None);
}

#[test]
fn a_chinese_only_computer_is_told_english_is_missing() {
    let told = status(recognizers(Some("zh-Hans-CN"), &["zh-Hans-CN"]));
    assert_eq!(serde_json::to_value(&told).expect("serializes"), serde_json::json!({
        "installed": [{ "tag": "zh-Hans-CN", "name": "ZH-HANS-CN" }],
        "latin": null,
        "latinMissing": true,
    }));
}

#[test]
fn nothing_is_missing_once_english_is_installed_or_the_engine_is_not_cjk() {
    let with_english = status(recognizers(Some("zh-Hans-CN"), &["zh-Hans-CN", "en-US"]));
    assert_eq!((with_english.latin.as_deref(), with_english.latin_missing), (Some("en-US"), false));
    let english_engine = status(recognizers(Some("en-US"), &["en-US"]));
    assert_eq!((english_engine.latin, english_engine.latin_missing), (None, false));
    let unknown = status(Recognizers::default());
    assert_eq!((unknown.latin, unknown.latin_missing), (None, false));
}

#[test]
fn a_line_is_latin_when_it_has_letters_and_no_chinese() {
    assert!(is_latin_line("The quick brown foxjumps ove r"));
    assert!(is_latin_line("Café 2026"));
    assert!(is_latin_line("OK"));
    assert!(!is_latin_line("发票 Invoice 2026 年"));
    assert!(!is_latin_line("かな text"));
    assert!(!is_latin_line("2026-12-06 12:30"));
    assert!(!is_latin_line("A"));
    assert!(!is_latin_line("《"));
}

#[test]
fn the_second_pass_runs_only_for_a_cjk_engine_that_saw_a_latin_line() {
    let english = [line(0.0, 0.0, &["你好"]), line(1.0, 0.0, &["hello", "wor", "ld"])];
    let chinese = [line(0.0, 0.0, &["你好", "世界"]), line(1.0, 0.0, &["发票", "Invoice"])];
    assert!(wants_latin("zh-Hans-CN", &english));
    assert!(!wants_latin("zh-Hans-CN", &chinese));
    assert!(!wants_latin("en-US", &english));
    assert!(!wants_latin("zh-Hans-CN", &[]));
}

#[test]
fn an_english_paragraph_is_taken_from_the_english_engine() {
    let first = vec![line(0.0, 0.0, &["The", "quick", "brown", "foxjumps", "ove", "r"]), line(1.0, 0.0, &["the", "lazy", "dog", "tO"])];
    let latin = vec![line(0.0, 0.0, &["The", "quick", "brown", "fox", "jumps", "over"]), line(1.0, 0.0, &["the", "lazy", "dog", "to"])];
    assert_eq!(texts(&merge(first, latin)), ["The quick brown fox jumps over", "the lazy dog to"]);
}

#[test]
fn lines_only_the_english_engine_found_come_back_in_reading_order() {
    let first = vec![line(0.0, 0.0, &["Fi", "rst"]), line(3.0, 0.0, &["Fourth"])];
    let latin = vec![line(0.0, 0.0, &["First"]), line(1.0, 0.0, &["Second"]), line(2.0, 0.0, &["Third"]), line(3.0, 0.0, &["Fourth"])];
    assert_eq!(texts(&merge(first, latin)), ["First", "Second", "Third", "Fourth"]);
}

#[test]
fn a_line_the_english_engine_missed_stays() {
    let first = vec![line(0.0, 0.0, &["Title"]), line(1.0, 0.0, &["12:30"]), line(2.0, 0.0, &["Body", "te", "xt"])];
    let latin = vec![line(2.0, 0.0, &["Body", "text"])];
    assert_eq!(texts(&merge(first, latin)), ["Title", "12:30", "Body text"]);
}

#[test]
fn a_stray_mark_over_english_text_goes_with_the_line_it_sat_on() {
    let first = vec![line(0.0, 0.0, &["several", "li", "nes"]), line(0.0, 200.0, &["《"])];
    let latin = vec![line(0.0, 0.0, &["several", "lines", "that", "wrap"])];
    assert_eq!(texts(&merge(first, latin)), ["several lines that wrap"]);
}

#[test]
fn chinese_and_mixed_lines_keep_the_first_reading() {
    let first = vec![line(0.0, 0.0, &["发", "票", "Invoice", "2026", "年"]), line(1.0, 0.0, &["Total", "amou", "nt"]), line(2.0, 0.0, &["合", "计"])];
    let latin = vec![line(0.0, 0.0, &["EJ", "Invoice", "2026", "#"]), line(1.0, 0.0, &["Total", "amount"]), line(2.0, 0.0, &["ñ", "it"])];
    assert_eq!(texts(&merge(first, latin)), ["发 票 Invoice 2026 年", "Total amount", "合 计"]);
}

#[test]
fn in_a_mixed_picture_the_english_engine_only_replaces_and_never_adds() {
    let first = vec![line(0.0, 0.0, &["设", "置"]), line(1.0, 0.0, &["Sett", "ings"])];
    let latin = vec![line(1.0, 0.0, &["Settings"]), line(4.0, 0.0, &["lJ", "o"])];
    assert_eq!(texts(&merge(first, latin)), ["设 置", "Settings"]);
}

#[test]
fn english_words_beside_a_chinese_line_survive_without_the_garbage_over_it() {
    let first = vec![line(0.0, 0.0, &["姓", "名"]), line(0.0, 300.0, &["Jo", "hn"])];
    let latin = vec![ReadLine { text: "#Z John".to_string(), words: vec![word("#Z", 0.0, 0.0), word("John", 300.0, 0.0)] }];
    assert_eq!(texts(&merge(first, latin)), ["姓 名", "John"]);
}

#[test]
fn two_columns_on_the_same_rows_stay_left_before_right() {
    let first = vec![line(0.0, 0.0, &["左", "栏"]), line(0.0, 400.0, &["ri", "ght"]), line(1.0, 0.0, &["第", "二", "行"]), line(1.0, 400.0, &["co", "lumn"])];
    let latin = vec![line(0.0, 400.0, &["right"]), line(1.0, 400.0, &["column"])];
    assert_eq!(texts(&merge(first, latin)), ["左 栏", "right", "第 二 行", "column"]);
}

#[test]
fn an_empty_english_reading_changes_nothing() {
    let first = vec![line(0.0, 0.0, &["hello", "wor", "ld"])];
    assert_eq!(merge(first.clone(), Vec::new()), first);
}
