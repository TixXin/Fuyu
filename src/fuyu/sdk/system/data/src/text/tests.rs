use serde_json::json;

use super::*;

#[test]
fn requires_a_string_body_and_accepts_the_node_spelling_of_the_optional_base() {
    for invalid in [json!({}), json!({"html": null}), json!({"html": 1}), json!({"html": "", "baseUrl": 5})] {
        assert!(serde_json::from_value::<HtmlRequest>(invalid).is_err());
    }
    for input in [json!({"html": ""}), json!({"html": "", "baseUrl": null})] {
        assert_eq!(serde_json::from_value::<HtmlRequest>(input).unwrap(), HtmlRequest::new(""));
    }
    let request = HtmlRequest::new("body").with_base_url("https://example.org/");
    assert_eq!(serde_json::to_value(request).unwrap(), json!({"html":"body","baseUrl":"https://example.org/"}));
}

#[test]
fn keeps_readable_blocks_and_links_from_a_newer_host() {
    let result: Article = serde_json::from_value(json!({
        "blocks": [
            {"kind": "heading", "text": 1, "links": []},
            {"kind": "list-item", "text": "read", "links": [
                {"label": "broken"},
                {"label": "read", "url": "https://example.org/", "hint": true}
            ]},
            {"kind": "quote", "text": "future", "links": []}
        ],
        "truncated": true
    })).unwrap();
    assert_eq!(result, Article::new(vec![
        ArticleBlock::new(ArticleKind::ListItem, "read")
            .with_links(vec![ArticleLink::new("read", "https://example.org/")]),
        ArticleBlock::new(ArticleKind::Unknown, "future"),
    ]).with_truncated(true));
}
