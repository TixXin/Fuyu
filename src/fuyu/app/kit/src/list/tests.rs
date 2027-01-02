use std::cell::RefCell;

use gpui::{AppContext, Entity, Modifiers, MouseButton, TestAppContext, VisualTestContext, point};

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

#[test]
fn a_failed_page_retries_once() {
    let mut held = Held::default();
    held.row(0);
    let first = held.wanted(40);
    assert_eq!(first.len(), 1);
    held.failed(0);
    assert_eq!(held.wanted(40), first);
    held.failed(0);
    held.row(0);
    assert!(held.wanted(40).is_empty());
    held.stale(40);
    held.row(0);
    assert_eq!(held.wanted(40), first);
}

#[test]
fn empty_pages_wait_for_a_change_and_short_pages_resume_at_the_first_gap() {
    let mut held = Held::default();
    held.row(0);
    let first = held.wanted(40);
    assert_eq!(first.len(), 1);
    held.put(0, Vec::new(), 40);
    held.row(0);
    assert!(held.wanted(40).is_empty());
    held.stale(40);
    held.row(0);
    assert_eq!(held.wanted(40), first);
    held.put(0, numbered(0, 12), 40);
    held.row(12);
    let rest = held.wanted(40);
    assert_eq!(rest.len(), 1);
    assert_eq!(rest[0], 12..40);
    held.put(12, numbered(12, 28), 40);
    assert!(held.whole(40));
    held.row(0);
    assert!(held.wanted(40).is_empty());
}

