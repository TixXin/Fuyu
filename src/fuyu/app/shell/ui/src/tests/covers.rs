use std::{cell::RefCell, rc::Rc};

use app_kit::{
    Spec, Theme,
    image_annotate::Picture,
    install,
    screen_pick::{PickEvent, PickScreen, PickSpec},
};
use app_shell_core::place::Rect;
use app_shell_native::Moment;
use gpui::{
    Bounds, Entity, Modifiers, Subscription, TestAppContext, VisualTestContext, point, px, size,
};

use crate::{CoverScreen, Covers, CoversEvent, covers::same_place};

const WHOLE: Rect = Rect {
    left: 0,
    top: 0,
    width: 1920,
    height: 1080,
};

struct Bench<'a> {
    covers: Entity<Covers>,
    told: Rc<RefCell<Vec<&'static str>>>,
    cx: &'a mut TestAppContext,
    _heard: Subscription,
}

fn word(event: &CoversEvent) -> &'static str {
    match event {
        CoversEvent::Picked(PickEvent::Done(_)) => "done",
        CoversEvent::Picked(PickEvent::Cancelled) => "cancelled",
        CoversEvent::Picked(_) => "other",
        CoversEvent::NeedsEscape(true) => "needs escape",
        CoversEvent::NeedsEscape(false) => "has the keyboard",
        CoversEvent::Closed => "closed",
    }
}

fn open(area: Rect, cx: &mut TestAppContext) -> Bench<'_> {
    let bench = opening(area, cx);
    bench.cx.run_until_parked();
    bench
}

fn opening(area: Rect, cx: &mut TestAppContext) -> Bench<'_> {
    let told = Rc::<RefCell<Vec<&'static str>>>::default();
    let heard = Rc::clone(&told);
    let (covers, subscription) = cx.update(|cx| {
        install(Theme::new(&Spec::default()), cx);
        let picture = Picture::new(192, 108, vec![90; 192 * 108 * 4]).expect("a picture");
        let shot = PickScreen {
            id: 7,
            picture,
            scale: 1.0,
            windows: Vec::new(),
            chosen: None,
            under_pointer: true,
        };
        let covers = Covers::open(PickSpec::default(), vec![CoverScreen { area, shot }], cx);
        let subscription = cx.subscribe(&covers, move |_, event: &CoversEvent, _| {
            heard.borrow_mut().push(word(event));
        });
        (covers, subscription)
    });
    Bench {
        covers,
        told,
        cx,
        _heard: subscription,
    }
}

impl Bench<'_> {
    fn ask<T>(&mut self, work: impl FnOnce(&mut Covers, &mut gpui::Context<Covers>) -> T) -> T {
        let made = self.cx.update(|cx| self.covers.update(cx, work));
        self.cx.run_until_parked();
        made
    }

    fn told(&self) -> Vec<&'static str> {
        self.told.take()
    }

    fn there(&mut self, work: impl FnOnce(&mut VisualTestContext)) {
        let window = self.cx.windows().first().copied().expect("no cover");
        work(&mut VisualTestContext::from_window(window, self.cx));
        self.cx.run_until_parked();
    }

    fn drag(&mut self) {
        self.there(|cx| {
            let (from, to) = (point(px(200.0), px(200.0)), point(px(900.0), px(700.0)));
            cx.simulate_mouse_move(from, None, Modifiers::default());
            cx.simulate_mouse_down(from, gpui::MouseButton::Left, Modifiers::default());
            cx.simulate_mouse_move(to, gpui::MouseButton::Left, Modifiers::default());
            cx.simulate_mouse_up(to, gpui::MouseButton::Left, Modifiers::default());
        });
    }

    fn key(&mut self, key: &str) {
        self.there(|cx| cx.simulate_keystrokes(key));
    }
}

#[gpui::test]
fn the_cover_under_the_pointer_gets_the_keyboard_and_escape_takes_everything_away(
    cx: &mut TestAppContext,
) {
    let mut bench = open(WHOLE, cx);
    assert_eq!(bench.cx.windows().len(), 1);
    assert_eq!(bench.told(), ["needs escape", "has the keyboard"]);
    bench.key("escape");
    assert_eq!(bench.told(), ["cancelled", "closed"]);
    assert!(bench.cx.windows().is_empty());
    assert!(!bench.ask(|covers, _| covers.is_open()));
}

#[gpui::test]
fn what_was_picked_stays_until_it_is_delivered(cx: &mut TestAppContext) {
    let mut bench = open(WHOLE, cx);
    bench.told();
    bench.drag();
    bench.key("enter");
    assert_eq!(bench.told(), ["done"]);
    assert_eq!(bench.cx.windows().len(), 1);
    bench.ask(|covers, cx| covers.go_on("the disk is full", cx));
    bench.key("enter");
    assert_eq!(bench.told(), ["done"]);
    bench.ask(|covers, cx| covers.close(cx).detach());
    assert_eq!(bench.told(), ["closed"]);
    assert!(bench.cx.windows().is_empty());
}

