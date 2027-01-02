use std::sync::Arc;

use app_system_base::oneshot::wait;
use fuyu_system_base::{Caller, Contract, Failure};
use fuyu_system_data::text::{
    Article, ArticleBlock, ArticleKind, ArticleLink, FakeText, HtmlRequest, MAX_ARTICLE_BLOCKS,
    MAX_ARTICLE_BYTES, MAX_ARTICLE_LINKS, MAX_HTML_BYTES, MAX_HTML_DEPTH, MAX_LINK_BYTES,
    Text, TextV1,
};

use crate::text::TextService;

fn read(html: &str) -> Article {
    super::extract(HtmlRequest::new(html)).expect("article")
}

#[test]
fn html_through_the_service_keeps_the_sentence_and_separates_the_destination() {
    let client = TextV1::proxy(TextV1::serve(Arc::new(TextService)));
    let request = HtmlRequest::new(concat!(
        "<head><title>邮箱</title><base href='https://elsewhere.example/'></head>",
        "<H2>早报 &amp; 摘要</H2><p> 第&#19968;段 &nbsp; <b>正文</b><br> ",
        "读 <a href='../news?a=1&amp;b=2'>这篇<em>报道</em></a>。</p>",
        "<ul><li>苹果<li>梨</ul><ol><li>牛奶</li></ol>"
    )).with_base_url("https://feed.example/posts/today");
    let article = wait(client.html(Caller::default(), request)).unwrap();
    assert_eq!(article, Article::new(vec![
        ArticleBlock::new(ArticleKind::Heading, "早报 & 摘要"),
        ArticleBlock::new(ArticleKind::Paragraph, "第一段 正文\n读 这篇报道。").with_links(vec![
            ArticleLink::new("这篇报道", "https://feed.example/news?a=1&b=2"),
        ]),
        ArticleBlock::new(ArticleKind::ListItem, "苹果"),
        ArticleBlock::new(ArticleKind::ListItem, "梨"),
        ArticleBlock::new(ArticleKind::ListItem, "牛奶"),
    ]));
}

#[test]
fn only_text_survives_and_escaped_markup_stays_literal() {
    let article = read(concat!(
        "<head><title>title</title><style>hidden</style><body>",
        "<script>let x = '</div><a href=\"https://example.org/\">x</a>';</script>",
        "<form><input value='a'><button>send</button></form><textarea>value</textarea>",
        "<template><p>template</p></template><object>object</object><iframe>iframe</iframe>",
        "<audio>audio</audio><video>video</video><svg><text>svg</text></svg><embed src='file'>",
        "<span hidden>hidden</span><div aria-hidden='true'>invisible</div>",
        "<p>&lt;em&gt; [link](https://example.org/) <img src='tracking' alt='A &amp; B'></p>"
    ));
    assert_eq!(article, Article::new(vec![
        ArticleBlock::new(ArticleKind::Paragraph, "<em> [link](https://example.org/) A & B"),
    ]));
}

#[test]
fn sibling_shapes_do_not_consume_depth_or_hide_a_linked_image_caption() {
    let shapes = "<path/>".repeat(MAX_HTML_DEPTH + 1);
    let article = read(&format!(
        "<svg>{shapes}</svg><a href='https://example.org/'><img alt='A &amp; B' src='cover'></a>"
    ));
    assert_eq!(article, Article::new(vec![
        ArticleBlock::new(ArticleKind::Paragraph, "A & B")
            .with_links(vec![ArticleLink::new("A & B", "https://example.org/")]),
    ]));
}

#[test]
fn an_empty_body_is_distinct_from_a_cut_off_body() {
    for html in ["", "  <br>\n", "<!--x--><style>x</style><img src='x'>", "<script>unfinished"] {
        assert_eq!(read(html), Article::default());
    }
    let nested = "<div>".repeat(MAX_HTML_DEPTH + 1) + "unread";
    assert_eq!(read(&nested), Article::default().with_truncated(true));
    let open = "<div>".repeat(MAX_HTML_DEPTH) + "visible";
    assert_eq!(read(&open).blocks[0].text, "visible");
}

