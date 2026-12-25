use std::{cell::RefCell, rc::Rc};

use gpui::{AppContext, Entity, TestAppContext, VisualTestContext};

use super::*;
use crate::testing::{Log, Seen, show};

fn shown(cx: &mut TestAppContext) -> (Entity<Toasts>, Log<ToastEvent>, &mut VisualTestContext) {
    let log = Log::default();
    let given = log.clone();
    let made: Rc<RefCell<Option<Entity<Toasts>>>> = Rc::default();
    let kept = Rc::clone(&made);
    let cx = show(cx, move |_, cx| {
        let toasts = kept
            .borrow_mut()
            .get_or_insert_with(|| {
                let toasts = cx.new(Toasts::new);
                let log = given.clone();
                cx.subscribe(&toasts, move |_, event: &ToastEvent, _| log.add(event.clone())).detach();
                toasts
            })
            .clone();
        div().size_full().relative().child(toasts)
    });
    let toasts = made.borrow().clone().expect("it was drawn");
    (toasts, log, cx)
}

fn push(toasts: &Entity<Toasts>, id: &'static str, cx: &mut VisualTestContext) {
    let toast = Toast::new(id, format!("删了 {id}")).undo().stay(Duration::from_secs(6));
    cx.update(|_, cx| toasts.update(cx, |toasts, cx| toasts.push(toast, cx)));
}

#[gpui::test]
fn it_goes_by_itself_and_says_so(cx: &mut TestAppContext) {
    let (toasts, log, cx) = shown(cx);
    push(&toasts, "a", cx);
    cx.need(Role::Status, "删了 a");
    cx.wait(5_900);
    assert!(log.take().is_empty());
    cx.wait(200);
    assert_eq!(log.take(), [ToastEvent::Gone("a".into())]);
    assert!(cx.node(Role::Status, "删了 a").is_none());
}

#[gpui::test]
fn undo_works_by_button_and_by_key(cx: &mut TestAppContext) {
    let (toasts, log, cx) = shown(cx);
    push(&toasts, "a", cx);
    cx.press(Role::Button, "撤销");
    assert_eq!(log.take(), [ToastEvent::Undo("a".into())]);
    push(&toasts, "b", cx);
    push(&toasts, "c", cx);
    cx.redraw();
    cx.keys("secondary-z");
    assert_eq!(log.take(), [ToastEvent::Undo("c".into())]);
    cx.wait(7_000);
    assert_eq!(log.take(), [ToastEvent::Gone("b".into())]);
}

#[gpui::test]
fn the_clock_stops_under_the_mouse(cx: &mut TestAppContext) {
    let (toasts, log, cx) = shown(cx);
    push(&toasts, "a", cx);
    cx.wait(3_000);
    cx.update(|_, cx| toasts.update(cx, |toasts, cx| toasts.rest(true, cx)));
    cx.wait(60_000);
    assert!(log.take().is_empty());
    cx.update(|_, cx| toasts.update(cx, |toasts, cx| toasts.rest(false, cx)));
    cx.wait(2_900);
    assert!(log.take().is_empty());
    cx.wait(200);
    assert_eq!(log.take(), [ToastEvent::Gone("a".into())]);
}

#[gpui::test]
fn three_show_and_the_rest_wait_in_line(cx: &mut TestAppContext) {
    let (toasts, _, cx) = shown(cx);
    for id in ["a", "b", "c", "d"] {
        push(&toasts, id, cx);
    }
    cx.need(Role::Status, "删了 c");
    assert!(cx.node(Role::Status, "删了 d").is_none());
    cx.wait(6_100);
    cx.need(Role::Status, "删了 d");
}
