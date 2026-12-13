use super::{confirm_text, display_name, find_in_args, notice_of, notice_text, parse_plugin_link, split_opened_urls, Notice, PluginLink};
use serde_json::json;

fn link(url: &str, plugin: &str) -> Option<PluginLink> {
    Some(PluginLink { url: url.to_owned(), plugin: plugin.to_owned() })
}

#[test]
fn parses_plugin_links_into_the_plugin_id_and_a_normalized_link() {
    assert_eq!(parse_plugin_link("fuyu://plugin/fuyu/weather"), link("fuyu://plugin/fuyu/weather", "@fuyu/weather"));
    assert_eq!(parse_plugin_link("fuyu://plugin/fuyu/weather/"), link("fuyu://plugin/fuyu/weather", "@fuyu/weather"));
    assert_eq!(parse_plugin_link("FUYU://Plugin/ann/notes/open/today?id=3&x=y#top"), link("fuyu://plugin/ann/notes/open/today?id=3&x=y", "@ann/notes"));
    assert_eq!(find_in_args(["--flag", "fuyu://market/install/@fuyu/weather", "fuyu://plugin/ann/notes/x"]), Some(link("fuyu://plugin/ann/notes/x", "@ann/notes")));
    assert_eq!(find_in_args(["fuyu://market/install/@fuyu/weather"]), None);
    assert_eq!(find_in_args(["fuyu://Plugin/ann/notes/a%20b"]), Some(None));
    assert_eq!(find_in_args(["fuyu://plugin?x=1"]), Some(None));
}

#[test]
fn refuses_links_that_are_not_plugin_links_or_could_escape_the_plugin() {
    let long = format!("fuyu://plugin/ann/notes/{}", "a".repeat(2100));
    for raw in [
        "fuyu://market/install/@fuyu/weather",
        "https://plugin/ann/notes",
        "fuyu://plugin/ann",
        "fuyu://plugin/@ann/notes",
        "fuyu://plugin/Ann/notes",
        "fuyu://plugin/ann/notes/../other",
        "fuyu://plugin/ann/notes/.hidden",
        "fuyu://plugin/ann/notes/a//b",
        "fuyu://plugin/ann/notes/a%2e%2e",
        "fuyu://plugin/ann/notes/a b",
        "fuyu://plugin/ann/notes/a\nb",
        long.as_str(),
    ] {
        assert_eq!(parse_plugin_link(raw), None, "{raw}");
    }
}

#[test]
fn a_mac_open_event_takes_the_first_plugin_link_and_passes_the_rest_on() {
    let urls: Vec<reqwest::Url> = ["fuyu://market/install/@fuyu/weather", "fuyu://plugin/ann/notes/a", "fuyu://plugin/ann/notes/b"]
        .iter()
        .map(|raw| reqwest::Url::parse(raw).unwrap())
        .collect();
    let (found, rest) = split_opened_urls(&urls);
    assert_eq!(found, Some(link("fuyu://plugin/ann/notes/a", "@ann/notes")));
    assert_eq!(rest.len(), 1);
    assert_eq!(rest[0].as_str(), "fuyu://market/install/@fuyu/weather");
}

#[test]
fn every_refusal_the_host_reports_becomes_a_notice_in_both_languages() {
    assert_eq!(notice_of("ok"), None);
    assert_eq!(notice_of("delivered"), None);
    assert_eq!(notice_of("not-installed"), Some(Notice::NotInstalled));
    assert_eq!(notice_of("disabled"), Some(Notice::Disabled));
    assert_eq!(notice_of("unavailable"), Some(Notice::Unavailable));
    assert_eq!(notice_of("not-listening"), Some(Notice::NotListening));
    assert_eq!(notice_of("bad-link"), Some(Notice::BadLink));
    assert_eq!(notice_of("anything else"), Some(Notice::BadLink));
    for notice in [Notice::NotInstalled, Notice::Disabled, Notice::Unavailable, Notice::NotListening, Notice::BadLink, Notice::HostDown] {
        let zh = notice_text("zh-CN", notice, "便签");
        let en = notice_text("en", notice, "Notes");
        assert!(!zh.is_empty() && !en.is_empty() && zh != en);
        assert!(!en.chars().any(|ch| ('\u{4e00}'..='\u{9fff}').contains(&ch)), "{en}");
    }
    assert!(notice_text("zh-CN", Notice::Disabled, "便签").contains("便签"));
    let (title, body, ok, cancel) = confirm_text("en", "Notes", "fuyu://plugin/ann/notes");
    assert_eq!((title.as_str(), ok.as_str(), cancel.as_str()), ("Open a plugin link", "Open", "Cancel"));
    assert!(body.contains("fuyu://plugin/ann/notes") && body.contains("Notes"));
    assert_eq!(confirm_text("zh-CN", "便签", "x").2, "打开");
}

#[test]
fn the_dialog_names_the_plugin_in_the_ui_language_and_falls_back_to_its_id() {
    let reply = json!({ "displayName": { "zh-CN": "便签", "en": "Notes" } });
    assert_eq!(display_name(&reply, "zh-CN", "@ann/notes"), "便签");
    assert_eq!(display_name(&reply, "en", "@ann/notes"), "Notes");
    assert_eq!(display_name(&json!({ "displayName": { "en": "Notes" } }), "zh-CN", "@ann/notes"), "Notes");
    assert_eq!(display_name(&json!({}), "en", "@ann/notes"), "@ann/notes");
}
