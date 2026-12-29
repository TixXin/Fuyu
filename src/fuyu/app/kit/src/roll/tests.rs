use std::{cell::RefCell, collections::BTreeSet};

use gpui::{AppContext, Context, Entity, Render, Role, SharedString, StatefulInteractiveElement, TestAppContext, VisualTestContext};

use super::*;
use crate::testing::{Seen, show};

struct Lines {
    roll: Roll,
    handles: Vec<FocusHandle>,
}

impl Render for Lines {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        self.roll.follow(window, cx);
        let handles = self.handles.clone();
        div().size_full().child(self.roll.rows(move |at, _, _| {
            let name = SharedString::from(format!("line {at}"));
            div().id(name.clone()).role(Role::Button).aria_label(name).h(px(40.0)).w_full().track_focus(&handles[at].clone().tab_index(0).tab_stop(true)).into_any_element()
        }))
    }
}

fn drawn(cx: &mut TestAppContext, count: usize) -> (Entity<Lines>, &mut VisualTestContext) {
    let made = Rc::new(RefCell::new(None));
    let kept = Rc::clone(&made);
    let cx = show(cx, move |_, cx| {
        let view = kept.borrow_mut().get_or_insert_with(|| cx.new(|cx| {
            let mut roll = Roll::default();
            roll.lay(count, cx);
            Lines { roll, handles: (0..count).map(|_| cx.focus_handle()).collect() }
        })).clone();
        div().size_full().child(view)
    });
    cx.redraw();
    let view = made.borrow().clone().expect("the lines were drawn");
    (view, cx)
}

fn seen(cx: &mut VisualTestContext) -> BTreeSet<usize> {
    cx.nodes().iter().filter_map(|node| node.label()?.strip_prefix("line ")?.parse().ok()).collect()
}

fn focused(view: &Entity<Lines>, cx: &mut VisualTestContext) -> Option<usize> {
    cx.update(|window, cx| view.read(cx).handles.iter().position(|handle| handle.is_focused(window)))
}

#[gpui::test]
fn only_lines_in_sight_are_drawn(cx: &mut TestAppContext) {
    let (view, cx) = drawn(cx, 500);
    let first = seen(cx);
    assert!(first.contains(&0) && first.len() < 20, "{first:?}");
    view.update(cx, |view, cx| {
        view.roll.reveal(400);
        cx.notify();
    });
    let far = seen(cx);
    assert!(far.contains(&400) && !far.contains(&0) && far.len() < 20, "{far:?}");
}

#[gpui::test]
fn tab_walks_past_the_edge_of_what_is_drawn_and_back(cx: &mut TestAppContext) {
    let (view, cx) = drawn(cx, 60);
    for at in 0..40 {
        cx.keys("tab");
        assert_eq!(focused(&view, cx), Some(at));
    }
    for at in (0..39).rev() {
        cx.keys("shift-tab");
        assert_eq!(focused(&view, cx), Some(at));
    }
}

#[gpui::test]
fn the_focused_line_stays_drawn_when_scrolled_away(cx: &mut TestAppContext) {
    let (view, cx) = drawn(cx, 200);
    cx.keys("tab");
    cx.redraw();
    view.update(cx, |view, cx| {
        view.roll.restore((150, 0.0));
        cx.notify();
    });
    cx.redraw();
    let is_held = cx.update(|window, cx| view.read(cx).handles[0].is_rendered(window));
    assert!(is_held);
    assert_eq!(view.read_with(cx, |view, _| view.roll.place()), (150, 0.0));
    cx.keys("tab");
    assert!(focused(&view, cx).is_some());
}

#[gpui::test]
fn a_place_given_early_is_taken_later_and_kept_when_the_count_changes(cx: &mut TestAppContext) {
    let (view, cx) = drawn(cx, 200);
    view.update(cx, |view, cx| {
        view.roll = Roll::default();
        view.roll.restore((50, 10.0));
        view.roll.lay(200, cx);
        cx.notify();
    });
    cx.redraw();
    view.update(cx, |view, cx| {
        view.roll.lay(120, cx);
        cx.notify();
    });
    cx.redraw();
    assert_eq!(view.read_with(cx, |view, _| view.roll.place()), (50, 10.0));
    view.update(cx, |view, cx| {
        view.roll.top();
        cx.notify();
    });
    cx.redraw();
    assert!(seen(cx).contains(&0));
}
