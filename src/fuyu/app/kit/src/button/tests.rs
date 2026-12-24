use gpui::TestAppContext;

use super::*;
use crate::testing::{Log, Seen, show};

#[gpui::test]
fn a_press_is_reported_once_even_when_the_finger_shakes(cx: &mut TestAppContext) {
    let log = Log::default();
    let given = log.clone();
    let cx = show(cx, move |_, _| {
        let log = given.clone();
        div().child(Button::new("save", "保存").on_press(move |_, _| log.add(())))
    });
    cx.press(Role::Button, "保存");
    cx.press(Role::Button, "保存");
    assert_eq!(log.take().len(), 1);
    cx.wait(300);
    cx.press(Role::Button, "保存");
    assert_eq!(log.take().len(), 1);
}

#[gpui::test]
fn the_keyboard_reaches_a_button_and_presses_it(cx: &mut TestAppContext) {
    let log = Log::default();
    let given = log.clone();
    let cx = show(cx, move |_, _| {
        let (one, two) = (given.clone(), given.clone());
        div().child(Button::new("one", "一").on_press(move |_, _| one.add(1))).child(Button::new("off", "停").disabled(true)).child(Button::new("two", "二").on_press(move |_, _| two.add(2)))
    });
    cx.keys("tab enter tab space");
    assert_eq!(log.take(), [1, 2]);
    cx.keys("shift-tab");
    cx.wait(300);
    cx.keys("enter");
    assert_eq!(log.take(), [1]);
}

#[gpui::test]
fn a_button_that_asks_needs_a_second_press_and_forgets(cx: &mut TestAppContext) {
    let log = Log::default();
    let given = log.clone();
    let cx = show(cx, move |_, _| {
        let log = given.clone();
        div().child(Button::new("drop", "删除").confirm("真的删除？").on_press(move |_, _| log.add(())))
    });
    cx.press(Role::Button, "删除");
    assert!(log.take().is_empty());
    cx.wait(300);
    cx.press(Role::Button, "真的删除？");
    assert_eq!(log.take().len(), 1);
    cx.need(Role::Button, "删除");

    cx.wait(300);
    cx.press(Role::Button, "删除");
    cx.wait(4100);
    cx.need(Role::Button, "删除");
    assert!(log.take().is_empty());

    cx.press(Role::Button, "删除");
    cx.keys("escape");
    cx.need(Role::Button, "删除");
}

#[gpui::test]
fn a_busy_or_early_button_does_nothing(cx: &mut TestAppContext) {
    let log = Log::default();
    let given = log.clone();
    let cx = show(cx, move |_, _| {
        let (busy, early) = (given.clone(), given.clone());
        div()
            .child(Button::new("busy", "发送").busy(true).on_press(move |_, _| busy.add("busy")))
            .child(Button::new("early", "允许").delay(Duration::from_millis(500)).on_press(move |_, _| early.add("early")))
    });
    cx.press(Role::Button, "发送");
    cx.press(Role::Button, "允许");
    assert!(log.take().is_empty());
    assert_eq!(cx.need(Role::Button, "发送").description(), Some("正在处理"));
    assert!(cx.need(Role::Button, "允许").is_disabled());
    cx.wait(600);
    cx.press(Role::Button, "允许");
    assert_eq!(log.take(), ["early"]);
}

#[gpui::test]
fn a_button_with_only_an_icon_still_has_a_name(cx: &mut TestAppContext) {
    let cx = show(cx, |_, _| div().child(Button::icon_only("more", "ellipsis", "更多")));
    cx.need(Role::Button, "更多");
}
