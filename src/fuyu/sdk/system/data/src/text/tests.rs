use std::{
    future::Future,
    pin::pin,
    sync::Arc,
    task::{Context, Poll, Waker},
};

use fuyu_api::Contract;
use serde_json::json;

use super::*;

fn done<T>(future: impl Future<Output = T>) -> T {
    let mut future = pin!(future);
    let mut cx = Context::from_waker(Waker::noop());
    match future.as_mut().poll(&mut cx) {
        Poll::Ready(value) => value,
        Poll::Pending => panic!("future was not ready"),
    }
}

#[test]
fn fake_to_traditional_records_calls_and_defaults_to_unchanged() {
    let fake = FakeText::default();
    fake.answer_to_traditional(vec!["頭髮".into(), "發現".into()]);
    let first = Texts::new(vec!["头发".into(), "发现".into()]);
    let second = Texts::new(vec!["干净".into()]);
    assert_eq!(
        done(fake.to_traditional(Caller::default(), first.clone())).unwrap(),
        ["頭髮", "發現"]
    );
    assert_eq!(
        done(fake.to_traditional(Caller::default(), second.clone())).unwrap(),
        ["干净"]
    );
    assert_eq!(fake.asked_to_traditional(), [first, second]);
}

#[test]
fn an_existing_provider_can_omit_to_traditional() {
    struct Previous;
    impl Text for Previous {}

    let client = TextV1::proxy(TextV1::serve(Arc::new(Previous)));
    let failure = done(client.to_traditional(Caller::default(), Texts::new(vec!["头发".into()])))
        .unwrap_err();
    assert!(failure.is(Failure::UNSUPPORTED));
}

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
