use std::rc::Rc;

use gpui::{AppContext, Entity, Focusable, IntoElement, ParentElement, Role, ScrollDelta, ScrollEvent, Styled, TestAppContext, VisualTestContext, div, point, px};

use crate::{Spec, button::Button, empty::{Empty, EmptyKind}, list::{List, ListEvent, ListSpec, Row}, testing::{Log, Seen, show, show_as}};

fn panel(cx: &mut TestAppContext) -> (Entity<List>, Log<ListEvent>, &mut VisualTestContext) {
    let events = Log::default();
    let log = events.clone();
    let list = cx.update(|cx| {
        let list = cx.new(|cx| List::new(ListSpec { name: "项目".into(), total: 120, tallest: Some(151.2), ..ListSpec::default() }, cx));
        cx.subscribe(&list, move |_, event: &ListEvent, _| log.add(event.clone())).detach();
        list
    });
    let shown = list.clone();
    let cx = show(cx, move |_, _| shown.clone());
    cx.update(|window, cx| window.focus(&list.focus_handle(cx), cx));
    cx.redraw();
    (list, events, cx)
}

fn put(list: &Entity<List>, start: usize, cx: &mut VisualTestContext) {
    let rows = (start..start + 40).map(|i| {
        let mut row = Row::new(format!("id-{i}"), format!("项目 {i}"));
        row.presses = true;
        row.meta.push(Rc::new(|_, _| div().child("说明").into_any_element()));
        row.extra = Some(Rc::new(|_, _| div().child("详情").into_any_element()));
        row
    }).collect();
    cx.update(|_, cx| list.update(cx, |list, cx| list.put_rows(start, rows, cx)));
    cx.run_until_parked();
}

fn visible(role: Role, name: &str, cx: &mut VisualTestContext) {
    let viewport = cx.need(Role::List, "项目").bounds().unwrap();
    let item = cx.need(role, name).bounds().unwrap();
    assert!(item.y0 >= viewport.y0 && item.y1 <= viewport.y1 && item.y1 > item.y0, "{item:?} in {viewport:?}");
}

#[gpui::test]
fn end_reveals_the_same_row_enter_presses_after_measurement(cx: &mut TestAppContext) {
    let (list, events, cx) = panel(cx);
    cx.keys("end");
    put(&list, 0, cx);
    put(&list, 80, cx);
    visible(Role::ListItem, "项目 119", cx);
    put(&list, 80, cx);
    visible(Role::ListItem, "项目 119", cx);
    assert_eq!(events.take(), [ListEvent::Need(0..40), ListEvent::Need(80..120)]);
    cx.keys("enter");
    assert_eq!(events.take(), [ListEvent::Press { id: "id-119".into(), at: 119 }]);
}

#[gpui::test]
fn an_explicit_show_before_delivery_reveals_a_nonfinal_row(cx: &mut TestAppContext) {
    let (list, events, cx) = panel(cx);
    cx.update(|_, cx| list.update(cx, |list, cx| list.show(118, cx)));
    cx.redraw();
    put(&list, 80, cx);
    put(&list, 0, cx);
    visible(Role::ListItem, "项目 118", cx);
    events.take();
    cx.keys("enter");
    assert_eq!(events.take(), [ListEvent::Press { id: "id-118".into(), at: 118 }]);
}

#[gpui::test]
fn home_supersedes_end_even_when_the_tail_arrives_first(cx: &mut TestAppContext) {
    let (list, _, cx) = panel(cx);
    cx.keys("end home");
    put(&list, 80, cx);
    put(&list, 0, cx);
    visible(Role::ListItem, "项目 0", cx);
}

#[gpui::test]
fn scrolling_cancels_reveal_before_the_rows_arrive(cx: &mut TestAppContext) {
    let (list, _, cx) = panel(cx);
    cx.keys("end");
    let top = |cx: &mut VisualTestContext| cx.update(|_, cx| list.read(cx).top());
    let before = top(cx);
    cx.simulate_event(ScrollEvent { position: point(px(80.0), px(80.0)), delta: ScrollDelta::Pixels(point(px(0.0), px(122.0))), ..ScrollEvent::default() });
    cx.run_until_parked();
    let browsing = top(cx);
    assert!(browsing < before);
    put(&list, 80, cx);
    assert_eq!(top(cx), browsing);
    cx.update(|_, cx| list.update(cx, |list, cx| list.show(118, cx)));
    visible(Role::ListItem, "项目 118", cx);
}

#[gpui::test]
fn a_short_empty_list_keeps_the_footer_and_focused_action_in_view(cx: &mut TestAppContext) {
    let spec = ListSpec { name: "项目".into(), tallest: Some(36.8), ..ListSpec::default() };
    let list = cx.update(|cx| cx.new(|cx| List::new(spec.clone(), cx)));
    let shown = list.clone();
    let (_, cx) = show_as(cx, &Spec { font_scale: 1.25, ..Spec::default() }, move |_, _| {
        div().w_full().flex().flex_col().child(shown.clone()).child(Button::new("done", "完成"))
    });
    visible(Role::Status, "这里还没有内容", cx);
    let footer = cx.need(Role::Button, "完成").bounds().unwrap();
    let viewport = cx.need(Role::List, "项目").bounds().unwrap();
    let scale = cx.update(|window, _| f64::from(window.scale_factor()));
    assert!(viewport.y1 - viewport.y0 <= 36.8 * scale + 1.0 && footer.y0 >= viewport.y1);
    let draw = Rc::new(|_: &mut gpui::Window, _: &mut gpui::App| {
        Empty::new("empty", EmptyKind::Failed, "失败").action(Button::new("retry", "重试")).into_any_element()
    });
    cx.update(|_, cx| list.update(cx, |list, cx| list.respec(ListSpec { empty: Some(draw), ..spec }, cx)));
    cx.redraw();
    cx.need(Role::Alert, "失败");
    cx.keys("tab");
    visible(Role::Button, "重试", cx);
    assert_eq!(cx.need(Role::Button, "完成").bounds().unwrap().y0, footer.y0);
    cx.update(|_, cx| list.update(cx, |list, cx| list.respec(ListSpec { tallest: Some(0.0), ..list.spec.clone() }, cx)));
    let zero = cx.need(Role::List, "项目").bounds().unwrap();
    assert_eq!(zero.y0, zero.y1);
    assert!(cx.node(Role::Button, "重试").is_none());
    cx.update(|_, cx| list.update(cx, |list, cx| {
        list.respec(ListSpec { total: 1, tallest: Some(36.8), ..list.spec.clone() }, cx);
        list.put_rows(0, vec![Row::new("first", "第一项")], cx);
    }));
    visible(Role::ListItem, "第一项", cx);
}