#[test]
fn picking_a_large_range_bounds_outstanding_requests_and_finishes_in_row_order() {
    let (mut held, mut picks) = (Held::default(), Picks::default());
    assert!(!picks.span(0..100_000, &mut held, 100_000));
    assert!((1..=4).contains(&held.wanted(100_000).len()));
    let total = 997;
    held.stale(total);
    assert!(!picks.span(0..total, &mut held, total));
    let mut pending = held.wanted(total);
    let mut received = 0;
    while received < total {
        assert!((1..=4).contains(&pending.len()));
        let range = pending.pop().expect("another page");
        received += range.len();
        held.put(range.start, numbered(range.start, range.len()), total);
        assert_eq!(picks.finish(&mut held, total), received == total);
        pending.extend(held.wanted(total));
    }
    assert!(pending.is_empty());
    assert_eq!(picks.ids.len(), total);
    for (at, id) in picks.ids.iter().enumerate() {
        assert_eq!(id.as_ref(), format!("r{at}"));
        assert_eq!(held.place(id), Some(at));
    }
    held.shift(0, 80);
    assert_eq!(held.place(&"r0".into()), Some(80));
    assert_eq!(held.place(&"r80".into()), Some(79));
    held.put(79, numbered(total, 1), total);
    assert_eq!(held.place(&"r80".into()), None);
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
fn releasing_after_a_row_moves_or_disappears_never_presses_its_replacement(cx: &mut TestAppContext) {
    for moved in [true, false] {
        let (list, log, cx) = filled(cx, ListSpec { name: "历史".into(), total: 2, ..ListSpec::default() }, Ways::default(), 2);
        let position = row_middle(&list, 0, cx);
        cx.simulate_mouse_down(position, MouseButton::Left, Modifiers::default());
        cx.update(|window, cx| {
            let rows = [1, if moved { 0 } else { 2 }].into_iter().flat_map(|at| numbered(at, 1)).collect();
            list.update(cx, |list, cx| list.put_rows(0, rows, cx));
            window.dispatch_event(gpui::PlatformInput::MouseUp(gpui::MouseUpEvent { position, button: MouseButton::Left, modifiers: Modifiers::default(), click_count: 1 }), cx);
        });
        cx.run_until_parked();
        if moved {
            assert_eq!(log.take(), [Told::Event(ListEvent::Press { id: "r0".into(), at: 1 })]);
        } else {
            assert!(log.take().is_empty());
            cx.need(Role::Status, "列表已更新，请重新选择");
        }
    }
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

#[derive(Clone, Debug, PartialEq)]
enum Told {
    Event(ListEvent),
    Done(ListDone),
}

fn press(at: usize) -> Told {
    Told::Event(ListEvent::Press { id: format!("r{at}").into(), at })
}

fn picks(rows: impl IntoIterator<Item = usize>) -> Told {
    Told::Done(ListDone::Picks(rows.into_iter().map(|at| format!("r{at}").into()).collect()))
}

fn moved(id: &'static str, group: &'static str, before: Option<&'static str>) -> Told {
    Told::Done(ListDone::Move { id: id.into(), group: group.into(), before: before.map(Into::into) })
}

fn filled(cx: &mut TestAppContext, spec: ListSpec, ways: Ways, held: usize) -> (Entity<List>, Log<Told>, &mut VisualTestContext) {
    let (list, _, cx) = listed(cx, spec);
    let log = Log::default();
    let (events, done) = (log.clone(), log.clone());
    cx.update(|_, cx| {
        cx.subscribe(&list, move |_, event: &ListEvent, _| events.add(Told::Event(event.clone()))).detach();
        cx.subscribe(&list, move |_, event: &ListDone, _| done.add(Told::Done(event.clone()))).detach();
        list.update(cx, |list, cx| {
            list.set_ways(ways, cx);
            list.put_rows(0, numbered(0, held), cx);
        });
    });
    cx.redraw();
    cx.update(|window, cx| window.focus(&list.focus_handle(cx), cx));
    log.take();
    (list, log, cx)
}

#[gpui::test]
fn many_rows_are_picked_and_told_in_order(cx: &mut TestAppContext) {
    let (list, log, cx) = filled(cx, ListSpec { name: "历史".into(), total: 6, ..ListSpec::default() }, Ways { many: true, ..Ways::default() }, 6);
    cx.keys("down down space up space");
    assert_eq!(log.take(), [picks([2]), picks([1, 2])]);
    cx.keys("shift-down shift-down");
    assert_eq!(log.take(), [picks([1, 2]), picks([1, 2, 3])]);
    cx.press(Role::CheckBox, "第 2 行");
    assert_eq!(log.take(), [picks([1, 3])]);
    cx.press(Role::ListItem, "第 5 行");
    assert_eq!(log.take(), [press(5)]);
    cx.keys("secondary-a");
    assert_eq!(log.take(), [picks([0, 1, 2, 3, 4, 5])]);
    cx.update(|_, cx| list.update(cx, |list, cx| {
        list.respec(ListSpec { name: "历史".into(), total: 2, ..ListSpec::default() }, cx);
        list.put_rows(0, numbered(0, 2), cx);
    }));
    assert_eq!(log.take(), [picks([0, 1])]);
    cx.keys("escape");
    assert_eq!(log.take(), [picks([])]);
}

#[gpui::test]
fn picking_everything_waits_for_rows_that_are_not_here_yet(cx: &mut TestAppContext) {
    let (list, log, cx) = filled(cx, ListSpec { name: "历史".into(), total: 90, ..ListSpec::default() }, Ways { many: true, ..Ways::default() }, 40);
    cx.keys("secondary-a");
    assert_eq!(log.take(), [Told::Event(ListEvent::Need(80..90))]);
    cx.update(|_, cx| list.update(cx, |list, cx| list.put_rows(80, numbered(80, 10), cx)));
    assert!(log.take().is_empty());
    cx.update(|_, cx| list.update(cx, |list, cx| list.put_rows(40, numbered(40, 40), cx)));
    assert_eq!(log.take(), [picks(0..90)]);
}

#[gpui::test]
fn a_digit_presses_the_row_with_that_number(cx: &mut TestAppContext) {
    let (_, log, cx) = filled(cx, ListSpec { name: "历史".into(), total: 5, ..ListSpec::default() }, Ways { digits: Some(2), ..Ways::default() }, 5);
    cx.keys("1");
    assert_eq!(log.take(), [press(2)]);
    cx.keys("9");
    assert!(log.take().is_empty());
}

#[gpui::test]
fn the_buttons_of_a_row_leave_its_digit_uncovered(cx: &mut TestAppContext) {
    let place = |cx: &mut TestAppContext, digits: Option<usize>| {
        let (list, _, cx) = filled(cx, ListSpec { name: "历史".into(), total: 1, ..ListSpec::default() }, Ways { digits, ..Ways::default() }, 0);
        let pin: Draw = Rc::new(|_, _| Button::icon_only("pin", "pin", "收藏").size(Size::Xs).into_any_element());
        let row = Row { buttons: vec![pin], ..Row::new("r0", "第 0 条") };
        cx.update(|_, cx| list.update(cx, |list, cx| list.put_rows(0, vec![row], cx)));
        cx.keys("down");
        let row = cx.need(Role::ListItem, "第 0 条").bounds().expect("it has a place");
        let pin = cx.need(Role::Button, "收藏").bounds().expect("it has a place");
        assert!(((pin.y0 + pin.y1) - (row.y0 + row.y1)).abs() <= 4.0, "{pin:?} {row:?}");
        row.x1 - pin.x1
    };
    let (plain, beside) = (place(cx, None), place(cx, Some(0)));
    assert!(beside > plain + 30.0, "{plain} {beside}");
}

#[gpui::test]
fn a_row_is_moved_with_the_keyboard_inside_its_group(cx: &mut TestAppContext) {
    let (list, log, cx) = filled(cx, ListSpec { name: "收藏".into(), total: 5, groups: vec![group("a", 3), group("b", 2)], ..ListSpec::default() }, Ways { sorts: true, ..Ways::default() }, 5);
    cx.keys("down alt-down alt-down alt-down");
    assert_eq!(log.take(), [moved("r0", "a", Some("r2")), moved("r0", "a", None)]);
    let order: Vec<_> = cx.update(|_, cx| (0..5).map(|at| list.read(cx).held.find(at).expect("held").id.clone()).collect());
    assert_eq!(order, ["r1", "r2", "r0", "r3", "r4"]);
    cx.keys("alt-up");
    assert_eq!(log.take(), [moved("r0", "a", Some("r2"))]);
}

#[gpui::test]
fn a_row_is_dragged_to_a_new_place(cx: &mut TestAppContext) {
    let (list, log, cx) = filled(cx, ListSpec { name: "收藏".into(), total: 4, ..ListSpec::default() }, Ways { sorts: true, ..Ways::default() }, 4);
    let middle = |cx: &mut VisualTestContext, at: usize| cx.update(|_, cx| list.read(cx).state.bounds_for_item(at).expect("on screen").center());
    let none = Modifiers::default();
    let (from, to) = (middle(cx, 0), middle(cx, 2) + point(px(0.0), px(6.0)));
    cx.simulate_mouse_down(from, MouseButton::Left, none);
    cx.simulate_mouse_move(from + point(px(0.0), px(8.0)), MouseButton::Left, none);
    cx.simulate_mouse_move(to, MouseButton::Left, none);
    cx.simulate_mouse_up(to, MouseButton::Left, none);
    assert_eq!(log.take(), [moved("r0", "", Some("r3"))]);
    cx.wait(300);
    cx.redraw();
    let (from, away) = (middle(cx, 0), point(px(350.0), px(395.0)));
    cx.simulate_mouse_down(from, MouseButton::Left, none);
    cx.simulate_mouse_move(from + point(px(0.0), px(8.0)), MouseButton::Left, none);
    cx.simulate_mouse_move(away, MouseButton::Left, none);
    cx.simulate_mouse_up(away, MouseButton::Left, none);
    assert_eq!(log.take(), [moved("r1", "", None)]);
}

#[gpui::test]
fn a_row_goes_into_another_group_when_allowed(cx: &mut TestAppContext) {
    let spec = ListSpec { name: "待办".into(), total: 5, groups: vec![group("a", 2), group("b", 3)], ..ListSpec::default() };
    let (list, log, cx) = filled(cx, spec, Ways { sorts: true, crosses: true, ..Ways::default() }, 5);
    cx.keys("down down alt-down");
    assert_eq!(log.take(), [moved("r1", "b", Some("r2"))]);
    let counts = |cx: &mut VisualTestContext| cx.update(|_, cx| list.read(cx).spec.groups.iter().map(|group| group.count).collect::<Vec<_>>());
    assert_eq!(counts(cx), [1, 4]);
    cx.keys("alt-up");
    assert_eq!(log.take(), [moved("r1", "a", None)]);
    assert_eq!(counts(cx), [2, 3]);
    cx.wait(400);
    cx.redraw();
    let middle = |cx: &mut VisualTestContext, at: usize| cx.update(|_, cx| list.read(cx).state.bounds_for_item(at).expect("on screen").center());
    let none = Modifiers::default();
    let (from, to) = (middle(cx, 1), middle(cx, 3));
    cx.simulate_mouse_down(from, MouseButton::Left, none);
    cx.simulate_mouse_move(from + point(px(0.0), px(8.0)), MouseButton::Left, none);
    cx.simulate_mouse_move(to, MouseButton::Left, none);
    cx.simulate_mouse_up(to, MouseButton::Left, none);
    assert_eq!(log.take(), [moved("r0", "b", Some("r2"))]);
}

#[gpui::test]
fn files_dropped_on_the_list_are_told(cx: &mut TestAppContext) {
    let (_, log, cx) = filled(cx, ListSpec { name: "中转".into(), total: 2, ..ListSpec::default() }, Ways { takes: true, ..Ways::default() }, 2);
    let (at, file) = (point(px(40.0), px(30.0)), std::path::PathBuf::from("a.png"));
    cx.simulate_event(gpui::FileDropEvent::Entered { position: at, paths: gpui::ExternalPaths(vec![file.clone()].into()) });
    cx.simulate_event(gpui::FileDropEvent::Pending { position: at });
    cx.simulate_event(gpui::FileDropEvent::Submit { position: at });
    assert_eq!(log.take(), [Told::Done(ListDone::Files(vec![file]))]);
}

fn drop_files(cx: &mut VisualTestContext, from: gpui::Point<gpui::Pixels>, to: gpui::Point<gpui::Pixels>) {
    let paths = ExternalPaths(vec!["z.txt".into(), "甲.png".into(), "z.txt".into()].into());
    cx.simulate_event(gpui::FileDropEvent::Entered { position: from, paths });
    cx.simulate_event(gpui::FileDropEvent::Pending { position: from });
    cx.simulate_event(gpui::FileDropEvent::Submit { position: to });
}

#[gpui::test]
fn file_target_is_the_row_under_submit_even_when_other_rows_are_chosen(cx: &mut TestAppContext) {
    let ways = Ways { takes: true, file_target_revision: Some(7), many: true, sorts: true, ..Ways::default() };
    let (list, log, cx) = filled(cx, ListSpec { total: 3, ..ListSpec::default() }, ways, 3);
    cx.update(|_, cx| list.update(cx, |list, cx| list.choose(vec!["r0".into(), "r2".into()], cx)));
    cx.redraw();
    let from = row_middle(&list, 0, cx);
    let to = row_middle(&list, 1, cx);
    drop_files(cx, from, to);
    let paths = vec!["z.txt".into(), "甲.png".into(), "z.txt".into()];
    assert_eq!(log.take(), [Told::Done(ListDone::FilesOn { id: "r1".into(), revision: 7, paths })]);
    assert_eq!(order(&list, cx), ["r0", "r1", "r2"]);
    assert_eq!(cx.update(|_, cx| list.read(cx).chosen().to_vec()), ["r0", "r2"]);
}

#[gpui::test]
fn heads_empty_space_and_unloaded_rows_keep_the_original_file_event(cx: &mut TestAppContext) {
    let ways = Ways { takes: true, file_target_revision: Some(1), ..Ways::default() };
    let spec = ListSpec { total: 2, groups: vec![group("a", 2)], ..ListSpec::default() };
    let (list, log, cx) = filled(cx, spec, ways, 1);
    let from = row_middle(&list, 1, cx);
    let head = row_middle(&list, 0, cx);
    let loading = row_middle(&list, 2, cx);
    let blank = point(px(40.0), px(320.0));
    for to in [head, loading, blank] {
        drop_files(cx, from, to);
        assert_eq!(log.take(), [Told::Done(ListDone::Files(vec!["z.txt".into(), "甲.png".into(), "z.txt".into()]))]);
    }
}

#[gpui::test]
fn a_replaced_row_cannot_receive_files_from_its_previous_frame(cx: &mut TestAppContext) {
    let ways = Ways { takes: true, file_target_revision: Some(4), ..Ways::default() };
    let (list, log, cx) = filled(cx, ListSpec { total: 2, ..ListSpec::default() }, ways, 2);
    let position = row_middle(&list, 0, cx);
    let paths = ExternalPaths(vec!["file".into()].into());
    cx.simulate_event(gpui::FileDropEvent::Entered { position, paths });
    cx.update(|window, cx| {
        list.update(cx, |list, cx| list.put_rows(0, numbered(9, 1), cx));
        window.dispatch_event(gpui::PlatformInput::FileDrop(gpui::FileDropEvent::Submit { position }), cx);
    });
    cx.run_until_parked();
    assert_eq!(log.take(), [Told::Done(ListDone::Files(vec!["file".into()]))]);
    cx.redraw();
    drop_files(cx, position, position);
    assert!(matches!(log.take().as_slice(), [Told::Done(ListDone::FilesOn { id, .. })] if id.as_ref() == "r9"));
}

fn order(list: &Entity<List>, cx: &mut VisualTestContext) -> Vec<SharedString> {
    cx.update(|_, cx| {
        let list = list.read(cx);
        (0..list.spec.total).filter_map(|at| list.held.find(at).map(|row| row.id.clone())).collect()
    })
}

fn give(list: &Entity<List>, rows: &[usize], cx: &mut VisualTestContext) {
    let total = rows.len();
    let rows = rows.iter().flat_map(|at| numbered(*at, 1)).collect();
    cx.update(|_, cx| {
        list.update(cx, |list, cx| {
            let spec = ListSpec { total, ..list.spec.clone() };
            list.respec(spec, cx);
            list.put_rows(0, rows, cx);
        });
    });
    cx.run_until_parked();
}

fn row_middle(list: &Entity<List>, at: usize, cx: &mut VisualTestContext) -> gpui::Point<gpui::Pixels> {
    cx.update(|_, cx| list.read(cx).state.bounds_for_item(at).expect("on screen").center())
}

#[gpui::test]
fn rows_do_not_move_under_a_resting_mouse(cx: &mut TestAppContext) {
    let (list, _, cx) = filled(cx, ListSpec { name: "会话".into(), total: 3, ..ListSpec::default() }, Ways::default(), 3);
    let at = row_middle(&list, 1, cx);
    cx.simulate_mouse_move(at, None, Modifiers::default());
    give(&list, &[2, 0, 1, 3], cx);
    assert_eq!(order(&list, cx), ["r0", "r1", "r2"]);
    cx.simulate_mouse_move(point(px(355.0), px(398.0)), None, Modifiers::default());
    cx.update(|_, cx| list.update(cx, |list, cx| list.pointer(false, cx)));
    assert_eq!(order(&list, cx), ["r2", "r0", "r1", "r3"]);
    cx.update(|_, cx| list.update(cx, |list, cx| list.pointer(true, cx)));
    give(&list, &[0, 1, 2, 3], cx);
    assert_eq!(order(&list, cx), ["r2", "r0", "r1", "r3"]);
    cx.wait(11_000);
    assert_eq!(order(&list, cx), ["r0", "r1", "r2", "r3"]);
}

#[gpui::test]
fn what_the_user_did_shows_at_once(cx: &mut TestAppContext) {
    let (list, _, cx) = filled(cx, ListSpec { name: "会话".into(), total: 3, ..ListSpec::default() }, Ways::default(), 3);
    let at = row_middle(&list, 1, cx);
    cx.simulate_mouse_move(at, None, Modifiers::default());
    cx.simulate_click(at, Modifiers::default());
    give(&list, &[0, 2], cx);
    assert_eq!(order(&list, cx), ["r0", "r2"]);
}

#[gpui::test]
fn rows_glide_to_their_new_places(cx: &mut TestAppContext) {
    let (list, _, cx) = filled(cx, ListSpec { name: "会话".into(), total: 3, ..ListSpec::default() }, Ways::default(), 3);
    let tall = row_middle(&list, 1, cx).y - row_middle(&list, 0, cx).y;
    cx.update(|_, cx| list.update(cx, |list, cx| list.pointer(false, cx)));
    give(&list, &[1, 0, 2], cx);
    let off = |id: &'static str, cx: &mut VisualTestContext| cx.update(|_, cx| list.update(cx, |list, cx| list.off_by(&id.into(), cx)));
    assert_eq!((off("r1", cx), off("r0", cx), off("r2", cx)), (tall, -tall, px(0.0)));
    cx.wait(300);
    cx.redraw();
    assert_eq!(off("r1", cx), px(0.0));
}

#[gpui::test]
fn new_rows_above_do_not_push_what_is_being_read(cx: &mut TestAppContext) {
    let (list, _, cx) = filled(cx, ListSpec { name: "历史".into(), total: 60, ..ListSpec::default() }, Ways::default(), 60);
    cx.update(|_, cx| list.read(cx).state.scroll_to(gpui::ListOffset { item_ix: 20, offset_in_item: px(5.0) }));
    cx.redraw();
    let top = |cx: &mut VisualTestContext, at: usize| cx.update(|_, cx| list.read(cx).state.bounds_for_item(at).map(|bounds| bounds.top()));
    let before = top(cx, 22);
    let rows: Vec<_> = [100, 101].into_iter().chain(0..60).collect();
    give(&list, &rows, cx);
    cx.redraw();
    assert_eq!(top(cx, 24), before);
}

#[gpui::test]
fn a_row_has_a_menu_and_its_shortcuts(cx: &mut TestAppContext) {
    use crate::context_menu::{MenuGroup, MenuItem, MenuSpec};
    let menu: RowMenu = Rc::new(|rows, _, _| MenuSpec::new(format!("{} 行", rows.len()), vec![MenuGroup::new(vec![MenuItem::new("delete", "删除").shortcut("Delete")])]));
    let (list, log, cx) = filled(cx, ListSpec { name: "历史".into(), total: 4, ..ListSpec::default() }, Ways { many: true, menu: Some(menu), ..Ways::default() }, 4);
    let told = |rows: &[usize]| Told::Done(ListDone::Menu { rows: rows.iter().map(|at| format!("r{at}").into()).collect(), item: "delete".into() });
    let at = row_middle(&list, 1, cx);
    cx.simulate_mouse_down(at, MouseButton::Right, Modifiers::default());
    cx.press(Role::MenuItem, "删除");
    assert_eq!(log.take(), [told(&[1])]);
    cx.keys("delete");
    assert_eq!(log.take(), [told(&[1])]);
    cx.keys("secondary-a");
    log.take();
    cx.keys("shift-f10");
    cx.need(Role::Menu, "4 行");
    cx.keys("enter");
    assert_eq!(log.take(), [told(&[0, 1, 2, 3])]);
}

#[cfg(target_os = "macos")]
#[gpui::test]
fn on_a_mac_command_backspace_is_the_delete_of_the_row_menu(cx: &mut TestAppContext) {
    use crate::context_menu::{MenuGroup, MenuItem, MenuSpec};
    let menu: RowMenu = Rc::new(|_, _, _| MenuSpec::new("行", vec![MenuGroup::new(vec![MenuItem::new("delete", "删除").shortcut("Delete")])]));
    let (_, log, cx) = filled(cx, ListSpec { name: "历史".into(), total: 4, ..ListSpec::default() }, Ways { menu: Some(menu), ..Ways::default() }, 4);
    cx.keys("backspace");
    assert!(log.take().is_empty());
    cx.keys("cmd-backspace");
    assert_eq!(log.take(), [Told::Done(ListDone::Menu { rows: vec!["r0".into()], item: "delete".into() })]);
}

#[gpui::test]
fn a_row_is_renamed_in_its_place(cx: &mut TestAppContext) {
    let (_, log, cx) = filled(cx, ListSpec { name: "会话".into(), total: 2, ..ListSpec::default() }, Ways { renames: true, ..Ways::default() }, 2);
    cx.keys("f2");
    cx.redraw();
    cx.simulate_input("新名字");
    cx.keys("enter");
    assert_eq!(log.take(), [Told::Done(ListDone::Rename { id: "r0".into(), name: "新名字".into() })]);
    cx.keys("f2");
    cx.redraw();
    cx.simulate_input("算了");
    cx.keys("escape down");
    assert!(log.take().is_empty());
    assert!(cx.node(Role::TextInput, "改名 第 0 行").is_none());
}

#[gpui::test]
fn holding_space_looks_and_tapping_it_presses(cx: &mut TestAppContext) {
    let (_, log, cx) = filled(cx, ListSpec { name: "历史".into(), total: 2, ..ListSpec::default() }, Ways { peeks: true, ..Ways::default() }, 2);
    let space = gpui::Keystroke::parse("space").expect("a key");
    let mut hold = |millis: u64| {
        cx.update(|window, cx| window.dispatch_keystroke(space.clone(), cx));
        cx.wait(millis);
        cx.simulate_event(KeyUpEvent { keystroke: space.clone() });
        log.take()
    };
    assert_eq!(hold(100), [press(0)]);
    let look = |on: bool| Told::Done(ListDone::Peek { id: "r0".into(), on });
    assert_eq!(hold(400), [look(true), look(false)]);
}

#[gpui::test]
fn the_number_of_a_group_can_be_other_words(cx: &mut TestAppContext) {
    let (list, _, cx) = listed(cx, ListSpec { total: 3, groups: vec![group("a", 1), group("b", 1), group("c", 1)], ..ListSpec::default() });
    cx.update(|_, cx| {
        list.update(cx, |list, cx| {
            list.set_badges([("b".into(), "9 / 40".into()), ("c".into(), "".into())].into(), cx);
            assert_eq!(["a", "b", "c"].map(|id| list.badge(&id.into(), 1)), ["1", "9 / 40", ""]);
        });
    });
    cx.need(Role::Button, "b");
}

#[gpui::test]
fn a_low_list_is_as_tall_as_what_wraps_in_it(cx: &mut TestAppContext) {
    let long = "很长的一段说明，要折成好几行才放得下".repeat(12);
    let (list, _, cx) = listed(cx, ListSpec { name: "说明".into(), total: 2, tallest: Some(380.0), ..ListSpec::default() });
    let tall = move |words: String| Row { extra: Some(Rc::new(move |_, _| div().w_full().child(words.clone()).into_any_element())), ..Row::new("r0", "第 0 行") };
    cx.update(|_, cx| list.update(cx, |list, cx| list.put_rows(0, vec![tall(long), Row::new("r1", "第 1 行")], cx)));
    let settle = |cx: &mut VisualTestContext| {
        for _ in 0..4 {
            cx.redraw();
        }
        cx.update(|_, cx| {
            let state = &list.read(cx).state;
            (state.max_offset_for_scrollbar().y, state.viewport_bounds().size.height)
        })
    };
    let (more, high) = settle(cx);
    assert_eq!(more, px(0.0));
    cx.update(|_, cx| list.update(cx, |list, cx| list.put_rows(0, vec![Row::new("r0", "第 0 行")], cx)));
    let (more, low) = settle(cx);
    assert!(more == px(0.0) && low + px(20.0) < high, "{low:?} {high:?}");
}

#[gpui::test]
fn in_high_contrast_the_picked_row_has_an_edge(cx: &mut TestAppContext) {
    let look = crate::testing::strong();
    let kept: Rc<RefCell<Option<Entity<List>>>> = Rc::default();
    let given = Rc::clone(&kept);
    let (_, cx) = crate::testing::show_as(cx, &look, move |_, cx| {
        let list = given.borrow_mut().get_or_insert_with(|| cx.new(|cx| {
            let mut list = List::new(ListSpec { name: "历史".into(), total: 2, picks: true, ..ListSpec::default() }, cx);
            list.put_rows(0, numbered(0, 2), cx);
            list.pick(Some("r1".into()), cx);
            list
        })).clone();
        div().size_full().child(list)
    });
    cx.redraw();
    assert_eq!(cx.edges(Role::ListItem, "第 1 行"), [Theme::new(&look).colors.edge_on]);
    assert!(cx.edges(Role::ListItem, "第 0 行").is_empty());
}

#[gpui::test]
fn a_tick_says_whether_it_is_on(cx: &mut TestAppContext) {
    let (_, _, cx) = filled(cx, ListSpec { name: "历史".into(), total: 2, ..ListSpec::default() }, Ways { many: true, ..Ways::default() }, 2);
    assert_eq!(cx.need(Role::CheckBox, "第 1 行").toggled(), Some(gpui::Toggled::False));
    cx.press(Role::CheckBox, "第 1 行");
    assert_eq!(cx.need(Role::CheckBox, "第 1 行").toggled(), Some(gpui::Toggled::True));
}

fn dragging(from: gpui::Point<gpui::Pixels>, to: gpui::Point<gpui::Pixels>, cx: &mut VisualTestContext) {
    cx.simulate_mouse_down(from, MouseButton::Left, Modifiers::default());
    cx.simulate_mouse_move(from + point(px(0.0), px(8.0)), MouseButton::Left, Modifiers::default());
    cx.simulate_mouse_move(to, MouseButton::Left, Modifiers::default());
}

#[gpui::test]
fn a_row_dropped_where_its_group_just_went_away_stays(cx: &mut TestAppContext) {
    let spec = ListSpec { name: "待办".into(), total: 4, groups: vec![group("a", 2), group("b", 2)], ..ListSpec::default() };
    let (list, log, cx) = filled(cx, spec.clone(), Ways { sorts: true, crosses: true, ..Ways::default() }, 4);
    let (from, to) = (row_middle(&list, 1, cx), row_middle(&list, 4, cx));
    dragging(from, to, cx);
    cx.update(|_, cx| {
        list.update(cx, |list, cx| {
            list.respec(ListSpec { total: 2, groups: vec![group("a", 2)], ..spec }, cx);
            list.put_rows(0, numbered(0, 2), cx);
        });
    });
    cx.simulate_mouse_up(to, MouseButton::Left, Modifiers::default());
    assert_eq!(log.take(), [moved("r0", "a", None)]);
}

#[gpui::test]
fn the_row_that_was_taken_is_the_one_that_moves(cx: &mut TestAppContext) {
    let (list, log, cx) = filled(cx, ListSpec { name: "收藏".into(), total: 5, ..ListSpec::default() }, Ways { sorts: true, ..Ways::default() }, 5);
    let (from, to) = (row_middle(&list, 2, cx), row_middle(&list, 0, cx) - point(px(0.0), px(4.0)));
    dragging(from, to, cx);
    give(&list, &[9, 0, 1, 2, 3, 4], cx);
    cx.simulate_mouse_up(to, MouseButton::Left, Modifiers::default());
    assert_eq!(log.take(), [moved("r2", "", Some("r9"))]);
    dragging(row_middle(&list, 1, cx), to, cx);
    give(&list, &[0, 1, 2], cx);
    cx.simulate_mouse_up(to, MouseButton::Left, Modifiers::default());
    assert_eq!(log.take(), []);
}

#[gpui::test]
fn shift_picks_from_where_the_cursor_last_stood(cx: &mut TestAppContext) {
    let (list, log, cx) = filled(cx, ListSpec { name: "历史".into(), total: 8, ..ListSpec::default() }, Ways { many: true, ..Ways::default() }, 8);
    cx.keys("down down down shift-down");
    assert_eq!(log.take(), [picks([3, 4])]);
    cx.keys("shift-down");
    assert_eq!(log.take(), [picks([3, 4, 5])]);
    give(&list, &[9, 0, 1, 2, 3, 4, 5, 6, 7], cx);
    cx.wait(400);
    log.take();
    cx.keys("shift-down");
    assert_eq!(log.take(), [picks([3, 4, 5, 6])]);
}

#[gpui::test]
fn the_cursor_stays_on_its_row_when_rows_come_and_go(cx: &mut TestAppContext) {
    let (list, log, cx) = filled(cx, ListSpec { name: "历史".into(), total: 5, ..ListSpec::default() }, Ways::default(), 5);
    cx.keys("end");
    give(&list, &[1, 2, 3, 4], cx);
    cx.keys("enter");
    assert_eq!(log.take(), [Told::Event(ListEvent::Press { id: "r4".into(), at: 3 })]);
    cx.keys("up");
    cx.wait(400);
    cx.update(|_, cx| {
        list.update(cx, |list, cx| {
            for rows in [vec![9, 1, 2, 3, 4], vec![8, 9, 1, 2, 3, 4]] {
                list.respec(ListSpec { name: "历史".into(), total: rows.len(), ..ListSpec::default() }, cx);
                list.put_rows(0, rows.iter().flat_map(|at| numbered(*at, 1)).collect(), cx);
            }
        });
    });
    cx.keys("enter");
    assert_eq!(log.take(), [Told::Event(ListEvent::Press { id: "r3".into(), at: 4 })]);
}

fn clicked_times(list: &Entity<List>, at: usize, count: usize, cx: &mut VisualTestContext) {
    let position = row_middle(list, at, cx);
    for click_count in 1..=count {
        cx.simulate_event(gpui::MouseDownEvent { button: MouseButton::Left, position, modifiers: Modifiers::default(), click_count, first_mouse: false });
        cx.simulate_event(gpui::MouseUpEvent { position, button: MouseButton::Left, modifiers: Modifiers::default(), click_count });
    }
    cx.run_until_parked();
}

#[gpui::test]
fn a_double_click_acts_once_and_then_opens(cx: &mut TestAppContext) {
    let (list, log, cx) = filled(cx, ListSpec { name: "文件".into(), total: 1, ..ListSpec::default() }, Ways { many: true, ..Ways::default() }, 0);
    cx.update(|_, cx| list.update(cx, |list, cx| list.put_rows(0, vec![Row { doubles: true, ..Row::new("r0", "甲") }], cx)));
    cx.redraw();
    log.take();
    clicked_times(&list, 0, 3, cx);
    assert_eq!(log.take(), [picks([0]), Told::Done(ListDone::Double("r0".into()))]);
    cx.update(|window, cx| window.focus(&list.focus_handle(cx), cx));
    cx.keys("enter");
    assert_eq!(log.take(), [Told::Done(ListDone::Double("r0".into()))]);
}

#[gpui::test]
fn a_row_without_a_double_action_is_pressed_on_every_click(cx: &mut TestAppContext) {
    let (list, log, cx) = filled(cx, ListSpec { name: "历史".into(), total: 1, ..ListSpec::default() }, Ways::default(), 1);
    clicked_times(&list, 0, 2, cx);
    assert_eq!(log.take(), [press(0), press(0)]);
}

#[gpui::test]
fn renaming_keeps_edits_on_switch_and_returns_focus_after_blur_click(cx: &mut TestAppContext) {
    let (list, log, cx) = filled(cx, ListSpec { name: "会话".into(), total: 2, ..ListSpec::default() }, Ways { renames: true, ..Ways::default() }, 2);
    cx.update(|window, _| window.activate_window());
    cx.run_until_parked();
    cx.keys("f2");
    cx.redraw();
    cx.simulate_input("甲改");
    cx.update(|window, cx| list.update(cx, |list, cx| list.rename(&"r1".into(), window, cx)));
    cx.redraw();
    assert_eq!(log.take(), [Told::Done(ListDone::Rename { id: "r0".into(), name: "甲改".into() })]);
    cx.simulate_input("乙改");
    let other = row_middle(&list, 0, cx);
    cx.simulate_click(other, Modifiers::default());
    cx.redraw();
    assert_eq!(log.take(), [Told::Done(ListDone::Rename { id: "r1".into(), name: "乙改".into() }), press(0)]);
    assert!(cx.update(|window, cx| list.focus_handle(cx).is_focused(window)));
    cx.keys("enter");
    assert_eq!(log.take(), [press(0)]);
}

#[test]
fn external_drag_payload_uses_preprobed_entries_without_touching_disk() {
    use std::path::PathBuf;
    use gpui::ExternalDragPayload;

    assert!(super::outside(Vec::new()).is_none());
    let (file, folder) = if cfg!(windows) {
        (PathBuf::from(r"\\offline-share\docs\report.pdf"), PathBuf::from(r"\\offline-share\docs\archive"))
    } else {
        (PathBuf::from("/offline-share/docs/report.pdf"), PathBuf::from("/offline-share/docs/archive"))
    };
    let Some(ExternalDragPayload::Files(paths)) =
        super::outside(vec![(file.clone(), false), (folder.clone(), true)])
    else {
        panic!("expected file drag payload");
    };
    assert_eq!(paths.entries(), &[(file, false), (folder, true)]);
}
