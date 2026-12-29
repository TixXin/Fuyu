use std::cell::RefCell;

use gpui::{Entity, Modifiers, MouseButton, MouseUpEvent, PlatformInput, Point, ScrollDelta, ScrollEvent, TestAppContext, VisualTestContext};

use super::*;
use crate::testing::{Log, Seen, show};

fn columns() -> Vec<Column> {
    vec![Column::new("name", "程序").least(100.0).sorts(), Column::new("cpu", "处理器").side(Side::End).width(Width::Fixed(90.0)).sorts(), Column::new("note", "备注").width(Width::Share(2.0))]
}

fn line(name: &'static str, cpu: f64) -> Line {
    Line { id: name.into(), cells: vec![Cell::words(name), Cell::number(format!("{cpu:.1}%"), cpu), Cell::words("—").by(Key::None)], presses: true }
}

fn lines() -> Vec<Line> {
    vec![line("Chrome", 12.5), line("agent", 40.0), line("Fuyu", 0.3)]
}

fn drawn(cx: &mut TestAppContext, spec: TableSpec, wide: f32) -> (Entity<Table>, Log<TableEvent>, &mut VisualTestContext) {
    let log = Log::default();
    let given = log.clone();
    let made = Rc::new(RefCell::new(None));
    let kept = Rc::clone(&made);
    let cx = show(cx, move |_, cx| {
        let table = kept
            .borrow_mut()
            .get_or_insert_with(|| {
                let table = cx.new(|cx| Table::new(spec.clone(), cx));
                let log = given.clone();
                cx.subscribe(&table, move |_, event: &TableEvent, _| log.add(event.clone())).detach();
                table
            })
            .clone();
        div().w(px(wide)).h(px(300.0)).child(table)
    });
    cx.redraw();
    cx.redraw();
    let table = made.borrow().clone().expect("the table was drawn");
    (table, log, cx)
}

fn names(cx: &mut VisualTestContext) -> Vec<String> {
    let mut rows: Vec<_> = cx.nodes().iter().filter(|node| node.role() == Role::Row).filter_map(|node| Some((node.position_in_set()?, node.label()?.to_owned()))).collect();
    rows.sort();
    rows.into_iter().map(|(_, name)| name).collect()
}

fn sort(column: &'static str, down: bool) -> Sort {
    Sort { column: column.into(), down }
}

#[test]
fn widths_fill_the_room_and_never_go_under_the_least() {
    let none = |_: &Column| None;
    let total = |made: &[f32]| made.iter().sum::<f32>();
    let made = widths(&columns(), none, 690.0);
    assert_eq!(made, [200.0, 90.0, 400.0]);
    let small = widths(&columns(), none, 300.0);
    assert_eq!(small, [100.0, 90.0, 110.0]);
    let tight = widths(&columns(), none, 120.0);
    assert_eq!(tight, [100.0, 90.0, 72.0]);
    assert!(total(&tight) > 120.0);
    let set = widths(&columns(), |column| (column.id == "note").then_some(150.0), 690.0);
    assert_eq!(set, [450.0, 90.0, 150.0]);
    assert!(widths(&[], none, 100.0).is_empty());
    let fixed = [
        Column::new("a", "甲").least(110.0).width(Width::Fixed(-2.0)),
        Column::new("b", "乙").least(85.0).width(Width::Fixed(f32::INFINITY)),
        Column::new("c", "丙").least(95.0),
        Column::new("d", "丁").least(f32::NAN).width(Width::Share(f32::NAN)),
    ];
    let made = widths(&fixed, |column| (column.id == "c").then_some(40.0), 300.0);
    assert_eq!(&made[..3], &[110.0, 85.0, 95.0]);
    assert!(made[3].is_finite() && made[3] > 0.0);
}

