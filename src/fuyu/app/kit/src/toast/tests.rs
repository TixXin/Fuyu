use std::{cell::{Cell, RefCell}, rc::Rc};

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

#[derive(Default)]
struct Under {
    pressed: Cell<usize>,
    passed: Cell<usize>,
}

fn over_a_button(cx: &mut TestAppContext) -> (Rc<Under>, &mut VisualTestContext) {
    let heard = Rc::<Under>::default();
    let kept = Rc::clone(&heard);
    let cx = show(cx, move |_, _| {
        let (presses, moves) = (Rc::clone(&kept), Rc::clone(&kept));
        let under = div().id("under").role(Role::Button).aria_label("under").focusable().size_full();
        under.on_click(move |_, _, _| presses.pressed.set(presses.pressed.get() + 1)).on_mouse_move(move |_, _, _| moves.passed.set(moves.passed.get() + 1))
    });
    (heard, cx)
}

#[gpui::test]
fn a_word_over_a_window_goes_by_itself_and_a_click_on_it_presses_nothing_below(cx: &mut TestAppContext) {
    let (under, cx) = over_a_button(cx);
    cx.press(Role::Button, "under");
    let focus = cx.update(|window, cx| window.focused(cx));
    assert!(focus.is_some());
    let window = cx.update(|window, _| window.window_handle());
    let once_more = || Toast::new("again", "once more").stay(Duration::from_millis(1_500));
    assert!(TestAppContext::update(cx, |cx| once_more().show_over(window, cx)));
    let at = cx.need(Role::Status, "once more").bounds().expect("it is drawn");
    assert_eq!(cx.drawn().iter().filter(|node| node.role() == Role::Button).count(), 1, "it cannot be closed");
    let scale = cx.update(|window, _| f64::from(window.scale_factor()));
    let middle = gpui::point(gpui::px(((at.x0 + at.x1) / 2.0 / scale) as f32), gpui::px(((at.y0 + at.y1) / 2.0 / scale) as f32));
    cx.simulate_click(middle, gpui::Modifiers::default());
    assert_eq!(under.pressed.get(), 1, "the click stays with the word");
    assert_eq!(cx.update(|window, cx| window.focused(cx)), focus);
    let passed = under.passed.get();
    cx.simulate_mouse_move(middle + gpui::point(gpui::px(2.0), gpui::px(0.0)), None, gpui::Modifiers::default());
    assert!(under.passed.get() > passed, "what is being dragged below goes on");
    cx.simulate_click(gpui::point(gpui::px(3.0), gpui::px(3.0)), gpui::Modifiers::default());
    assert_eq!(under.pressed.get(), 2, "only the word itself is in the way");
    cx.wait(1_400);
    cx.need(Role::Status, "once more");
    cx.wait(101);
    assert!(cx.node(Role::Status, "once more").is_none());
}

#[gpui::test]
fn a_window_too_small_for_a_word_says_so(cx: &mut TestAppContext) {
    let (_, cx) = over_a_button(cx);
    let window = cx.update(|window, _| window.window_handle());
    for (width, height) in [(120.0, 300.0), (300.0, 40.0)] {
        cx.simulate_resize(gpui::size(gpui::px(width), gpui::px(height)));
        assert!(!TestAppContext::update(cx, |cx| Toast::new("again", "once more").show_over(window, cx)));
        assert!(cx.node(Role::Status, "once more").is_none());
    }
}

#[gpui::test]
fn one_taken_away_under_the_mouse_leaves_the_clock_running(cx: &mut TestAppContext) {
    let (toasts, log, cx) = shown(cx);
    push(&toasts, "a", cx);
    cx.update(|_, cx| toasts.update(cx, |toasts, cx| toasts.rest(true, cx)));
    cx.update(|_, cx| toasts.update(cx, |toasts, cx| toasts.drop_toast(&"a".into(), cx)));
    push(&toasts, "b", cx);
    cx.wait(6_100);
    assert_eq!(log.take(), [ToastEvent::Gone("b".into())]);
}

#[gpui::test]
fn words_over_two_windows_stay_independent(cx: &mut TestAppContext) {
    cx.update(|cx| crate::install(Theme::new(&crate::Spec::default()), cx));
    let mut make = || {
        let handle = cx.add_window(|_, _| crate::testing::Shown::of(|_, _| div().size_full()));
        let mut view = VisualTestContext::from_window(handle.into(), cx);
        view.simulate_resize(gpui::size(gpui::px(360.0), gpui::px(400.0)));
        view.simulate_accessibility_activation();
        view.run_until_parked();
        handle.into()
    };
    let (first, second): (gpui::AnyWindowHandle, gpui::AnyWindowHandle) = (make(), make());
    assert!(cx.update(|cx| Toast::new("a", "first toast").stay(Duration::from_millis(1_500)).show_over(first, cx)));
    assert!(cx.update(|cx| Toast::new("b", "second toast").stay(Duration::from_millis(500)).show_over(second, cx)));
    VisualTestContext::from_window(first, cx).need(Role::Status, "first toast");
    VisualTestContext::from_window(second, cx).need(Role::Status, "second toast");
    VisualTestContext::from_window(second, cx).wait(600);
    assert!(VisualTestContext::from_window(second, cx).node(Role::Status, "second toast").is_none());
    VisualTestContext::from_window(first, cx).need(Role::Status, "first toast");
}
