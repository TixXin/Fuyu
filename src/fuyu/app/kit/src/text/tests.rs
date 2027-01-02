use gpui::TestAppContext;

use super::*;
use crate::{Spec, testing::{Log, Seen, show}};

#[test]
fn pieces_become_one_run_of_text_with_their_styles() {
    let theme = Theme::new(&Spec::default());
    let laid = lay(&[Span::new("找"), Span::new("到").mark(), Span::new(""), Span::new("这里").link("https://example.com")], &theme);
    assert_eq!(laid.text, "找到这里");
    assert_eq!(laid.styles.len(), 2);
    assert_eq!(laid.styles[0].0, 3..6);
    assert_eq!(laid.links, [(6..12, SharedString::from("https://example.com"))]);
}

#[gpui::test]
fn a_link_can_be_opened_without_a_mouse(cx: &mut TestAppContext) {
    let log = Log::default();
    let given = log.clone();
    let cx = show(cx, move |_, _| {
        let log = given.clone();
        Text::new("note", [Span::new("见"), Span::new("说明").link("doc:1")]).on_link(move |link, _, _| log.add(link))
    });
    cx.need(Role::Label, "见说明");
    cx.need(Role::Link, "说明");
    cx.keys("tab enter");
    assert_eq!(log.take(), ["doc:1"]);
}

#[gpui::test]
fn long_text_can_be_opened_and_closed(cx: &mut TestAppContext) {
    let long = "很长的一段话 ".repeat(80);
    let cx = show(cx, move |_, _| div().w(px(200.0)).child(Text::plain("long", long.clone()).lines(2)));
    cx.press(Role::Button, "展开");
    cx.need(Role::Button, "收起");
    cx.keys("tab enter");
    cx.need(Role::Button, "展开");
}

#[gpui::test]
fn text_that_fits_has_nothing_to_open(cx: &mut TestAppContext) {
    let cx = show(cx, |_, _| div().w(px(300.0)).child(Text::plain("short", "短").lines(2)));
    assert!(cx.node(Role::Button, "展开").is_none());
}

#[gpui::test]
fn text_that_is_bold_all_through_is_measured_as_bold(cx: &mut TestAppContext) {
    let words = "Paper Boat Club #general chatter and weekend plans";
    let cx = show(cx, move |_, _| {
        div()
            .child(div().flex().child(Text::new("one", [Span::new(words).bold()])))
            .child(div().flex().child(Text::plain("two", format!("{words} ")).bold(true)))
    });
    let wide = |cx: &mut gpui::VisualTestContext, words: &str| cx.need(Role::Label, words).bounds().map(|bounds| bounds.x1 - bounds.x0).unwrap();
    let (one, two) = (wide(cx, words), wide(cx, &format!("{words} ")));
    assert!(one <= two && two - one < 20.0, "{one} {two}");
}

#[gpui::test]
fn text_only_a_letter_too_long_can_be_opened(cx: &mut TestAppContext) {
    let count = Rc::new(std::cell::Cell::new(1_usize));
    let (given, tall) = (Rc::clone(&count), Rc::new(std::cell::Cell::new(px(0.0))));
    let seen = Rc::clone(&tall);
    let cx = show(cx, move |_, _| {
        let words = "a".repeat(given.get());
        let seen = Rc::clone(&seen);
        div().w(px(100.0)).child(Text::plain(("cut", given.get()), words.clone()).lines(2)).child(div().relative().child(words).child(gpui::canvas(move |bounds, _, _| seen.set(bounds.size.height), |_, (), _, _| {}).absolute().size_full()))
    });
    let mut one = px(0.0);
    let mut opened = Vec::new();
    for long in 1..80 {
        count.set(long);
        cx.update(|window, _| window.refresh());
        cx.run_until_parked();
        if long == 1 {
            one = tall.get();
        }
        let over = tall.get() > one * 2.5;
        assert_eq!(cx.node(Role::Button, "展开").is_some(), over, "{long} 个字，高 {:?}", tall.get());
        opened.push(over);
    }
    assert!(opened.contains(&true) && opened.contains(&false));
}

#[gpui::test]
fn one_line_that_is_too_long_ends_with_dots_inside_its_room(cx: &mut TestAppContext) {
    let cx = show(cx, |_, _| div());
    let text = "已定：网页窗口随 0.1.3 之后的那一版发，NSH 先不做，决定写进了两份文档（ee6028033c，在本地 main）";
    cx.update(|window, _| {
        let style = window.text_style();
        let runs = [style.to_run(text.len())];
        let whole = window.text_system().shape_line(text.into(), px(13.0), &runs, None);
        for share in [0.02, 0.3, 0.5, 0.75, 0.99] {
            let room = whole.width() * share;
            let line = one_line::cut_to(text, room, &whole, &runs, px(13.0), window);
            assert!(line.text.ends_with("..."), "{}", line.text);
            assert!(line.text.as_ref() == "..." || line.width() <= room + px(0.5), "{:?} in {room:?}", line.width());
        }
    });
}

#[gpui::test]
fn selectable_text_still_folds_and_opens_clicked_links(cx: &mut TestAppContext) {
    let long = "很长的一段可选文字 ".repeat(60);
    let log = Log::default();
    let given = log.clone();
    let cx = show(cx, move |_, _| {
        let log = given.clone();
        div()
            .w(px(200.0))
            .flex()
            .flex_col()
            .child(Text::plain("long", long.clone()).selectable(true).lines(2))
            .child(Text::new("link", [Span::new("点击打开说明").link("doc:2")]).selectable(true).on_link(move |link, _, _| log.add(link)))
    });
    cx.press(Role::Button, "展开");
    cx.need(Role::Button, "收起");
    let bounds = cx.need(Role::Label, "点击打开说明").bounds().unwrap();
    let scale = cx.update(|window, _| f64::from(window.scale_factor()));
    let middle = gpui::point(px(((bounds.x0 + bounds.x1) / 2.0 / scale) as f32), px(((bounds.y0 + bounds.y1) / 2.0 / scale) as f32));
    cx.simulate_click(middle, gpui::Modifiers::default());
    assert_eq!(log.take(), ["doc:2"]);
}
