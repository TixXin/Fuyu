use gpui::TestAppContext;

use super::*;
use crate::{assets::has_icon, testing::{Log, Seen, show}};

#[test]
fn every_kind_has_a_picture() {
    assert!(EmptyKind::ALL.iter().all(|kind| has_icon(kind.picture())));
}

#[gpui::test]
fn a_failure_is_said_out_loud_and_can_be_tried_again(cx: &mut TestAppContext) {
    let log = Log::default();
    let given = log.clone();
    let cx = show(cx, move |_, _| {
        let log = given.clone();
        Empty::new("empty", EmptyKind::Failed, "没连上").hint("看看网络").action(Button::new("again", "重试").on_press(move |_, _| log.add(())))
    });
    assert_eq!(cx.need(Role::Alert, "没连上").description(), Some("看看网络"));
    cx.press(Role::Button, "重试");
    assert_eq!(log.take().len(), 1);
}

#[gpui::test]
fn waiting_has_words_even_when_none_are_given(cx: &mut TestAppContext) {
    let cx = show(cx, |_, _| div().child(Empty::new("one", EmptyKind::Loading, "")).child(Empty::new("two", EmptyKind::Loading, "").rows(3)));
    assert_eq!(cx.nodes().iter().filter(|node| node.role() == Role::Status && node.label() == Some("加载中")).count(), 2);
}

#[gpui::test]
fn loading_skeleton_stands_still_in_a_still_preview(cx: &mut TestAppContext) {
    let draws = std::rc::Rc::new(std::cell::Cell::new(0_usize));
    let count = std::rc::Rc::clone(&draws);
    let cx = show(cx, move |_, cx| {
        count.set(count.get() + 1);
        crate::theme::scope(Theme::of(cx), Empty::new("bones", EmptyKind::Loading, "").rows(3)).still()
    });
    cx.redraw();
    let settled = draws.get();
    cx.wait(500);
    assert_eq!(draws.get(), settled);
}
