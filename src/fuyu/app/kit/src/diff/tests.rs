use gpui::TestAppContext;

use super::{compare::{changed_parts, endings_differ, rows}, *};
use crate::testing::{Seen, show};

fn drawn(before: &str, after: &str) -> Vec<String> {
    rows(before, after)
        .iter()
        .map(|row| match row {
            DiffRow::Same { old, new, text } => format!(" {old},{new} {text}"),
            DiffRow::Added { new, text } => format!("+{new} {text}"),
            DiffRow::Removed { old, text } => format!("-{old} {text}"),
            DiffRow::Skipped(count) => format!("~{count}"),
        })
        .collect()
}

#[test]
fn lines_are_compared() {
    assert_eq!(drawn("a\nb\nc", "a\nx\nc"), [" 1,1 a", "-2 b", "+2 x", " 3,3 c"]);
    assert_eq!(drawn("", "a\nb\n"), ["+1 a", "+2 b"]);
    assert_eq!(drawn("a\n", ""), ["-1 a"]);
    assert_eq!(drawn("a\nb", "a\nb"), [""; 0]);
    assert_eq!(drawn("a\nb\nc\nd", "b\nc\nx\nd"), ["-1 a", " 2,1 b", " 3,2 c", "+3 x", " 4,4 d"]);
    assert_eq!(drawn("a\r\nb\r\n", "a\nc\n"), [" 1,1 a", "-2 b", "+2 c"]);
}

#[test]
fn far_lines_are_left_out() {
    let before: String = (1..=30).map(|at| format!("{at}\n")).collect();
    let after = before.replace("\n10\n", "\nx\n").replace("\n25\n", "\n");
    assert_eq!(drawn(&before, &after), ["~6", " 7,7 7", " 8,8 8", " 9,9 9", "-10 10", "+10 x", " 11,11 11", " 12,12 12", " 13,13 13", "~8", " 22,22 22", " 23,23 23", " 24,24 24", "-25 25", " 26,25 26", " 27,26 27", " 28,27 28", "~2"]);
}

#[test]
fn any_two_texts_can_be_walked_back() {
    let mut seed = 7u32;
    let mut next = |most: u32| {
        seed = seed.wrapping_mul(1_103_515_245).wrapping_add(12_345);
        (seed >> 16) % most
    };
    for _ in 0..300 {
        let mut text = |long: u32| (0..next(long)).map(|_| format!("{}\n", next(4))).collect::<String>();
        let (before, after) = (text(12), text(12));
        let (mut old, mut new) = (Vec::new(), Vec::new());
        for row in rows(&before, &after) {
            match row {
                DiffRow::Same { old: left, new: right, text } => {
                    old.push((left, text.clone()));
                    new.push((right, text));
                }
                DiffRow::Added { new: right, text } => new.push((right, text)),
                DiffRow::Removed { old: left, text } => old.push((left, text)),
                DiffRow::Skipped(_) => {}
            }
        }
        for (lines, whole) in [(old, &before), (new, &after)] {
            for (at, text) in lines {
                assert_eq!(whole.lines().nth(at - 1), Some(text.as_ref()));
            }
        }
    }
}

#[test]
fn a_whole_other_text_is_still_compared() {
    let (before, after): (String, String) = ((0..5000).map(|at| format!("a{at}\n")).collect(), (0..5000).map(|at| format!("b{at}\n")).collect());
    assert_eq!(rows(&before, &after).len(), 10_000);
}

#[test]
fn the_changed_part_of_a_line_is_found() {
    let parts = |before: &str, after: &str| changed_parts(&rows(before, after));
    assert_eq!(parts("let a = 1;", "let a = 20;"), [8..9, 8..10]);
    assert_eq!(parts("好的图片", "好的大图片"), [6..6, 6..9]);
    assert_eq!(parts("abc", "xyz"), [0..0, 0..0]);
    assert_eq!(parts("let a = 1;\nb", "let a = 2;"), [0..0, 0..0, 0..0]);
}

#[test]
fn line_ends_are_told() {
    assert!(endings_differ("a\r\nb", "a\nb") && endings_differ("a\n", "a"));
    assert!(!endings_differ("", "a\n") && !endings_differ("a\nb", "a\nc"));
}

#[gpui::test]
fn it_unfolds(cx: &mut TestAppContext) {
    let cx = show(cx, |_, _| Diff::new("diff", "a\nb\nc\nd", "a\nx\nc\nd").name("src/a.rs").lines(3));
    cx.need(Role::List, "src/a.rs, 加 1 行，删 1 行");
    cx.need(Role::ListItem, "删掉 2: b");
    cx.need(Role::ListItem, "加上 2: x");
    assert!(cx.node(Role::ListItem, "3: c").is_none());
    cx.press(Role::Button, "展开，还有 2 行");
    cx.need(Role::ListItem, "3: c");
    cx.wait(1_000);
    cx.press(Role::Button, "收起");
    assert!(cx.node(Role::ListItem, "3: c").is_none());
}

#[gpui::test]
fn ready_rows_are_drawn_as_given(cx: &mut TestAppContext) {
    let given = vec![DiffRow::Skipped(8), DiffRow::Added { new: 9, text: "x".into() }];
    let cx = show(cx, move |_, _| Diff::rows("diff", given.clone()));
    cx.need(Role::ListItem, "8 行没有变");
    cx.need(Role::ListItem, "加上 9: x");
}
