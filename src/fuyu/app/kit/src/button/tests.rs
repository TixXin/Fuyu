use gpui::{TestAppContext, px};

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

fn keyed(cx: &mut TestAppContext, buttons: fn() -> Vec<Button>) -> (Log<SharedString>, &mut gpui::VisualTestContext) {
    let log = Log::default();
    let given = log.clone();
    let input = std::cell::RefCell::new(None);
    let cx = show(cx, move |window, cx| {
        use gpui::AppContext;
        let spec = crate::input::InputSpec { name: "备注".into(), send: crate::input::SendWhen::Enter, ..Default::default() };
        let mut input = input.borrow_mut();
        let input = input.get_or_insert_with(|| cx.new(|cx| crate::input::Input::new(spec, window, cx)));
        div().child(input.clone()).children(buttons().into_iter().map(|button| {
            let (log, label) = (given.clone(), button.label.clone());
            button.on_press(move |_, _| log.add(label.clone()))
        }))
    });
    (log, cx)
}

#[gpui::test]
fn a_shortcut_presses_the_button_from_anywhere(cx: &mut TestAppContext) {
    let (log, cx) = keyed(cx, || vec![Button::new("send", "发送").shortcut("Ctrl+Enter"), Button::new("off", "停").shortcut("Ctrl+K").disabled(true), Button::new("next", "下一个").shortcut("J")]);
    cx.keys("secondary-enter j secondary-k");
    assert_eq!(log.take(), ["发送", "下一个"]);
    cx.press(Role::TextInput, "备注");
    cx.wait(300);
    cx.keys("j secondary-enter");
    assert_eq!(log.take(), ["发送"]);
}

#[gpui::test]
fn a_shortcut_asks_first_and_holding_it_down_is_no_answer(cx: &mut TestAppContext) {
    let (log, cx) = keyed(cx, || vec![Button::new("clear", "清空").shortcut("Ctrl+Delete").confirm("真的清空？")]);
    for _ in 0..5 {
        cx.simulate_keystrokes("secondary-delete");
        cx.wait(300);
    }
    assert!(log.take().is_empty());
    cx.need(Role::Button, "真的清空？");
    cx.keys("secondary-delete");
    assert!(log.take().is_empty());
    cx.keys("secondary-delete");
    assert_eq!(log.take(), ["清空"]);
}

#[gpui::test]
fn a_shortcut_waits_with_its_button_and_two_owners_cancel_out(cx: &mut TestAppContext) {
    let (log, cx) = keyed(cx, || vec![Button::new("late", "同意").shortcut("Ctrl+Y").delay(Duration::from_secs(1)), Button::new("a", "甲").shortcut("Ctrl+D"), Button::new("b", "乙").shortcut("Ctrl+D")]);
    cx.keys("secondary-y secondary-d");
    assert!(log.take().is_empty());
    cx.wait(1100);
    cx.keys("secondary-y");
    assert_eq!(log.take(), ["同意"]);
}

#[gpui::test]
fn a_button_that_is_gone_no_longer_hears_its_shortcut(cx: &mut TestAppContext) {
    let log = Log::default();
    let given = log.clone();
    let there = Rc::new(std::cell::Cell::new(true));
    let shown = Rc::clone(&there);
    let cx = show(cx, move |_, _| {
        let log = given.clone();
        div().children(shown.get().then(|| Button::new("save", "保存").shortcut("Ctrl+S").on_press(move |_, _| log.add(()))))
    });
    cx.keys("secondary-s");
    assert_eq!(log.take().len(), 1);
    there.set(false);
    cx.redraw();
    cx.wait(300);
    cx.keys("secondary-s");
    assert!(log.take().is_empty());
}

#[gpui::test]
fn the_name_of_a_button_does_not_cover_what_it_opened(cx: &mut TestAppContext) {
    let cx = show(cx, |_, _| Button::icon_only("more", "ellipsis", "更多").on_press(|_, _| {}));
    let there = gpui::point(px(10.0), px(10.0));
    let named = |cx: &mut gpui::VisualTestContext| {
        cx.wait(700);
        cx.redraw();
        cx.debug_bounds("tip").is_some()
    };
    cx.simulate_mouse_move(there, None, gpui::Modifiers::default());
    assert!(named(cx), "resting on it says what it is");
    cx.simulate_click(there, gpui::Modifiers::default());
    cx.simulate_mouse_move(there + gpui::point(px(1.0), px(0.0)), None, gpui::Modifiers::default());
    assert!(!named(cx), "not after a press");
    cx.simulate_mouse_move(gpui::point(px(200.0), px(200.0)), None, gpui::Modifiers::default());
    cx.simulate_mouse_move(there, None, gpui::Modifiers::default());
    assert!(named(cx), "again when the pointer comes back to the same spot");
}