#[gpui::test]
fn escape_works_from_outside_when_another_window_has_the_keyboard(cx: &mut TestAppContext) {
    let mut bench = open(WHOLE, cx);
    bench.told();
    bench.ask(|covers, cx| covers.hear(7, Moment::Deactivated, cx));
    assert_eq!(bench.told(), ["needs escape"]);
    bench.ask(|covers, cx| covers.escape(false, cx));
    assert_eq!(bench.told(), ["cancelled", "has the keyboard", "closed"]);
    assert!(bench.cx.windows().is_empty());
}

#[gpui::test]
fn a_screen_that_is_gone_ends_the_pick_instead_of_leaving_it_open(cx: &mut TestAppContext) {
    let elsewhere = Rect {
        left: 5000,
        ..WHOLE
    };
    let mut bench = open(elsewhere, cx);
    assert_eq!(bench.told(), ["cancelled", "closed"]);
    assert!(!bench.ask(|covers, _| covers.is_open()));
}

#[test]
fn a_screen_is_recognised_whatever_its_scale() {
    let at = |x: f64, y: f64, width: f64, height: f64| Bounds {
        origin: point(x, y),
        size: size(width, height),
    };
    let beside = Rect::new(-2560, 180, 2560, 1440);
    assert!(same_place(WHOLE, at(0.0, 0.0, 1536.0, 864.0)));
    assert!(same_place(beside, at(-1706.67, 120.0, 1706.67, 960.0)));
    assert!(!same_place(beside, at(0.0, 0.0, 1706.67, 960.0)));
    assert!(!same_place(WHOLE, at(0.0, 0.0, 0.0, 0.0)));
}

#[gpui::test]
fn a_cover_that_opens_while_the_pick_ends_does_not_stay_on_the_screen(cx: &mut TestAppContext) {
    for forgotten in [false, true] {
        let bench = opening(WHOLE, cx);
        while bench.cx.windows().is_empty() {
            assert!(bench.cx.executor().tick(), "no cover was opened");
        }
        let Bench { covers, cx, .. } = bench;
        cx.update(|cx| {
            if !forgotten {
                covers.update(cx, |covers, cx| covers.close(cx).detach());
            }
            drop(covers);
        });
        cx.run_until_parked();
        assert!(cx.windows().is_empty(), "forgotten: {forgotten}");
    }
}

#[gpui::test]
fn the_latest_controls_arriving_before_the_cover_are_used(cx: &mut TestAppContext) {
    use app_kit::{image_annotate::Cut, screen_pick::PickWindow};
    let mut bench = opening(WHOLE, cx);
    let picked = Rc::new(RefCell::new(None));
    let told = Rc::clone(&picked);
    let _heard = bench.cx.update(|cx| cx.subscribe(&bench.covers, move |_, event: &CoversEvent, _| {
        if let CoversEvent::Picked(PickEvent::Done(done)) = event {
            *told.borrow_mut() = Some(done.area);
        }
    }));
    let latest = Cut { x: 0, y: 0, width: 120, height: 80 };
    bench.ask(|covers, cx| {
        let bounds = Cut { width: 192, height: 108, ..Cut::default() };
        for (id, part) in [(7, bounds), (7, latest), (8, bounds)] {
            covers.set_windows(id, vec![PickWindow { id, bounds, parts: vec![part] }], cx);
        }
    });
    bench.there(|cx| cx.simulate_click(point(px(200.0), px(200.0)), Modifiers::default()));
    bench.key("enter");
    assert_eq!(*picked.borrow(), Some(latest));
}

#[gpui::test]
fn clicking_the_second_screen_transfers_keyboard_without_needing_global_escape(
    cx: &mut TestAppContext,
) {
    let told = Rc::<RefCell<Vec<&'static str>>>::default();
    let heard = Rc::clone(&told);
    let (covers, _subscription) = cx.update(|cx| {
        install(Theme::new(&Spec::default()), cx);
        let screen = |id, under_pointer| CoverScreen {
            area: WHOLE,
            shot: PickScreen {
                id,
                picture: Picture::new(192, 108, vec![90; 192 * 108 * 4]).expect("a picture"),
                scale: 1.0,
                windows: Vec::new(),
                chosen: None,
                under_pointer,
            },
        };
        let covers = Covers::open(PickSpec::default(), vec![screen(7, true), screen(8, false)], cx);
        let subscription = cx.subscribe(&covers, move |_, event: &CoversEvent, _| {
            heard.borrow_mut().push(word(event));
        });
        (covers, subscription)
    });
    cx.run_until_parked();
    assert_eq!(cx.windows().len(), 2);
    assert_eq!(told.take(), ["needs escape", "has the keyboard"]);

    let second = cx.windows()[1];
    let mut there = VisualTestContext::from_window(second, cx);
    there.simulate_click(point(px(200.0), px(200.0)), Modifiers::default());
    there.run_until_parked();
    assert!(told.take().is_empty());
    assert!(there.update(|_, cx| !covers.read(cx).needs_escape()));
    there.simulate_keystrokes("escape");
    there.run_until_parked();
    assert_eq!(told.take(), ["cancelled", "closed"]);
    assert!(cx.windows().is_empty());
    assert!(!cx.read(|cx| covers.read(cx).is_open()));
}
