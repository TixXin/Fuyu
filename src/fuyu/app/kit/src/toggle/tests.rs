use std::{cell::Cell, rc::Rc};

use gpui::TestAppContext;

use super::*;
use crate::testing::{Log, Seen, show};

#[gpui::test]
fn a_switch_turns_with_the_mouse_and_the_keyboard(cx: &mut TestAppContext) {
    let on = Rc::new(Cell::new(false));
    let given = Rc::clone(&on);
    let cx = show(cx, move |_, _| {
        let on = Rc::clone(&given);
        Toggle::new("sound", "提示音", on.get()).hint("响一声").on_change(move |value, window, _| {
            on.set(value);
            window.refresh();
        })
    });
    let node = cx.need(Role::Switch, "提示音");
    assert_eq!((node.toggled(), node.description()), (Some(Toggled::False), Some("响一声")));
    cx.press(Role::Switch, "提示音");
    assert!(on.get());
    assert_eq!(cx.need(Role::Switch, "提示音").toggled(), Some(Toggled::True));
    cx.keys("tab space");
    assert!(!on.get());
}

#[gpui::test]
fn a_switch_that_is_off_limits_does_not_turn(cx: &mut TestAppContext) {
    let log = Log::default();
    let given = log.clone();
    let cx = show(cx, move |_, _| {
        let log = given.clone();
        Toggle::new("sound", "提示音", false).bare().disabled(true).on_change(move |value, _, _| log.add(value))
    });
    cx.press(Role::Switch, "提示音");
    cx.keys("tab space");
    assert!(log.take().is_empty());
}

#[gpui::test]
fn a_blocked_one_says_so(cx: &mut TestAppContext) {
    let cx = show(cx, |_, _| Toggle::new("sound", "提示音", true).disabled(true));
    let node = cx.need(Role::Switch, "提示音");
    assert!(node.is_disabled());
    assert_eq!(node.toggled(), Some(Toggled::True));
}

#[gpui::test]
fn a_switch_takes_a_focus_handle_and_keeps_focus_while_disabled(cx: &mut TestAppContext) {
    let on = Rc::new(Cell::new(false));
    let blocked = Rc::new(Cell::new(false));
    let handle = cx.update(|cx| cx.focus_handle());
    let (given_on, given_blocked, given_handle) = (Rc::clone(&on), Rc::clone(&blocked), handle.clone());
    let (view, cx) = crate::testing::show_as(cx, &crate::Spec::default(), move |_, _| {
        let on = Rc::clone(&given_on);
        Toggle::new("sound", "提示音", on.get())
            .disabled(given_blocked.get())
            .focus(given_handle.clone())
            .on_change(move |value, window, _| {
                on.set(value);
                window.refresh();
            })
    });

    cx.update(|window, cx| window.focus(&handle, cx));
    cx.redraw();
    assert!(cx.update(|window, _| handle.is_focused(window)));
    cx.keys("space");
    assert!(on.get());

    blocked.set(true);
    cx.update(|_, cx| view.update(cx, |_, cx| cx.notify()));
    cx.redraw();
    assert!(cx.update(|window, _| handle.is_focused(window)));
    assert!(cx.need(Role::Switch, "提示音").is_disabled());
    cx.keys("space");
    assert!(on.get());

    blocked.set(false);
    cx.update(|_, cx| view.update(cx, |_, cx| cx.notify()));
    cx.redraw();
    assert!(cx.update(|window, _| handle.is_focused(window)));
    cx.keys("space");
    assert!(!on.get());
}