#[test]
fn lines_without_a_key_stay_last_both_ways() {
    let mut all = lines();
    all.insert(1, Line { id: "?".into(), cells: vec![Cell::words("?"), Cell::words("—").by(Key::None)], presses: false });
    let ids = |down: bool| order(&columns(), &all, Some(&sort("cpu", down))).into_iter().map(|at| all[at].id.clone()).collect::<Vec<_>>();
    assert_eq!(ids(true), ["agent", "Chrome", "Fuyu", "?"]);
    assert_eq!(ids(false), ["Fuyu", "Chrome", "agent", "?"]);
    assert_eq!(order(&columns(), &all, Some(&sort("gone", true))), [0, 1, 2, 3]);
}

#[test]
fn a_row_is_found_by_its_id_where_it_stands_now() {
    let all = lines();
    let by_cpu = order(&columns(), &all, Some(&sort("cpu", true)));
    assert_eq!(row_of(&[0, 1, 2], &all, &"Chrome".into()), Some(0));
    assert_eq!(row_of(&by_cpu, &all, &"Chrome".into()), Some(1));
    assert_eq!(row_of(&by_cpu, &all, &"Word".into()), None);
}

#[gpui::test]
fn a_press_on_a_title_sorts_and_another_turns_it_round(cx: &mut TestAppContext) {
    let (_, log, cx) = drawn(cx, TableSpec { name: "程序".into(), columns: columns(), lines: lines(), ..TableSpec::default() }, 380.0);
    assert_eq!(names(cx), ["Chrome", "agent", "Fuyu"]);
    cx.press(Role::ColumnHeader, "处理器");
    assert_eq!(names(cx), ["agent", "Chrome", "Fuyu"]);
    cx.press(Role::ColumnHeader, "处理器 从大到小");
    assert_eq!(names(cx), ["Fuyu", "Chrome", "agent"]);
    cx.press(Role::ColumnHeader, "程序");
    assert_eq!(names(cx), ["agent", "Chrome", "Fuyu"]);
    assert_eq!(log.take(), [TableEvent::Sort(sort("cpu", true)), TableEvent::Sort(sort("cpu", false)), TableEvent::Sort(sort("name", false))]);
    cx.press(Role::ColumnHeader, "备注");
    assert!(log.take().is_empty());
}

#[gpui::test]
fn new_numbers_keep_the_order_and_the_place(cx: &mut TestAppContext) {
    let spec = TableSpec { name: "程序".into(), columns: columns(), lines: lines(), sort: Some(sort("cpu", true)), picks: true, ..TableSpec::default() };
    let (table, log, cx) = drawn(cx, spec.clone(), 380.0);
    cx.update(|window, cx| window.focus(&table.focus_handle(cx), cx));
    cx.keys("down enter");
    assert_eq!(log.take(), [TableEvent::Pick("Chrome".into()), TableEvent::Press("Chrome".into())]);
    let new = TableSpec { lines: vec![line("Chrome", 1.0), line("agent", 2.0), line("Fuyu", 3.0), line("Word", 0.0)], sort: None, ..spec };
    cx.update(|_, cx| table.update(cx, |table, cx| table.respec(new, cx)));
    assert_eq!(names(cx), ["Fuyu", "agent", "Chrome", "Word"]);
    cx.keys("enter");
    assert_eq!(log.take(), [TableEvent::Press("Chrome".into())]);
}