#[test]
fn unsuitable_addresses_leave_plain_labels_even_with_a_base() {
    let html = concat!(
        "<a href='java&#x73;cript:alert(1)'>a</a><a href='data:text/plain,x'>b</a>",
        "<a href='file:///tmp'>c</a><a href='mailto:reader@example.org'>d</a>",
        "<a href='https://a@b.example/'>e</a><a href='https://'>f</a>",
        "<a href='https://example.org/&#10;x'>g</a><a href='&#92;&#92;server'>h</a>",
        "<a href='HTTP://NEWS.EXAMPLE'>i</a><a href='//other.example/x'>j</a>"
    );
    let request = HtmlRequest::new(html).with_base_url("https://feed.example/");
    let article = super::extract(request).unwrap();
    assert_eq!(article.blocks[0].text, "abcdefghij");
    assert_eq!(article.blocks[0].links, [
        ArticleLink::new("i", "http://news.example/"),
        ArticleLink::new("j", "https://other.example/x"),
    ]);
    let invalid = HtmlRequest::new(html).with_base_url("file:///tmp/");
    assert_eq!(super::extract(invalid).unwrap(), read(html));
    assert_eq!(read(html).blocks[0].links, [ArticleLink::new("i", "http://news.example/")]);
}

#[test]
fn unclosed_tags_and_a_split_entity_do_not_lose_the_last_line() {
    let prefix = "a".repeat(1022);
    let article = read(&format!("{prefix}&amp;字<p>next<br> line <b>end"));
    assert_eq!(article.blocks[0].text, format!("{prefix}&字"));
    assert_eq!(article.blocks[1].text, "next\nline end");
    assert!(!article.truncated);
    let broken = read(&format!("before<a title='{}", "x".repeat(32 * 1024)));
    assert!(broken.truncated);
    assert_eq!(broken.blocks[0].text, "before");
}

#[test]
fn output_limits_preserve_utf8_and_never_shorten_a_link_target() {
    let prefix = "a".repeat(MAX_ARTICLE_BYTES - 2);
    let article = read(&format!("{prefix}字"));
    assert!(article.truncated);
    assert_eq!(article.blocks[0].text, prefix);
    assert!(!read(&"x".repeat(MAX_ARTICLE_BYTES)).truncated);
    let article = read(&format!("{prefix}<a href='https://example.org/'>x</a>"));
    assert!(article.truncated);
    assert!(article.blocks[0].links.is_empty());
    assert_eq!(article.blocks[0].text, prefix + "x");
    let long = format!("<a href='https://example.org/{}'>label</a>", "a".repeat(MAX_LINK_BYTES));
    assert_eq!(read(&long).blocks, [ArticleBlock::new(ArticleKind::Paragraph, "label")]);
}

#[test]
fn block_and_link_counts_are_bounded() {
    let article = read(&"<p>one</p>".repeat(MAX_ARTICLE_BLOCKS + 1));
    assert_eq!(article.blocks.len(), MAX_ARTICLE_BLOCKS);
    assert!(article.truncated);
    let article = read(&"<a href='https://example.org/'>x</a>".repeat(MAX_ARTICLE_LINKS + 1));
    assert_eq!(article.blocks[0].links.len(), MAX_ARTICLE_LINKS);
    assert!(article.truncated);
}

#[test]
fn oversized_requests_fail_in_both_services_before_consuming_a_fake_answer() {
    let fake = FakeText::default();
    let request = HtmlRequest::new("x").with_base_url("https://example.org/");
    let answer = Article::new(vec![ArticleBlock::new(ArticleKind::Paragraph, "x")]);
    fake.answer_html(answer.clone());
    for large in [
        HtmlRequest::new("字".repeat(MAX_HTML_BYTES / 3 + 1)),
        HtmlRequest::new("").with_base_url("a".repeat(MAX_LINK_BYTES + 1)),
    ] {
        for service in [&TextService as &dyn Text, &fake] {
            let error = wait(service.html(Caller::default(), large.clone())).unwrap_err();
            assert!(error.is(Failure::BAD_PARAMS));
        }
    }
    assert_eq!(wait(fake.html(Caller::default(), request.clone())).unwrap(), answer);
    assert_eq!(fake.asked_html(), [request]);
    assert_eq!(wait(fake.html(Caller::default(), HtmlRequest::new(""))).unwrap(), Article::default());
}

#[test]
fn an_existing_provider_can_omit_html() {
    struct Previous;
    impl Text for Previous {}

    let client = TextV1::proxy(TextV1::serve(Arc::new(Previous)));
    let failure = wait(client.html(Caller::default(), HtmlRequest::new("body"))).unwrap_err();
    assert!(failure.is(Failure::UNSUPPORTED));
}

#[test]
fn preformatted_blocks_keep_line_breaks() {
    let article = read("<pre><code>fn main() {\n    println!(\"hi\");\r\n}\n</code></pre><p>after\nline</p>");
    assert_eq!(
        article,
        Article::new(vec![
            ArticleBlock::new(ArticleKind::Paragraph, "fn main() {\nprintln!(\"hi\");\n}"),
            ArticleBlock::new(ArticleKind::Paragraph, "after line"),
        ])
    );
}
