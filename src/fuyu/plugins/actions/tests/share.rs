mod support;

use actions::{check_action, file_name, from_link, link};
use fuyu_system_data::fs::KnownDirs;
use serde_json::Value;
use support::{COPY, Desk, ID, page, sample};

fn parsed(text: &str) -> Value {
    serde_json::from_str(text).unwrap_or_default()
}

#[test]
fn a_share_link_comes_back_as_the_same_action() {
    for text in [COPY.to_owned(), sample("exchange-rate"), sample("timestamp")] {
        let link = link(&text).expect("short enough for a link");
        assert!(link.starts_with("fuyu://action/import?d="));
        assert_eq!(parsed(&from_link(&link).expect("readable")), parsed(&text));
    }
}

#[test]
fn an_action_too_large_for_a_link_has_none() {
    let filler: String = (0..3000u32).map(|n| format!("{:x}", n.wrapping_mul(2_654_435_761))).collect();
    let text = COPY.replace("\"ran\"", &format!("\"{filler}\""));
    assert_eq!(link(&text), None);
}

#[test]
fn a_broken_link_is_not_read() {
    let good = link(COPY).unwrap_or_default();
    for bad in ["fuyu://action/import?d=!!!", "fuyu://action/import?d=YWJj", "https://example.com/?d=1", &format!("{good}&d=1"), &good[..good.len() - 8]] {
        assert_eq!(from_link(bad), None, "{bad}");
    }
}

#[test]
fn file_names_are_safe() {
    assert_eq!(file_name("a/b:c*?\"<>|d", "local/x"), "a b c d.fuyuaction");
    assert_eq!(file_name("..", "local/abcd1234"), "abcd1234.fuyuaction");
}

#[test]
fn every_official_sample_passes_the_check() {
    for name in ["base64", "bing-search", "exchange-rate", "github-search", "json-format", "summarize-todo", "timestamp", "translate-copy", "url-codec"] {
        let problems = check_action(&parsed(&sample(name)));
        assert!(problems.is_empty(), "{name}: {problems:?}");
    }
}

#[test]
fn a_pasted_link_is_shown_before_anything_is_added() {
    let mut desk = Desk::new();
    desk.click("导入");
    desk.fake.type_into(&page(), "import", &link(COPY).unwrap_or_default());
    desk.click("查看");
    let texts = desk.texts();
    assert!(texts.contains("会把结果复制到剪贴板") && texts.contains("没有经过市场审核"), "{texts}");
    desk.click("取消");
    assert!(desk.texts().contains("还没有动作"));
}

#[test]
fn a_dropped_file_is_read_and_export_never_overwrites() {
    let mut desk = Desk::new();
    desk.services.files.put("C:/in/one.fuyuaction", COPY);
    desk.services.files.set_known(KnownDirs { downloads: Some("C:/Users/someone/Downloads".into()), ..KnownDirs::default() });
    desk.click("导入");
    desk.drop_files(&["C:/in/one.fuyuaction"]);
    desk.click("导入");
    desk.click("导出");
    desk.click("导出");
    let first = desk.services.files.file("C:/Users/someone/Downloads/试验.fuyuaction").expect("exported");
    assert_eq!(parsed(&String::from_utf8_lossy(&first)), parsed(COPY));
    assert!(desk.services.files.file("C:/Users/someone/Downloads/试验 (2).fuyuaction").is_some());
    desk.click("复制链接");
    assert_eq!(desk.clipboard(), link(&desk_text(&mut desk)));
}

fn desk_text(desk: &mut Desk) -> String {
    let state = desk.fake.saved().cloned().unwrap_or_default();
    state["library"]["actions"][ID]["text"].as_str().unwrap_or_default().to_owned()
}

#[test]
fn something_that_is_not_an_action_is_not_offered_for_import() {
    let mut desk = Desk::new();
    desk.click("导入");
    desk.fake.type_into(&page(), "import", r#"{"format":1,"id":"local/cccccccc","title":"x","accepts":{"input":"none"},"steps":[{"type":"eval","code":"1"}]}"#);
    desk.click("查看");
    let texts = desk.texts();
    assert!(texts.contains("steps[0].type"), "{texts}");
    assert!(!desk.fake.texts(&page()).iter().any(|text| text == "导入"), "{texts}");
}
