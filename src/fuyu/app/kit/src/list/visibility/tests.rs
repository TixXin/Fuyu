use std::{cell::Cell, rc::Rc};

use gpui::{AppContext, Focusable, ParentElement, ScrollDelta, ScrollEvent, Styled, TestAppContext, VisualTestContext, div, point, px};

use crate::{
    grid::{Columns, Grid, GridSpec},
    list::{List, ListSpec, Row, TailChanged, TailVisibility},
    testing::{Log, Seen, show},
};

fn rows(start: usize, end: usize) -> Vec<Row> {
    (start..end).map(|at| Row::new(format!("r{at}"), format!("第 {at} 项"))).collect()
}

#[gpui::test]
fn a_wheel_can_clip_a_previously_whole_tail(cx: &mut TestAppContext) {
    let list = cx.update(|cx| {
        let list = cx.new(|cx| List::new(ListSpec { total: 12, ..ListSpec::default() }, cx));
        list.update(cx, |list, cx| list.put_rows(0, rows(0, 12), cx));
        list
    });
    let shown = list.clone();
    let cx = show(cx, move |_, _| div().w_full().h(px(150.0)).child(shown.clone()));
    cx.simulate_scale_factor_change(1.25);
    cx.update(|window, cx| window.focus(&list.focus_handle(cx), cx));
    cx.redraw();
    let read = |cx: &mut VisualTestContext| cx.update(|window, cx| list.read(cx).tail_visibility(window));
    assert_eq!(read(cx).visibility, TailVisibility::Clipped);
    let changes = Log::default();
    let log = changes.clone();
    cx.update(|_, cx| cx.subscribe(&list, move |_, _: &TailChanged, _| log.add(())).detach());
    cx.keys("end");
    cx.redraw();
    let whole = read(cx);
    assert_eq!(whole.visibility, TailVisibility::Whole);
    assert_eq!(whole.bounds, whole.visible);
    changes.take();
    cx.simulate_event(ScrollEvent {
        position: point(px(60.0), px(60.0)),
        delta: ScrollDelta::Pixels(point(px(0.0), px(12.0))),
        ..ScrollEvent::default()
    });
    cx.run_until_parked();
    cx.redraw();
    let clipped = read(cx);
    assert_eq!(clipped.visibility, TailVisibility::Clipped);
    let height = clipped.visible.unwrap().size.height;
    assert!(height > px(0.0) && height < clipped.bounds.unwrap().size.height);
    assert_eq!(changes.take().len(), 1);
    cx.redraw();
    assert!(changes.take().is_empty());
}

#[gpui::test]
fn an_old_row_with_the_same_id_needs_current_data_and_a_new_paint(cx: &mut TestAppContext) {
    let spec = ListSpec { name: "清单".into(), total: 120, ..ListSpec::default() };
    let list = cx.update(|cx| cx.new(|cx| List::new(spec.clone(), cx)));
    let shown = list.clone();
    let cx = show(cx, move |_, _| div().w_full().h(px(160.0)).child(shown.clone()));
    let read = |cx: &mut VisualTestContext| cx.update(|window, cx| list.read(cx).tail_visibility(window));
    cx.update(|window, cx| window.focus(&list.focus_handle(cx), cx));
    cx.keys("end");
    cx.redraw();
    assert_eq!(read(cx).visibility, TailVisibility::Missing);
    cx.update(|_, cx| list.update(cx, |list, cx| list.put_rows(80, rows(80, 120), cx)));
    cx.redraw();
    let old = read(cx);
    assert_eq!(old.visibility, TailVisibility::Whole);
    cx.update(|window, cx| list.update(cx, |list, cx| {
        list.respec(spec, cx);
        assert_ne!(list.tail_visibility(window).generation, old.generation);
        assert_ne!(list.tail_visibility(window).visibility, TailVisibility::Whole);
        list.rows_failed(80, cx);
    }));
    cx.redraw();
    assert_eq!(read(cx).visibility, TailVisibility::Missing);
    cx.update(|window, cx| list.update(cx, |list, cx| {
        list.put_rows(80, rows(80, 120), cx);
        assert_ne!(list.tail_visibility(window).visibility, TailVisibility::Whole);
    }));
    cx.redraw();
    assert_eq!(read(cx).visibility, TailVisibility::Whole);
}

#[gpui::test]
fn releasing_a_deferred_batch_does_not_deliver_it_to_a_new_generation(cx: &mut TestAppContext) {
    let spec = ListSpec { total: 3, ..ListSpec::default() };
    let list = cx.update(|cx| {
        let list = cx.new(|cx| List::new(spec.clone(), cx));
        list.update(cx, |list, cx| list.put_rows(0, rows(0, 3), cx));
        list
    });
    let shown = list.clone();
    let cx = show(cx, move |_, _| div().w_full().h(px(240.0)).child(shown.clone()));
    let read = |cx: &mut VisualTestContext| cx.update(|window, cx| list.read(cx).tail_visibility(window).visibility);
    cx.simulate_mouse_move(point(px(60.0), px(20.0)), None, gpui::Modifiers::default());
    cx.redraw();
    assert_eq!(read(cx), TailVisibility::Whole);
    cx.update(|_, cx| list.update(cx, |list, cx| {
        list.respec(spec.clone(), cx);
        list.put_rows(0, rows(0, 3).into_iter().rev().collect(), cx);
    }));
    cx.redraw();
    assert_ne!(read(cx), TailVisibility::Whole);
    cx.update(|_, cx| list.update(cx, |list, cx| list.respec(spec, cx)));
    cx.simulate_mouse_move(point(px(60.0), px(350.0)), None, gpui::Modifiers::default());
    cx.redraw();
    assert_eq!(read(cx), TailVisibility::Missing);
}

#[gpui::test]
fn the_last_cell_can_fit_even_when_the_unused_column_is_clipped(cx: &mut TestAppContext) {
    let grid = cx.update(|cx| {
        let spec = GridSpec { total: 5, columns: Columns::Count(3), ..GridSpec::default() };
        let grid = cx.new(|cx| Grid::new(spec, cx));
        grid.update(cx, |grid, cx| grid.put_rows(0, rows(0, 5), cx));
        grid
    });
    let shown = grid.clone();
    let width = Rc::new(Cell::new(240.0));
    let clip = width.clone();
    let cx = show(cx, move |_, _| {
        let width = clip.get();
        div().w(px(width)).overflow_hidden().children((width > 0.0).then(|| div().w(px(330.0)).h(px(300.0)).child(shown.clone())))
    });
    let read = |cx: &mut VisualTestContext| cx.update(|window, cx| grid.read(cx).tail_visibility(window));
    cx.redraw();
    assert_eq!(read(cx).visibility, TailVisibility::Whole);
    width.set(180.0);
    cx.redraw();
    let cut = read(cx);
    assert_eq!(cut.visibility, TailVisibility::Clipped);
    assert!(cut.visible.unwrap().size.width < cut.bounds.unwrap().size.width);
    width.set(0.0);
    cx.redraw();
    assert_eq!(read(cx).visibility, TailVisibility::Unknown);
}
