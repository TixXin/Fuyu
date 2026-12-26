use gpui::{InteractiveElement, ParentElement, ScrollDelta, ScrollEvent, Styled, TestAppContext, VisualTestContext, div, point, px};

use super::{paint::{Part, parts}, *};
use crate::testing::{Log, Seen, show};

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

fn swiped<'a>(cx: &'a mut TestAppContext, source: &str, wide: f32, x: f32, y: f32) -> (Log<()>, &'a mut VisualTestContext) {
    let log = Log::default();
    let given = log.clone();
    let code = source.to_owned();
    let cx = show(cx, move |_, _| {
        let log = given.clone();
        div().w(px(wide)).on_scroll(move |_, _, _| log.add(())).child(Code::new("code", code.clone()).wrap(false))
    });
    cx.redraw();
    let node = cx.need(Role::Code, source).bounds().expect("it has a place");
    let scale = cx.update(|window, _| f64::from(window.scale_factor()));
    let at = point(px(40.0), px(((node.y0 + node.y1) / 2.0 / scale) as f32));
    for times in [1.0, 60.0, 1.0] {
        cx.simulate_event(ScrollEvent { position: at, delta: ScrollDelta::Pixels(point(px(x * times), px(y * times))), ..ScrollEvent::default() });
        cx.run_until_parked();
    }
    (log, cx)
}

const LONG: &str = "cargo build --manifest-path src/fuyu/app/Cargo.toml --all-targets --message-format short";

#[gpui::test]
fn a_sideways_swipe_over_wide_code_stays_in_it_even_at_the_end(cx: &mut TestAppContext) {
    let (outside, _) = swiped(cx, LONG, 150.0, -30.0, 4.0);
    assert_eq!(outside.take().len(), 0);
}

#[gpui::test]
fn an_up_and_down_swipe_over_wide_code_goes_on(cx: &mut TestAppContext) {
    let (outside, _) = swiped(cx, LONG, 150.0, 4.0, -30.0);
    assert_eq!(outside.take().len(), 3);
}

#[gpui::test]
fn a_sideways_swipe_over_code_that_fits_goes_on(cx: &mut TestAppContext) {
    let (outside, _) = swiped(cx, "ls -la", 390.0, -30.0, 0.0);
    assert_eq!(outside.take().len(), 3);
}

#[gpui::test]
fn words_are_chosen_from_the_empty_place_beside_a_short_line(cx: &mut TestAppContext) {
    let (_, cx) = swiped(cx, "ls -la", 340.0, 0.0, 0.0);
    let node = cx.need(Role::Code, "ls -la").bounds().expect("it has a place");
    let scale = cx.update(|window, _| f64::from(window.scale_factor()));
    let y = px(((node.y0 + node.y1) / 2.0 / scale) as f32);
    let (from, to) = (point(px(200.0), y), point(px(1.0), y));
    cx.simulate_mouse_down(from, gpui::MouseButton::Left, gpui::Modifiers::default());
    cx.simulate_mouse_move(to, gpui::MouseButton::Left, gpui::Modifiers::default());
    cx.simulate_mouse_up(to, gpui::MouseButton::Left, gpui::Modifiers::default());
    assert_eq!(cx.update(gpui_base::TextSelection::selected_text), "ls -la");
}
