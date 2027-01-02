use std::{cell::RefCell, rc::Rc};

use gpui::TestAppContext;

use super::*;
use crate::testing::{Seen as _, show};

#[test]
fn only_the_last_part_is_laid_out_again() {
    let split = |source: &'static str| {
        let at = settled(source);
        (&source[..at], &source[at..])
    };
    assert_eq!(split("一段"), ("", "一段"));
    assert_eq!(split("一段\n\n二段"), ("一段\n\n", "二段"));
    assert_eq!(split("一段\n\n- 甲\n\n- 乙"), ("", "一段\n\n- 甲\n\n- 乙"));
    assert_eq!(split("- 甲\n\n  还是甲\n\n**完** 了"), ("- 甲\n\n  还是甲\n\n", "**完** 了"));
    assert_eq!(split("看\n\n```rs\nlet a;\n\nlet b;"), ("看\n\n", "```rs\nlet a;\n\nlet b;"));
    assert_eq!(split("```\na\n\nb\n```\n\n完"), ("```\na\n\nb\n```\n\n", "完"));
}

#[test]
fn half_written_marks_are_drawn_as_if_whole() {
    for (written, whole) in [
        ("这是**重", "这是**重**"),
        ("这是**重点*", "这是**重点**"),
        ("这是**", "这是"),
        ("a *b", "a *b*"),
        ("跑 `cargo te", "跑 `cargo te`"),
        ("`**不是` 重", "`**不是` 重"),
        ("snake_case 不动", "snake_case 不动"),
        ("2 * 3 = 6", "2 * 3 = 6"),
        ("看 [文档](https://a.b/c", "看 文档"),
        ("看 [文", "看 文"),
        ("看 ![图](https://a", "看"),
        ("[好](https://a.b) 了", "[好](https://a.b) 了"),
        ("**[好", "**好**"),
        ("~~划掉", "~~划掉~~"),
        ("上\n\n**下", "上\n\n**下**"),
        ("```\n**不动", "```\n**不动"),
        ("\\*不是", "\\*不是"),
    ] {
        assert_eq!(mended(written), whole, "{written}");
    }
}

#[test]
fn every_beginning_can_be_drawn() {
    let whole = "# 题\n\n看**重点**、*斜*、`码`、~~划~~ 和 [链接](https://a.b/(c)) ![图](x.png)。\n\n1. 甲\n2. 乙 _x_\n\n```rs\nlet a = \"`\";\n```\n\n| a | b |\n|---|---|\n| 1 | **2** |\n\n> 引\\*用";
    for (at, _) in whole.char_indices() {
        let source = &whole[..at];
        let split = settled(source);
        assert!(split <= at);
        let _ = mended(&source[split..]);
    }
}

#[test]
fn only_plain_links_open() {
    for (link, safe) in [("https://a.b", true), ("HTTP://a", true), ("mailto:a@b", true), ("javascript:x", false), ("file:///c:/x", false), ("C:\\x.exe", false), ("ms-settings:", false), ("", false)] {
        assert_eq!(is_safe(link), safe, "{link}");
    }
}

#[gpui::test]
fn it_grows_while_it_is_written_and_ends_whole(cx: &mut TestAppContext) {
    let source = Rc::new(RefCell::new((String::from("第一段\n\n这是**重"), true)));
    let given = Rc::clone(&source);
    let cx = show(cx, move |_, _| {
        let (source, writing) = given.borrow().clone();
        Markdown::new("m", source).writing(writing)
    });
    let texts = |cx: &mut gpui::VisualTestContext| {
        let words: Vec<_> = cx.nodes().iter().filter_map(|node| node.value().map(str::to_owned)).collect();
        words.join("|")
    };
    let first = texts(cx);
    assert!(first.contains("第一段") && first.contains("重") && !first.contains('*'), "{first}");
    *source.borrow_mut() = ("第一段\n\n这是**重点**。\n\n完".into(), false);
    cx.redraw();
    let last = texts(cx);
    assert!(last.contains("重点") && last.contains('完') && !last.contains('*'), "{last}");
}

#[gpui::test]
fn a_long_one_folds(cx: &mut TestAppContext) {
    let source = ["一行字"; 12].join("\n\n");
    let cx = show(cx, move |_, _| Markdown::new("m", source.clone()).lines(4));
    cx.redraw();
    cx.press(Role::Button, "展开");
    cx.wait(1_000);
    cx.press(Role::Button, "收起");
    cx.need(Role::Button, "展开");
}

#[test]
fn a_long_run_of_marks_is_read_once() {
    let started = std::time::Instant::now();
    for mark in ["_", "*", "~", "`", "[", "]("] {
        let _ = mended(&format!("{}a", mark.repeat(100_000)));
    }
    assert!(started.elapsed().as_secs() < 3, "{:?}", started.elapsed());
}

#[gpui::test]
fn replacing_markdown_source_rotates_the_picture_token(cx: &mut TestAppContext) {
    let shown = cx.new(Shown::new);
    cx.update(|cx| shown.update(cx, |shown, cx| shown.take(&"![a](a.png)".into(), false, false, cx)));
    let first = cx.update(|cx| std::rc::Rc::as_ptr(&shown.read(cx).pictures.read(cx).token) as usize);
    cx.update(|cx| shown.update(cx, |shown, cx| shown.take(&"![b](b.png)".into(), false, false, cx)));
    let second = cx.update(|cx| std::rc::Rc::as_ptr(&shown.read(cx).pictures.read(cx).token) as usize);
    assert_ne!(first, second);
}
