use gpui::TestAppContext;

use super::{paint::{Part, parts}, *};
use crate::testing::{Seen, show};

fn read<'a>(source: &'a str, language: &str) -> Vec<(&'a str, Part)> {
    parts(source, language).into_iter().map(|(range, part)| (&source[range], part)).collect()
}

#[test]
fn words_are_told_apart() {
    use Part::{Name, Note, Number, Text, Word};
    assert_eq!(read("let x = f(\"a\\\"b\", 1.5); // 好", "rust"), [("let", Word), ("f", Name), ("\"a\\\"b\"", Text), ("1.5", Number), ("// 好", Note)]);
    assert_eq!(read("fn a<'a>(b: &'a str)", "rs"), [("fn", Word)]);
    assert_eq!(read("cd /tmp && rm -rf \"$HOME/a b\" | wc # 数", "bash"), [("cd", Name), ("rm", Name), ("-rf", Number), ("\"$HOME/a b\"", Text), ("wc", Name), ("# 数", Note)]);
    assert_eq!(read("{\"a\": [\"b\", true, 2]}", "json"), [("\"a\"", Name), ("\"b\"", Text), ("true", Word), ("2", Number)]);
    assert_eq!(read("name: fuyu # 名字\n- on: push", "yaml"), [("name", Name), ("# 名字", Note), ("on", Word)]);
    assert_eq!(read("SELECT a FROM t -- x", "SQL"), [("SELECT", Word), ("FROM", Word), ("-- x", Note)]);
    assert_eq!(read("let https = 'http://a'", "ts"), [("let", Word), ("'http://a'", Text)]);
    assert!(read("let x", "没听过").is_empty());
}

#[test]
fn half_written_code_does_not_break_it() {
    for source in ["\"", "'", "/*", "\"\"\"", "\"a\\", "$", "-", "`多\n行", "é'", "<!--", "好"] {
        for language in ["rust", "js", "py", "sh", "json", "html", "sql"] {
            for (range, _) in parts(source, language) {
                assert!(source.get(range).is_some_and(|part| !part.is_empty()), "{language} {source}");
            }
        }
    }
}

#[test]
fn it_is_cut_at_a_line() {
    assert_eq!(cut("a\nb\nc\nd", 2, 100), (3, 2));
    assert_eq!(cut("a\nb", 2, 100), (3, 0));
    assert_eq!(cut("好好好\nb", 5, 2), (6, 1));
}

#[test]
fn hidden_letters_are_shown() {
    assert_eq!(seen("rm a\u{202e}b\u{200b}\r\n\tc\u{1b}"), "rm a[U+202E]b[U+200B]\n\tc[U+001B]");
}

#[gpui::test]
fn it_unfolds_and_copies_all_of_it(cx: &mut TestAppContext) {
    let source = (1..=9).map(|at| format!("line {at}")).collect::<Vec<_>>().join("\n");
    let given = source.clone();
    let cx = show(cx, move |_, _| Code::new("code", given.clone()).language("sh").lines(3));
    cx.need(Role::Code, "line 1\nline 2\nline 3");
    cx.press(Role::Button, "复制");
    assert_eq!(cx.update(|_, cx| cx.read_from_clipboard()).and_then(|item| item.text()), Some(source.clone()));
    cx.need(Role::Button, "复制好了");
    cx.wait(2_100);
    cx.need(Role::Button, "复制");
    cx.press(Role::Button, "展开，还有 6 行");
    cx.need(Role::Code, &source);
    cx.wait(1_000);
    cx.press(Role::Button, "收起");
    cx.need(Role::Code, "line 1\nline 2\nline 3");
}

#[gpui::test]
fn a_very_long_one_is_not_drawn_whole(cx: &mut TestAppContext) {
    let source = "x\n".repeat(5000);
    let cx = show(cx, move |_, _| Code::new("code", source.clone()));
    let shown = cx.nodes().into_iter().find(|node| node.role() == Role::Code).and_then(|node| node.label().map(|label| label.lines().count()));
    assert_eq!(shown, Some(MOST_LINES));
}