#[gpui::test]
fn a_column_is_pulled_wider_and_told(cx: &mut TestAppContext) {
    let (table, log, cx) = drawn(cx, TableSpec { name: "程序".into(), columns: columns(), lines: lines(), ..TableSpec::default() }, 380.0);
    let node = cx.need(Role::ColumnHeader, "处理器").bounds().expect("it has a place");
    let scale = cx.update(|window, _| f64::from(window.scale_factor()));
    let edge = point(px((node.x1 / scale) as f32), px(((node.y0 + node.y1) / 2.0 / scale) as f32));
    let none = Modifiers::default();
    cx.simulate_mouse_down(edge, MouseButton::Left, none);
    cx.simulate_mouse_move(edge + point(px(10.0), px(0.0)), MouseButton::Left, none);
    cx.simulate_mouse_move(edge + point(px(30.0), px(0.0)), MouseButton::Left, none);
    cx.simulate_mouse_up(edge + point(px(30.0), px(0.0)), MouseButton::Left, none);
    assert_eq!(log.take().last(), Some(&TableEvent::Width { column: "cpu".into(), wide: Some(120.0) }));
    assert!(cx.update(|_, cx| table.read(cx).pulled.is_none()));
    assert_eq!(cx.update(|_, cx| table.read(cx).set.get("cpu").copied()), Some(120.0));
    let node = cx.need(Role::ColumnHeader, "处理器").bounds().expect("the edge moved");
    let edge = point(px((node.x1 / scale) as f32), edge.y);
    cx.simulate_mouse_down(edge, MouseButton::Left, none);
    cx.simulate_mouse_move(edge - point(px(10.0), px(0.0)), MouseButton::Left, none);
    cx.simulate_mouse_move(edge - point(px(80.0), px(0.0)), MouseButton::Left, none);
    cx.simulate_mouse_up(edge - point(px(80.0), px(0.0)), MouseButton::Left, none);
    assert_eq!(log.take().last(), Some(&TableEvent::Width { column: "cpu".into(), wide: Some(72.0) }));
}

#[gpui::test]
fn a_narrow_place_scrolls_sideways_with_the_arrows(cx: &mut TestAppContext) {
    let (table, _, cx) = drawn(cx, TableSpec { name: "程序".into(), columns: columns(), lines: lines(), ..TableSpec::default() }, 150.0);
    cx.update(|window, cx| window.focus(&table.focus_handle(cx), cx));
    let key = |name: &'static str| Keystroke::parse(name).expect("a key");
    assert!(cx.update(|_, cx| table.update(cx, |table, cx| table.steer(&key("right"), cx))));
    assert!(cx.update(|_, cx| table.read(cx).across.offset().x) < px(0.0));
    let (wide, _, cx) = drawn(cx, TableSpec { name: "程序".into(), columns: columns(), lines: lines(), ..TableSpec::default() }, 390.0);
    assert!(!cx.update(|_, cx| wide.update(cx, |table, cx| table.steer(&key("right"), cx))));
}

#[gpui::test]
fn many_lines_draw_only_what_is_seen(cx: &mut TestAppContext) {
    let lines = (0..2000).map(|at| Line { id: format!("p{at}").into(), cells: vec![Cell::words(format!("程序 {at}")), Cell::number(at.to_string(), at as f64)], presses: false }).collect();
    let (_, _, cx) = drawn(cx, TableSpec { name: "程序".into(), columns: columns(), lines, ..TableSpec::default() }, 380.0);
    let count = names(cx).len();
    assert!(count > 3 && count < 60, "{count}");
}

fn under_a_counter(cx: &mut TestAppContext, wide: f32) -> (Entity<Table>, Log<()>, &mut VisualTestContext) {
    let log = Log::default();
    let given = log.clone();
    let made = Rc::new(RefCell::new(None));
    let kept = Rc::clone(&made);
    let spec = TableSpec { name: "程序".into(), columns: columns(), lines: lines(), ..TableSpec::default() };
    let cx = show(cx, move |_, cx| {
        let table = kept.borrow_mut().get_or_insert_with(|| cx.new(|cx| Table::new(spec.clone(), cx))).clone();
        let log = given.clone();
        div().w(px(wide)).h(px(300.0)).on_scroll(move |_, _, _| log.add(())).child(table)
    });
    cx.redraw();
    cx.redraw();
    let table = made.borrow().clone().expect("the table was drawn");
    (table, log, cx)
}

fn middle(cx: &mut VisualTestContext, role: Role, label: &str) -> Point<Pixels> {
    let node = cx.need(role, label).bounds().expect("it has a place");
    let scale = cx.update(|window, _| f64::from(window.scale_factor()));
    point(px(((node.x0 + node.x1) / 2.0 / scale) as f32), px(((node.y0 + node.y1) / 2.0 / scale) as f32))
}

