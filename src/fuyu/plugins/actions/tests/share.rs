mod support;

use actions::{check_action, file_name, from_link, link};
use fuyu_contracts_island::Handed;
use fuyu_plugin::api::UserAct;
use fuyu_system_data::fs::KnownDirs;
use serde_json::Value;
use support::{COPY, Desk, ID, action, page, sample};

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

fn saved_action_count(desk: &Desk) -> usize {
    desk.fake
        .saved()
        .and_then(|state| state["library"]["actions"].as_object())
        .map_or(0, |actions| actions.len())
}

#[test]
fn a_handed_link_opens_preview_and_never_imports_or_runs_automatically() {
    let mut desk = Desk::new();
    let encoded = link(COPY).expect("link").strip_prefix("fuyu://action/import?").unwrap().to_owned();
    let handed = Handed::Link { link: format!("FUYU://ACTION/IMPORT/?from=web&{encoded}#section") };
    desk.fake.command_with("import", &handed);

    let texts = desk.texts();
    assert!(texts.contains("会把结果复制到剪贴板"), "{texts}");
    assert!(texts.contains("没有经过市场审核"), "{texts}");
    assert_eq!(saved_action_count(&desk), 0, "handed link must never auto-import");
    assert!(!desk.ran(), "handed link must never auto-run");

    desk.click("导入");
    assert_eq!(saved_action_count(&desk), 1);
    assert!(!desk.ran(), "importing an action must still require confirmation before running");
}

#[test]
fn a_handed_file_opens_preview_and_never_imports_or_runs_automatically() {
    let mut desk = Desk::new();
    let handed = Handed::File { name: "demo.fuyuaction".into(), text: COPY.into() };
    desk.fake.command_with("import", &handed);

    let texts = desk.texts();
    assert!(texts.contains("会把结果复制到剪贴板"), "{texts}");
    assert!(texts.contains("没有经过市场审核"), "{texts}");
    assert_eq!(saved_action_count(&desk), 0, "handed file must never auto-import");
    assert!(!desk.ran(), "handed file must never auto-run");

    desk.click("导入");
    assert_eq!(saved_action_count(&desk), 1);
    assert!(!desk.ran());
}

#[test]
fn a_handed_import_never_overwrites_an_unsaved_draft() {
    let mut desk = Desk::new();
    desk.click("新建");
    let draft = r#"{"format":1,"id":"local/draft123","title":"我的草稿","accepts":{"input":"none"},"steps":[]}"#;
    desk.fake.type_into(&page(), "draft-new", draft);

    let handed = Handed::Link { link: link(COPY).expect("link") };
    desk.fake.command_with("import", &handed);

    let texts = desk.texts();
    assert!(texts.contains("我的草稿"), "unsaved draft was lost: {texts}");
    assert!(texts.contains("有一个动作等着导入"), "{texts}");
    assert!(!texts.contains("查看导入"), "{texts}");
    assert_eq!(saved_action_count(&desk), 0);
    assert!(!desk.ran());

    desk.click("取消");
    desk.click("查看导入");
    let preview = desk.texts();
    assert!(preview.contains("会把结果复制到剪贴板"), "{preview}");
    assert_eq!(saved_action_count(&desk), 0, "opening waiting import must still wait for user click");
}

#[test]
fn a_bad_handed_link_shows_the_reason_and_cannot_be_imported() {
    for bad in ["fuyu://action/import?d=!!!", "fuyu://action/import", "fuyu://action/import?d="] {
        let mut desk = Desk::new();
        desk.fake.command_with("import", &Handed::Link { link: bad.into() });
        let texts = desk.texts();
        assert!(texts.contains("链接读不出来"), "{bad}: {texts}");
        assert!(!desk.fake.texts(&page()).iter().any(|text| text == "导入"), "{bad}: {texts}");
        assert_eq!(saved_action_count(&desk), 0);
    }
}

