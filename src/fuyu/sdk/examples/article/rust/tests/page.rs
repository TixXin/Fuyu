use std::sync::Arc;

use article_rust::ArticlePage;
use fuyu_plugin::fake::{Fake, assert_texts};
use fuyu_plugin::{Failure, Node, Plugin, Surface};
use fuyu_system_data::text::{Article, ArticleBlock, ArticleKind, ArticleLink, FakeText, TextV1};
use fuyu_system_integration::shell::{FakeShellIntegration, ShellIntegrationV1};

fn host() -> Fake<ArticlePage> {
    Fake::new().manifest(include_str!("../Cargo.toml"))
}

#[test]
fn only_the_button_opens_the_link() {
    assert_texts(ArticlePage::TEXT);
    let text = Arc::new(FakeText::default());
    let shell = Arc::new(FakeShellIntegration::default());
    let url = "https://example.org/coast/tides";
    text.answer_html(Article::new(vec![
        ArticleBlock::new(ArticleKind::Heading, "标题"),
        ArticleBlock::new(ArticleKind::Paragraph, "[文字](https://example.org/) 查看潮汐表")
            .with_links(vec![ArticleLink::new("潮汐表", url)]),
        ArticleBlock::new(ArticleKind::ListItem, "北风"),
        ArticleBlock::new(ArticleKind::ListItem, "小浪"),
    ]).with_truncated(true));
    let mut host = host().serve::<TextV1>(text.clone()).serve::<ShellIntegrationV1>(shell.clone()).start();
    let page = Surface::page("main");
    assert_eq!(text.asked_html()[0].base_url.as_deref(), Some("https://example.org/coast/letters/today"));
    let Node::Stack(stack) = host.render(&page) else { panic!("expected article") };
    assert!(stack.children.iter().any(|n| matches!(n, Node::Text(t) if t.bold && t.plain() == "标题")));
    assert!(stack.children.iter().any(|n| matches!(n, Node::List(l) if l.total == 2)));
    assert!(stack.children.iter().any(|n| matches!(n, Node::Text(t) if t.plain().starts_with("[文字]"))));
    assert!(host.texts(&page).iter().any(|s| s == "只显示了部分正文"));
    assert!(shell.opened().is_empty());
    host.click(&page, "潮汐表");
    assert_eq!(shell.opened(), [url]);
}

#[test]
fn empty_reply_is_different_from_an_old_host() {
    let page = Surface::page("main");
    let mut empty = host().serve::<TextV1>(Arc::new(FakeText::default())).start();
    assert_eq!(empty.texts(&page), ["没有可显示的正文"]);
    for code in [Failure::NO_METHOD, Failure::UNSUPPORTED] {
        let mut previous = host().start();
        let call = &previous.calls()[0];
        assert_eq!(call.service, "text/v1");
        assert_eq!(call.method, "html");
        let id = call.id;
        previous.fail(id, code, "html");
        let Node::Text(fallback) = previous.render(&page) else { panic!("expected plain text") };
        assert!(fallback.plain().contains("风与潮 · Wind & tide"));
        assert!(fallback.spans.iter().all(|s| s.link.is_empty()));
        assert!(previous.calls().is_empty());
    }
}
