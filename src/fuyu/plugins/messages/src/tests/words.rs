use fuyu_plugin::view::Node;

use crate::words::{body, is_markdown, one_line};

const RANK: &str = "**本周榜单有变动**\r\n\r\n| 排名 | 名字 | 分数 |\r\n|---:|---|---:|\r\n| 1 | 甲 | 1512 |\r\n| 2 | 乙 | 1498 |\r\n\r\n完整的在[这里](https://example.com/rank)";

#[test]
fn only_plain_marks_of_markdown_count() {
    for text in [
        RANK,
        "排名 | 名字\n--- | ---\n1 | A",
        "部署 **完成**",
        "看 [日志](https://example.com/log)",
        "今日\n# 构建\n- 通过\n- 失败 0",
        "```\nlet a = 1;\n```",
    ] {
        assert!(is_markdown(text), "{text}");
    }
    for text in [
        "周五 *下午* 3 点开会，#2 会议室",
        "文件名是 report_final_v2.docx",
        "5*3=15，a*b*c 也行",
        "# 号键坏了",
        "A | B 两个方案你挑",
        "- 买菜\n明天见",
        "https://example.com/a_b_c",
        "2 ** 3 等于 8",
        "",
    ] {
        assert!(!is_markdown(text), "{text}");
    }
}

#[test]
fn a_preview_is_one_line_without_marks() {
    assert_eq!(
        one_line(RANK),
        "本周榜单有变动 排名 · 名字 · 分数 1 · 甲 · 1512 2 · 乙 · 1498 完整的在这里"
    );
    assert_eq!(one_line("周五 *下午*\n开会"), "周五 *下午* 开会");
}

#[test]
fn addresses_become_links() {
    let Node::Text(made) = body("看 https://example.com/a?b=1。还有(http://example.com/x)")
    else {
        panic!("not a text")
    };
    let links: Vec<_> = made
        .spans
        .iter()
        .filter(|span| !span.link.is_empty())
        .map(|span| span.link.as_str())
        .collect();
    assert_eq!(links, ["https://example.com/a?b=1", "http://example.com/x"]);
    assert_eq!(
        made.plain(),
        "看 https://example.com/a?b=1。还有(http://example.com/x)"
    );
    assert!(made.selectable);
    let Node::Text(odd) = body("https:// 后面没写") else {
        panic!("not a text")
    };
    assert_eq!(odd.plain(), "https:// 后面没写");
    assert!(matches!(body(RANK), Node::Markdown(_)));
}
