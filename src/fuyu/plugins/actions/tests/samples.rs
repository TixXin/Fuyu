mod support;

use support::{Desk, answer, sample};

fn with(name: &str) -> Desk {
    let mut desk = Desk::new();
    desk.import(&sample(name));
    desk
}

fn check(desk: &mut Desk, id: &str, input: &str, shown: &str) {
    desk.confirmed(id, Some(input));
    let texts = desk.texts();
    assert!(texts.contains(shown), "{id} {input:?} should show {shown:?}, got: {texts}");
}

#[test]
fn base64_goes_both_ways() {
    let mut desk = with("base64");
    for (input, shown) in [
        ("Hello, 浮屿!", "SGVsbG8sIOa1ruWxvyE="),
        ("SGVsbG8sIOa1ruWxvyE=", "Hello, 浮屿!"),
        ("password", "cGFzc3dvcmQ="),
        ("12345678", "MTIzNDU2Nzg="),
    ] {
        check(&mut desk, "@fuyu/base64", input, shown);
    }
}

#[test]
fn addresses_are_encoded_and_decoded() {
    let mut desk = with("url-codec");
    for (input, shown) in [("a b&c=浮屿", "a%20b%26c%3D%E6%B5%AE%E5%B1%BF"), ("a%20b%26c%3D%E6%B5%AE%E5%B1%BF", "a b&c=浮屿"), ("100%", "100%25")] {
        check(&mut desk, "@fuyu/url-codec", input, shown);
    }
}

#[test]
fn json_is_laid_out() {
    let mut desk = with("json-format");
    check(&mut desk, "@fuyu/json-format", r#"{"a":1,"b":[true]}"#, "{\n  \"a\": 1,\n  \"b\": [\n    true\n  ]\n}");
}

#[test]
fn timestamps_and_dates_convert() {
    let mut desk = with("timestamp");
    for (input, shown) in [
        ("1700000000", "2023-11-15 06:13:20"),
        (" 1700000000123 ", "2023-11-15 06:13:20"),
        ("2023-11-15 06:13:20", "1700000000"),
        ("2024-01-02T03:04:05Z", "1704164645"),
    ] {
        check(&mut desk, "@fuyu/timestamp-convert", input, shown);
    }
}

#[test]
fn translate_and_copy_uses_the_chosen_model() {
    let mut desk = with("translate-copy");
    desk.services.ai.answer(&["ready"]);
    desk.services.translator.answer(&["你好"]);
    desk.confirmed("@fuyu/translate-and-copy", Some("hello"));
    assert_eq!(desk.clipboard().as_deref(), Some("你好"));
    assert!(desk.texts().contains("已复制：你好"));
    assert!(desk.texts().contains("由云端模型生成"));
}

#[test]
fn without_a_model_the_ai_step_says_so_and_offers_the_settings() {
    let mut desk = with("translate-copy");
    desk.confirmed("@fuyu/translate-and-copy", Some("hello"));
    assert!(desk.texts().contains("还没有设置 AI"));
    desk.click("去设置");
    assert_eq!(desk.services.island.settings_asked(), ["@fuyu/ai-services".to_owned()]);
}

#[test]
fn a_search_action_opens_the_browser_with_the_text() {
    for (name, id, input, address) in [
        ("github-search", "@fuyu/github-search", "tauri window", "https://github.com/search?q=tauri%20window"),
        ("bing-search", "@fuyu/bing-search", "浮屿", "https://www.bing.com/search?q=%E6%B5%AE%E5%B1%BF"),
    ] {
        let mut desk = with(name);
        desk.confirmed(id, Some(input));
        assert_eq!(desk.services.open.opened(), [address.to_owned()]);
    }
}

#[test]
fn the_exchange_rate_is_fetched_and_shown() {
    let mut desk = with("exchange-rate");
    desk.services.net.answer(answer(200, &[], r#"{"date":"2026-12-01","rate":6.6503}"#));
    desk.confirmed("@fuyu/exchange-rate", None);
    assert!(desk.texts().contains("1 USD = 6.6503 CNY（2026-12-01，欧洲央行）"), "{}", desk.texts());
    assert_eq!(desk.services.net.asked().iter().map(|request| request.url.clone()).collect::<Vec<_>>(), ["https://api.frankfurter.dev/v2/rate/USD/CNY".to_owned()]);
}

#[test]
fn a_summary_becomes_a_todo_of_today() {
    let mut desk = with("summarize-todo");
    desk.services.ai.answer(&["ready"]);
    desk.services.translator.answer(&["要点\n其余"]);
    let long = "这是一段足够长的文字，用来让模型给出一个摘要。";
    desk.confirmed("@fuyu/summarize-to-todo", Some(long));
    let added = desk.services.todos.added();
    assert_eq!(added.len(), 1);
    assert_eq!(added[0].title, "要点");
    assert_eq!(added[0].date.as_deref(), Some("2027-01-15"));
    assert_eq!(added[0].note.as_deref(), Some(long));
}