#[test]
fn two_handed_files_are_both_kept_for_review() {
    let mut desk = Desk::new();
    let second = action("local/bbbbbbbb", r#""accepts":{"input":"none"},"steps":[{"type":"show","text":"second-one"}]"#);
    desk.fake.command_with("import", &Handed::File { name: "one.fuyuaction".into(), text: COPY.into() });
    desk.fake.command_with("import", &Handed::File { name: "two.fuyuaction".into(), text: second });

    let first_view = desk.texts();
    assert!(first_view.contains("local/aaaaaaaa"), "{first_view}");
    assert!(first_view.contains("有一个动作等着导入"), "{first_view}");
    assert_eq!(saved_action_count(&desk), 0);

    desk.click("查看导入");
    let second_view = desk.texts();
    assert!(second_view.contains("local/bbbbbbbb"), "{second_view}");
    assert_eq!(saved_action_count(&desk), 0);
}

const DRAFT: &str = r#"{"format":1,"id":"local/draft123","title":"my own draft","accepts":{"input":"none"},"steps":[]}"#;

fn file(id: &str) -> Handed {
    let text = format!(r#"{{"format":1,"id":"{id}","title":"trial","accepts":{{"input":"none"}},"steps":[{{"type":"show","text":"hi"}}]}}"#);
    Handed::File { name: "a.fuyuaction".into(), text }
}

fn on_button(tree: &Value, label: &str) -> Option<Value> {
    match tree {
        Value::Object(entries) if entries.get("label").and_then(Value::as_str) == Some(label) => entries.get("onPress").or_else(|| entries.get("on")).cloned(),
        Value::Object(entries) => entries.values().find_map(|value| on_button(value, label)),
        Value::Array(items) => items.iter().find_map(|value| on_button(value, label)),
        _ => None,
    }
}

#[test]
fn a_waiting_import_cannot_be_opened_over_a_draft() {
    let words = [("zh-CN", "新建", "查看导入", "取消", "存好或关掉草稿后再看"), ("en", "New", "Review import", "Cancel", "Save or close the draft first")];
    for (locale, new, review, cancel, told) in words {
        let mut desk = Desk::spoken(locale);
        desk.fake.command_with("import", &file("local/aaaaaaaa"));
        desk.fake.command_with("import", &file("local/bbbbbbbb"));
        desk.fake.audit(&page());
        let tree = serde_json::to_value(desk.fake.render(&page())).expect("tree");
        let open = serde_json::from_value(on_button(&tree, review).expect("no button")).expect("action");

        desk.click(cancel);
        desk.click(new);
        desk.fake.type_into(&page(), "draft-new", DRAFT);
        assert!(desk.texts().contains(told), "{}", desk.texts());
        assert!(!desk.fake.texts(&page()).iter().any(|text| text == review));

        desk.fake.act(&page(), UserAct { action: open, list: None, row: None, value: None });
        assert!(desk.texts().contains("my own draft"), "the draft was lost: {}", desk.texts());

        desk.click(cancel);
        desk.click(review);
        assert!(desk.texts().contains("local/bbbbbbbb"), "{}", desk.texts());
        assert_eq!(saved_action_count(&desk), 0);
    }
}

#[test]
fn going_back_and_forth_between_imports_loses_none() {
    let mut desk = Desk::new();
    desk.fake.command_with("import", &file("local/aaaaaaaa"));
    desk.fake.command_with("import", &file("local/bbbbbbbb"));
    for shown in ["local/bbbbbbbb", "local/aaaaaaaa", "local/bbbbbbbb"] {
        desk.click("查看导入");
        assert!(desk.texts().contains(shown), "{}", desk.texts());
    }
    desk.click("导入");
    desk.click("查看导入");
    desk.click("导入");
    assert_eq!(saved_action_count(&desk), 2);
}

#[test]
fn an_import_does_not_take_away_what_is_typed_before_a_run() {
    let mut desk = Desk::new();
    desk.import(&action("local/cccccccc", r#""accepts":{"input":"text"},"steps":[{"type":"copy","text":"{{input}}"}]"#));
    desk.open("local/cccccccc");
    desk.click("运行");
    let before = desk.texts();
    desk.fake.command_with("import", &file("local/aaaaaaaa"));
    assert!(!desk.texts().contains("local/aaaaaaaa"), "{before} -> {}", desk.texts());
    assert!(desk.texts().contains("有一个动作等着导入"));
}

#[test]
fn too_many_waiting_imports_are_told_not_dropped_in_silence() {
    let mut desk = Desk::new();
    for at in 0..10 {
        desk.fake.command_with("import", &file(&format!("local/aaaaaaa{at}")));
    }
    assert!(desk.texts().contains("后来的没有收下"), "{}", desk.texts());
}

#[test]
fn asking_for_an_import_with_nothing_in_hand_opens_the_empty_page() {
    let mut desk = Desk::new();
    desk.fake.command("import");
    assert!(desk.texts().contains("导入"), "{}", desk.texts());
    desk.fake.type_into(&page(), "import", "half typed");
    desk.fake.command("import");
    let tree = serde_json::to_string(&desk.fake.render(&page())).unwrap_or_default();
    assert!(tree.contains("half typed"), "{tree}");
}
