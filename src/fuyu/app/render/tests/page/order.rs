use fuyu_api::Edit;
use fuyu_view::{Button, InputKind, List, Node, button, column, input, row_item, toggle};
use gpui::{InputEvent, Modifiers, MouseButton, MouseDownEvent, MouseUpEvent, Pixels, Point, Role, TestAppContext, VisualTestContext, point, px};
use serde_json::json;

use crate::support::{Seen, act, show};

mod reading;

fn tree(save: Button) -> Node {
    column([Node::from(input("title", "标题").on("typed")), save.into()]).into()
}

fn pressed() -> serde_json::Value {
    json!({ "action": "\"saved\"" })
}

fn middle(cx: &mut VisualTestContext, label: &str) -> Point<Pixels> {
    let bounds = cx.need(Role::Button, label).bounds().expect("bounds");
    let scale = cx.update(|window, _| f64::from(window.scale_factor()));
    point(px(((bounds.x0 + bounds.x1) / 2.0 / scale) as f32), px(((bounds.y0 + bounds.y1) / 2.0 / scale) as f32))
}

fn typed(cx: &mut VisualTestContext) {
    cx.press(Role::TextInput, "标题");
    cx.simulate_input("abc");
}

#[gpui::test]
fn a_button_that_waits_for_reading_is_dead_until_the_page_is_read(cx: &mut TestAppContext) {
    let (page, told, cx) = show(cx, tree(button("允许").after_reading().on("saved")));
    cx.press(Role::Button, "允许");
    page.update(cx, |page, cx| page.set_read(false, cx));
    cx.press(Role::Button, "允许");
    assert_eq!(told.take(), [pressed()]);
    cx.wait(1000);
    cx.press(Role::Button, "允许");
    assert!(told.take().is_empty());
    page.update(cx, |page, cx| page.set_read(true, cx));
    cx.wait(1000);
    cx.press(Role::Button, "允许");
    assert_eq!(told.take(), [pressed()]);
}

#[gpui::test]
fn words_reach_the_plugin_before_a_button_clicked_at_once(cx: &mut TestAppContext) {
    let (_, told, cx) = show(cx, tree(button("保存").on("saved")));
    typed(cx);
    cx.press(Role::Button, "保存");
    cx.wait(400);
    assert_eq!(told.take(), [act("typed", "abc"), pressed()]);
}

#[gpui::test]
fn words_reach_the_plugin_before_a_press_with_no_frame_in_between(cx: &mut TestAppContext) {
    let (_, told, cx) = show(cx, tree(button("保存").on("saved")));
    typed(cx);
    let at = middle(cx, "保存");
    cx.update(|window, cx| {
        window.dispatch_event(MouseDownEvent { position: at, modifiers: Modifiers::default(), button: MouseButton::Left, click_count: 1, first_mouse: false }.to_platform_input(), cx);
        window.dispatch_event(MouseUpEvent { position: at, modifiers: Modifiers::default(), button: MouseButton::Left, click_count: 1 }.to_platform_input(), cx);
    });
    cx.run_until_parked();
    cx.wait(400);
    assert_eq!(told.take(), [act("typed", "abc"), pressed()]);
}

#[gpui::test]
fn words_reach_the_plugin_before_a_button_shortcut(cx: &mut TestAppContext) {
    let (_, told, cx) = show(cx, tree(button("保存").shortcut("Ctrl+Enter").on("saved")));
    typed(cx);
    cx.keys("secondary-enter");
    cx.wait(400);
    assert_eq!(told.take(), [act("typed", "abc"), pressed()]);
}

#[gpui::test]
fn a_frame_between_the_two_halves_of_a_click_sends_the_words_once(cx: &mut TestAppContext) {
    let (_, told, cx) = show(cx, tree(button("保存").on("saved")));
    typed(cx);
    let at = middle(cx, "保存");
    cx.simulate_event(MouseDownEvent { position: at, modifiers: Modifiers::default(), button: MouseButton::Left, click_count: 1, first_mouse: false });
    cx.redraw();
    cx.simulate_event(MouseUpEvent { position: at, modifiers: Modifiers::default(), button: MouseButton::Left, click_count: 1 });
    cx.wait(400);
    assert_eq!(told.take(), [act("typed", "abc"), pressed()]);
}

#[gpui::test]
fn taking_words_back_after_a_shortcut_still_reaches_the_plugin(cx: &mut TestAppContext) {
    let (_, told, cx) = show(cx, tree(button("保存").shortcut("Ctrl+Enter").on("saved")));
    typed(cx);
    cx.wait(400);
    told.take();
    cx.simulate_input("d");
    cx.keys("secondary-enter");
    assert_eq!(told.take(), [act("typed", "abcd"), pressed()]);
    cx.keys("backspace");
    cx.wait(400);
    assert_eq!(told.take(), [act("typed", "abc")]);
}

#[gpui::test]
fn enter_after_a_shortcut_does_not_send_the_words_twice(cx: &mut TestAppContext) {
    let (_, told, cx) = show(cx, column([Node::from(input("title", "标题").on("typed")), button("保存").shortcut("Ctrl+Enter").on("saved").into()]));
    typed(cx);
    cx.keys("secondary-enter enter");
    cx.wait(400);
    assert_eq!(told.take(), [act("typed", "abc"), pressed()]);
}

#[gpui::test]
fn a_submitted_box_is_not_sent_again_by_the_next_button(cx: &mut TestAppContext) {
    let (_, told, cx) = show(cx, column([Node::from(input("title", "标题").on("typed").submit("add")), button("保存").on("saved").into()]));
    typed(cx);
    cx.keys("enter");
    cx.press(Role::Button, "保存");
    cx.wait(400);
    assert_eq!(told.take(), [act("add", "abc"), pressed()]);
}

#[gpui::test]
fn words_the_plugin_put_in_the_box_are_not_sent_back(cx: &mut TestAppContext) {
    let (page, told, cx) = show(cx, tree(button("保存").on("saved")));
    cx.update(|window, cx| page.update(cx, |page, cx| page.edit("title", Edit::Set("新".into()), window, cx)));
    cx.run_until_parked();
    cx.press(Role::Button, "保存");
    cx.wait(400);
    assert_eq!(told.take(), [pressed()]);
}

#[gpui::test]
fn a_number_reaches_the_plugin_before_a_switch(cx: &mut TestAppContext) {
    let (_, told, cx) = show(cx, column([Node::from(input("count", "数量").kind(InputKind::Number).on("typed")), toggle("开关", false).on("flipped").into()]));
    cx.press(Role::TextInput, "数量");
    cx.simulate_input("12");
    cx.press(Role::Switch, "开关");
    cx.wait(400);
    assert_eq!(told.take(), [act("typed", "12"), act("flipped", true)]);
}

#[gpui::test]
fn words_in_a_box_reach_the_plugin_before_a_row_is_pressed(cx: &mut TestAppContext) {
    let rows = List::of("todos", [row_item("one", "第一件").on("opened")]);
    let (_, told, cx) = show(cx, column([Node::from(input("title", "标题").on("typed")), rows.into()]));
    typed(cx);
    cx.press(Role::ListItem, "第一件");
    cx.wait(400);
    let told = told.take();
    assert_eq!(told.first(), Some(&act("typed", "abc")), "{told:?}");
    assert_eq!(told.len(), 2, "{told:?}");
}
