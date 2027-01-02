use std::{cell::RefCell, rc::Rc};

use app_kit::{Spec, Theme, install, screen_pick::{LongAct, LongPhase, LongShown}};
use app_shell_core::place::Rect;
use gpui::TestAppContext;

use crate::{Longs, covers::bar_place};

const SCREEN: Rect = Rect { left: 0, top: 0, width: 1920, height: 1080 };

#[test]
fn the_bar_goes_beside_the_area_and_inside_it_only_when_nothing_else_fits() {
    let beside = |area| bar_place(area, SCREEN, (240, 400), 12, 8);
    assert_eq!(beside(Rect::new(100, 200, 600, 500)), (712, 200), "to the right");
    assert_eq!(beside(Rect::new(1300, 200, 600, 500)), (1048, 200), "to the left when the right is full");
    assert_eq!(beside(Rect::new(0, 0, 1920, 1080)), (1668, 8), "inside, at the right edge");
    assert_eq!(beside(Rect::new(100, 900, 600, 170)).1, 672, "it stays on the screen");
}

#[gpui::test]
fn a_long_screenshot_has_two_windows_passes_on_what_is_pressed_and_takes_them_away(cx: &mut TestAppContext) {
    let told: Rc<RefCell<Vec<LongAct>>> = Rc::default();
    let heard = Rc::clone(&told);
    let (longs, _subscription) = cx.update(|cx| {
        install(Theme::new(&Spec::default()), cx);
        let longs = Longs::open(Rect::new(100, 100, 400, 300), cx);
        let subscription = cx.subscribe(&longs, move |_, act: &LongAct, _| heard.borrow_mut().push(*act));
        (longs, subscription)
    });
    cx.run_until_parked();
    assert_eq!(cx.update(|cx| longs.read(cx).windows()), 2);
    cx.update(|cx| {
        longs.update(cx, |longs, cx| longs.show(LongShown { phase: LongPhase::Scrolling, length: 900, frames: 3, ..LongShown::default() }, cx));
        let bar = longs.read(cx).bar().clone();
        assert_eq!(bar.read(cx).shown().length, 900);
        bar.update(cx, |_, cx| cx.emit(LongAct::Copy));
    });
    cx.run_until_parked();
    assert_eq!(told.borrow().as_slice(), [LongAct::Copy]);
    cx.update(|cx| longs.update(cx, |longs, cx| longs.close(cx)));
    cx.run_until_parked();
    assert_eq!(cx.update(|cx| (longs.read(cx).windows(), cx.windows().len())), (0, 0));
}

#[gpui::test]
fn closing_before_windows_open_keeps_no_window_and_marks_session_over(cx: &mut TestAppContext) {
    let longs = cx.update(|cx| {
        install(Theme::new(&Spec::default()), cx);
        let longs = Longs::open(Rect::new(100, 100, 400, 300), cx);
        longs.update(cx, Longs::close);
        longs
    });
    cx.run_until_parked();
    assert_eq!(cx.update(|cx| (longs.read(cx).windows(), cx.windows().len())), (0, 0));
}