#[gpui::test]
fn pressing_in_one_window_does_not_silence_the_tip_in_another(cx: &mut TestAppContext) {
    cx.update(|cx| crate::install(Theme::new(&crate::Spec::default()), cx));
    let mut make = || {
        let handle = cx.add_window(|_, _| crate::testing::Shown::of(|_, _| Button::icon_only("more", "ellipsis", "更多").on_press(|_, _| {})));
        let mut view = gpui::VisualTestContext::from_window(handle.into(), cx);
        view.simulate_resize(gpui::size(px(360.0), px(400.0)));
        view.simulate_accessibility_activation();
        view.run_until_parked();
        handle.into()
    };
    let (first, second): (gpui::AnyWindowHandle, gpui::AnyWindowHandle) = (make(), make());
    let there = gpui::point(px(10.0), px(10.0));
    gpui::VisualTestContext::from_window(first, cx).simulate_click(there, gpui::Modifiers::default());
    let mut other = gpui::VisualTestContext::from_window(second, cx);
    other.simulate_mouse_move(there, None, gpui::Modifiers::default());
    other.wait(700);
    other.redraw();
    assert!(other.debug_bounds("tip").is_some());
}

#[gpui::test]
fn the_pointer_does_not_cover_the_name_of_a_button(cx: &mut TestAppContext) {
    let cx = show(cx, |_, _| Button::icon_only("more", "ellipsis", "更多").on_press(|_, _| {}));
    let there = gpui::point(px(10.0), px(10.0));
    cx.simulate_mouse_move(there, None, gpui::Modifiers::default());
    cx.wait(700);
    cx.redraw();
    let tip = cx.debug_bounds("tip").expect("resting on it says what it is");
    assert!(tip.top() - there.y >= px(20.0), "the words start below the pointer: {tip:?}");
    assert!(tip.left() >= px(0.0), "and stay in the window: {tip:?}");
}

#[gpui::test]
fn the_name_of_a_button_hangs_to_the_left_of_the_pointer(cx: &mut TestAppContext) {
    let cx = show(cx, |_, _| gpui::div().pl(px(200.0)).child(Button::icon_only("more", "ellipsis", "更多").on_press(|_, _| {})));
    let there = gpui::point(px(212.0), px(10.0));
    cx.simulate_mouse_move(there, None, gpui::Modifiers::default());
    cx.wait(700);
    cx.redraw();
    let tip = cx.debug_bounds("tip").expect("resting on it says what it is");
    assert!((tip.right() - there.x).abs() <= px(1.0), "the words end at the pointer: {tip:?}");
    assert!(tip.top() - there.y >= px(20.0), "and start below it: {tip:?}");
}

struct Outer;

impl gpui::Render for Outer {
    fn render(&mut self, _: &mut Window, cx: &mut gpui::Context<Self>) -> impl IntoElement {
        let spec = div().child(Button::new("wrap", "换行").shortcut("Tab").on_press({
            let log = cx.global::<Heard>().0.clone();
            move |_, _| log.add(())
        }));
        div().size_full().on_key_down(|_, _, _| {}).child(crate::stage(Theme::of(cx), spec))
    }
}

struct Heard(Log<()>);

impl gpui::Global for Heard {}

#[gpui::test]
fn a_bound_shortcut_still_reaches_its_button_when_the_window_listens_outside_the_stage(cx: &mut TestAppContext) {
    let log = Log::default();
    let given = log.clone();
    cx.update(|cx| {
        crate::install(Theme::new(&crate::Spec::default()), cx);
        cx.set_global(Heard(given));
    });
    let (_, cx) = cx.add_window_view(|_, _| Outer);
    cx.run_until_parked();
    cx.simulate_keystrokes("tab");
    assert_eq!(log.take().len(), 1);
}

#[gpui::test]
fn a_button_that_cannot_be_pressed_does_not_press_the_card_around_it(cx: &mut TestAppContext) {
    let log = Log::default();
    let given = log.clone();
    let cx = show(cx, move |_, _| {
        let (card, off, busy) = (given.clone(), given.clone(), given.clone());
        let waiting = given.clone();
        div().child(
            crate::stack::Stack::new("card")
                .name("卡片")
                .on_press(move |_, _| card.add(1))
                .children(vec![
                    Button::new("off", "停").disabled(true).on_press(move |_, _| off.add(2)).into_any_element(),
                    Button::new("busy", "忙").busy(true).on_press(move |_, _| busy.add(3)).into_any_element(),
                    Button::new("wait", "等").delay(std::time::Duration::from_secs(60)).on_press(move |_, _| waiting.add(4)).into_any_element(),
                ]),
        )
    });
    for name in ["停", "忙", "等"] {
        cx.press(Role::Button, name);
        cx.wait(300);
    }
    assert!(log.take().is_empty());
}