fn on_a_row(cx: &mut VisualTestContext) -> Point<Pixels> {
    point(middle(cx, Role::ColumnHeader, "程序").x, middle(cx, Role::Row, "Chrome").y)
}

fn swiped(cx: &mut VisualTestContext, at: Point<Pixels>, x: f32, y: f32) {
    cx.simulate_event(ScrollEvent { position: at, delta: ScrollDelta::Pixels(point(px(x), px(y))), ..ScrollEvent::default() });
    cx.run_until_parked();
}

#[gpui::test]
fn a_sideways_swipe_over_a_wide_table_stays_in_it(cx: &mut TestAppContext) {
    let (table, outside, cx) = under_a_counter(cx, 150.0);
    let at = on_a_row(cx);
    swiped(cx, at, -30.0, 4.0);
    assert!(cx.update(|_, cx| table.read(cx).across.offset().x) < px(0.0));
    assert_eq!(outside.take().len(), 0);
    swiped(cx, at, -2000.0, 0.0);
    assert_eq!(cx.update(|_, cx| table.read(cx).across.offset().x + table.read(cx).across.max_offset().x), px(0.0));
    swiped(cx, at, -30.0, 0.0);
    assert_eq!(outside.take().len(), 0);
}

#[gpui::test]
fn an_up_and_down_swipe_over_a_wide_table_goes_on(cx: &mut TestAppContext) {
    let (_, outside, cx) = under_a_counter(cx, 150.0);
    let at = on_a_row(cx);
    swiped(cx, at, 4.0, -30.0);
    assert_eq!(outside.take().len(), 1);
}

#[gpui::test]
fn a_sideways_swipe_over_a_table_that_fits_goes_on(cx: &mut TestAppContext) {
    let (_, outside, cx) = under_a_counter(cx, 390.0);
    let at = on_a_row(cx);
    swiped(cx, at, -30.0, 0.0);
    assert_eq!(outside.take().len(), 1);
}

fn released_after(cx: &mut VisualTestContext, table: &Entity<Table>, at: Point<Pixels>, new: TableSpec) {
    cx.simulate_mouse_down(at, MouseButton::Left, Modifiers::default());
    cx.update(|window, cx| {
        table.update(cx, |table, cx| table.respec(new, cx));
        window.dispatch_event(PlatformInput::MouseUp(MouseUpEvent { position: at, button: MouseButton::Left, modifiers: Modifiers::default(), click_count: 1 }), cx);
    });
    cx.run_until_parked();
}

#[gpui::test]
fn a_release_after_the_order_changed_presses_the_row_that_was_pushed(cx: &mut TestAppContext) {
    let spec = TableSpec { name: "程序".into(), columns: columns(), lines: lines(), sort: Some(sort("cpu", true)), ..TableSpec::default() };
    let (table, log, cx) = drawn(cx, spec.clone(), 380.0);
    let at = middle(cx, Role::Row, "Chrome");
    let new = TableSpec { lines: vec![line("Chrome", 90.0), line("agent", 40.0), line("Fuyu", 0.3)], sort: None, ..spec };
    released_after(cx, &table, at, new);
    assert_eq!(log.take(), [TableEvent::Press("Chrome".into())]);
}

#[gpui::test]
fn a_release_on_a_row_that_is_gone_does_nothing(cx: &mut TestAppContext) {
    let spec = TableSpec { name: "程序".into(), columns: columns(), lines: lines(), picks: true, ..TableSpec::default() };
    let (table, log, cx) = drawn(cx, spec.clone(), 380.0);
    let at = middle(cx, Role::Row, "Chrome");
    let new = TableSpec { lines: vec![line("agent", 40.0), line("Fuyu", 0.3)], ..spec };
    released_after(cx, &table, at, new);
    assert!(log.take().is_empty());
}
