use std::cell::RefCell;

use gpui::{AppContext, Entity, TestAppContext, VisualTestContext};

use super::*;
use crate::testing::{Log, Seen, show};

fn numbered(from: usize, count: usize) -> Vec<Row> {
    (from..from + count).map(|at| Row { presses: true, ..Row::new(format!("r{at}"), format!("第 {at} 行")) }).collect()
}

fn listed(cx: &mut TestAppContext, spec: ListSpec) -> (Entity<List>, Log<ListEvent>, &mut VisualTestContext) {
    let log = Log::default();
    let given = log.clone();
    let made = Rc::new(RefCell::new(None));
    let kept = Rc::clone(&made);
    let cx = show(cx, move |_, cx| {
        let list = kept
            .borrow_mut()
            .get_or_insert_with(|| {
                let list = cx.new(|cx| List::new(spec.clone(), cx));
                let log = given.clone();
                cx.subscribe(&list, move |_, event: &ListEvent, _| log.add(event.clone())).detach();
                list
            })
            .clone();
        div().size_full().child(list)
    });
    let list = made.borrow().clone().expect("the list was drawn");
    (list, log, cx)
}

fn group(id: &'static str, count: usize) -> Group {
    Group { id: id.into(), title: id.into(), count, collapsed: false }
}

#[test]
fn groups_and_rows_are_laid_out_in_order() {
    let groups = [group("a", 2), group("b", 1)];
    let all = items(4, &groups, &HashSet::new());
    assert_eq!(all, [Item::Head(0), Item::Row(0), Item::Row(1), Item::Head(1), Item::Row(2), Item::Row(3)]);
    let some = items(3, &groups, &HashSet::from(["a".into()]));
    assert_eq!(some, [Item::Head(0), Item::Head(1), Item::Row(2)]);
    assert_eq!(items(1, &[group("a", 9)], &HashSet::new()), [Item::Head(0), Item::Row(0)]);
}

#[test]
fn rows_are_asked_for_by_the_page_and_only_once() {
    let mut held = Held::default();
    assert!(held.row(45).is_none());
    assert_eq!(held.wanted(1000), [0..40, 40..80]);
    assert!(held.row(46).is_none());
    assert!(held.wanted(1000).is_empty());
    held.put(40, numbered(40, 40), 1000);
    assert!(held.row(46).is_some());
    assert!(held.wanted(1000).is_empty());
    held.stale(1000);
    assert!(held.row(46).is_some());
    assert_eq!(held.wanted(1000), [0..40, 40..80]);
    held.stale(50);
    assert!(held.find(60).is_none());
}

#[gpui::test]
fn only_what_can_be_seen_is_asked_for(cx: &mut TestAppContext) {
    let (list, log, cx) = listed(cx, ListSpec { name: "历史".into(), total: 5000, ..ListSpec::default() });
    cx.redraw();
    assert_eq!(log.take(), [ListEvent::Need(0..40), ListEvent::Need(40..80)]);
    cx.update(|_, cx| list.update(cx, |list, cx| list.put_rows(0, numbered(0, 40), cx)));
    cx.run_until_parked();
    cx.need(Role::ListItem, "第 0 行");
    let drawn = cx.nodes().iter().filter(|node| node.role() == Role::ListItem).count();
    assert!(drawn < 40, "{drawn}");
}

#[gpui::test]
fn a_row_is_pressed_with_the_mouse_and_the_keyboard(cx: &mut TestAppContext) {
    let (list, log, cx) = listed(cx, ListSpec { name: "历史".into(), total: 3, picks: true, ..ListSpec::default() });
    cx.update(|_, cx| list.update(cx, |list, cx| list.put_rows(0, numbered(0, 3), cx)));
    cx.redraw();
    log.take();
    cx.press(Role::ListItem, "第 1 行");
    let one = |at: usize| (SharedString::from(format!("r{at}")), at);
    let ((id, at), again) = (one(1), one(1));
    assert_eq!(log.take(), [ListEvent::Pick { id, at }, ListEvent::Press { id: again.0, at: again.1 }]);
    assert_eq!(cx.need(Role::ListItem, "第 1 行").is_selected(), Some(true));
    cx.update(|window, cx| window.focus(&list.focus_handle(cx), cx));
    cx.keys("down enter");
    let ((id, at), again) = (one(2), one(2));
    assert_eq!(log.take(), [ListEvent::Pick { id, at }, ListEvent::Press { id: again.0, at: again.1 }]);
}

#[gpui::test]
fn a_group_folds_and_keeps_its_place(cx: &mut TestAppContext) {
    let (list, log, cx) = listed(cx, ListSpec { name: "问题".into(), total: 3, groups: vec![group("开着", 2), group("关了", 1)], ..ListSpec::default() });
    cx.update(|_, cx| list.update(cx, |list, cx| list.put_rows(0, numbered(0, 3), cx)));
    cx.redraw();
    log.take();
    cx.press(Role::Button, "开着");
    assert_eq!(log.take(), [ListEvent::Fold { group: "开着".into(), open: false }]);
    assert!(cx.node(Role::ListItem, "第 0 行").is_none());
    cx.need(Role::ListItem, "第 2 行");
    cx.update(|window, cx| window.focus(&list.focus_handle(cx), cx));
    cx.keys("right");
    cx.need(Role::ListItem, "第 0 行");
}

#[gpui::test]
fn a_row_opens_to_show_what_is_inside(cx: &mut TestAppContext) {
    let (list, log, cx) = listed(cx, ListSpec { name: "会话".into(), total: 1, ..ListSpec::default() });
    let inside: Draw = Rc::new(|_, _| Text::plain("inside", "细节").into_any_element());
    cx.update(|_, cx| list.update(cx, |list, cx| list.put_rows(0, vec![Row { inside: Some(inside), ..Row::new("s", "会话一") }], cx)));
    cx.redraw();
    log.take();
    assert!(cx.node(Role::Label, "细节").is_none());
    cx.press(Role::Button, "展开 会话一");
    cx.need(Role::Label, "细节");
    assert_eq!(log.take(), [ListEvent::Open { id: "s".into(), open: true }]);
}

#[gpui::test]
fn an_empty_list_says_so(cx: &mut TestAppContext) {
    let (_, _, cx) = listed(cx, ListSpec { name: "历史".into(), ..ListSpec::default() });
    cx.need(Role::Status, "这里还没有内容");
}
