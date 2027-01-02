use std::{
    cell::{Cell, RefCell},
    sync::{Mutex, atomic::{AtomicUsize, Ordering}},
};

use app_kit::{Spec, install};
use app_shell_core::taskbar::Part;
use gpui::{Entity, Hsla, IntoElement, TestAppContext, VisualTestContext, div};

use super::*;

const SCREEN: Rect = Rect::new(0, 0, 1920, 1080);

#[derive(Default)]
struct Heard {
    states: RefCell<Vec<State>>,
    placements: RefCell<Vec<Option<Rect>>>,
    looks: Cell<Option<Look>>,
    letters: Cell<Option<Hsla>>,
}

impl StripHost for Heard {
    fn content(&self, _: &mut Window, cx: &mut App) -> AnyElement {
        self.letters.set(Some(Theme::of(cx).colors.text));
        div().into_any_element()
    }

    fn told(&self, state: State, _: &mut App) {
        self.states.borrow_mut().push(state);
    }

    fn placed(&self, _: State, shown: Option<(AnyWindowHandle, Rect)>, _: &mut App) {
        self.placements.borrow_mut().push(shown.map(|(_, frame)| frame));
    }

    fn theme(&self, light: bool, _: &App) -> Rc<Theme> {
        let look = if light { Look::Light } else { Look::Dark };
        self.looks.set(Some(look));
        Rc::new(Theme::new(&Spec {
            look,
            ..Spec::default()
        }))
    }
}

struct Bench<'a> {
    strip: Entity<Strip>,
    heard: Rc<Heard>,
    bars: Arc<Mutex<Vec<Bar>>>,
    scans: Arc<AtomicUsize>,
    cx: &'a mut TestAppContext,
}

fn bar() -> Bar {
    Bar {
        id: 7,
        area: Rect::new(0, 1032, 1920, 48),
        screen: SCREEN,
        scale: 1.0,
        primary: true,
        covered: false,
        light: false,
        parts: Some(vec![Part::Tray(Rect::new(1700, 1032, 220, 48))]),
    }
}

fn spec(width: f64) -> StripSpec {
    StripSpec {
        name: "歌词".into(),
        width,
        target: Target::Primary,
    }
}

fn bench(first: Vec<Bar>, cx: &mut TestAppContext) -> Bench<'_> {
    let heard = Rc::new(Heard::default());
    let bars = Arc::new(Mutex::new(first));
    let scans = Arc::new(AtomicUsize::new(0));
    let count = Arc::clone(&scans);
    let (host, seen) = (Rc::clone(&heard), Arc::clone(&bars));
    let strip = cx.update(|cx| {
        install(Theme::new(&Spec::default()), cx);
        let eyes: Bars = Arc::new(move || {
            count.fetch_add(1, Ordering::Relaxed);
            seen.lock().unwrap().clone()
        });
        cx.new(|cx| Strip::seeing(eyes, spec(280.0), host, cx))
    });
    cx.run_until_parked();
    Bench {
        strip,
        heard,
        bars,
        scans,
        cx,
    }
}

impl Bench<'_> {
    fn change(&mut self, bars: Vec<Bar>) {
        *self.bars.lock().unwrap() = bars;
        self.wait(LOOK_AGAIN_MS);
    }

    fn wait(&mut self, ms: f64) {
        let time = Duration::from_secs_f64(ms / 1000.0);
        self.cx.executor().advance_clock(time);
        self.cx.run_until_parked();
    }

    fn windows(&mut self) -> usize {
        self.cx.windows().len()
    }

    fn at(&mut self) -> Option<Rect> {
        self.cx.read(|cx| self.strip.read(cx).seat.at)
    }

    fn draw(&mut self) {
        let window = self.cx.windows()[0];
        let mut there = VisualTestContext::from_window(window, self.cx);
        there.update(|window, _| window.refresh());
        there.run_until_parked();
    }
}

#[gpui::test]
fn a_strip_without_room_opens_no_window(cx: &mut TestAppContext) {
    let full = Bar {
        parts: Some(vec![Part::Obstacle(Rect::new(0, 1032, 1920, 48))]),
        ..bar()
    };
    let mut bench = bench(vec![full], cx);
    assert_eq!(bench.windows(), 0);
    assert_eq!(bench.heard.states.take(), [State::NoRoom]);
    bench.change(vec![bar()]);
    assert_eq!(bench.windows(), 1);
    assert_eq!(bench.heard.states.take(), [State::Shown]);
}

#[gpui::test]
fn the_window_goes_after_it_stayed_hidden_and_comes_back(cx: &mut TestAppContext) {
    let mut bench = bench(vec![bar()], cx);
    let covered = Bar {
        covered: true,
        ..bar()
    };
    bench.change(vec![covered.clone()]);
    assert_eq!(bench.windows(), 1);
    bench.change(vec![bar()]);
    bench.wait(LEAVES_AFTER_MS);
    assert_eq!(bench.windows(), 1);
    bench.change(vec![covered]);
    bench.wait(LEAVES_AFTER_MS);
    assert_eq!(bench.windows(), 0);
    bench.change(vec![bar()]);
    assert_eq!(bench.windows(), 1);
}

#[gpui::test]
fn a_restarted_explorer_gets_the_strip_back(cx: &mut TestAppContext) {
    let mut bench = bench(vec![bar()], cx);
    bench.change(Vec::new());
    bench.change(vec![Bar {
        id: 8,
        primary: false,
        screen: Rect::new(1920, 0, 1920, 1080),
        area: Rect::new(1920, 1032, 1920, 48),
        parts: Some(vec![]),
        ..bar()
    }]);
    assert_eq!(bench.at(), None);
    bench.change(vec![Bar { id: 9, ..bar() }]);
    assert_eq!(
        bench.heard.states.take(),
        [State::Shown, State::NoBar, State::Shown]
    );
    let sits = bench.cx.read(|cx| bench.strip.read(cx).seat.bar);
    assert_eq!(sits, Some(9));
}

#[gpui::test]
fn a_new_width_moves_it_at_once(cx: &mut TestAppContext) {
    let mut bench = bench(vec![bar()], cx);
    assert_eq!(bench.at(), Some(Rect::new(1412, 1032, 280, 48)));
    bench.cx.update(|cx| {
        bench
            .strip
            .update(cx, |strip, cx| strip.set_spec(spec(40.0), cx))
    });
    assert_eq!(bench.at(), Some(Rect::new(1652, 1032, 40, 48)));
}

#[gpui::test]
fn the_letters_follow_the_taskbar_not_the_island(cx: &mut TestAppContext) {
    let mut bench = bench(vec![bar()], cx);
    bench.draw();
    assert_eq!(bench.heard.looks.get(), Some(Look::Dark));
    let on_dark = bench.heard.letters.get();
    bench.change(vec![Bar {
        light: true,
        ..bar()
    }]);
    bench.draw();
    assert_eq!(bench.heard.looks.get(), Some(Look::Light));
    assert_ne!(bench.heard.letters.get(), on_dark);
}

#[gpui::test]
fn letting_it_go_closes_the_window_and_stops_looking(cx: &mut TestAppContext) {
    let Bench {
        strip, bars, cx, ..
    } = bench(vec![bar()], cx);
    cx.update(|_| drop(strip));
    cx.run_until_parked();
    cx.executor()
        .advance_clock(Duration::from_secs_f64(LOOK_AGAIN_MS / 1000.0));
    cx.run_until_parked();
    assert!(cx.windows().is_empty());
    assert_eq!(Arc::strong_count(&bars), 1);
}

#[gpui::test]
fn the_default_strip_keeps_contrast_and_custom_colours_when_the_bar_changes(cx: &mut TestAppContext) {
    struct DefaultHost;
    impl StripHost for DefaultHost {
        fn content(&self, _: &mut Window, _: &mut App) -> AnyElement {
            div().into_any_element()
        }
    }
    cx.update(|cx| {
        let spec = Spec {
            contrast: true,
            accent: Some(app_kit::image_annotate::INKS[3]),
            ..Spec::default()
        };
        install(Theme::new(&spec), cx);
        for look in [Look::Dark, Look::Light] {
            let want = Theme::new(&Spec { look, ..spec.clone() });
            let strip = DefaultHost.theme(look == Look::Light, cx);
            assert!(strip.contrast);
            assert_eq!(strip.colors, want.colors);
        }
    });
}

#[gpui::test]
fn hiding_and_restoring_reports_the_actual_window_once(cx: &mut TestAppContext) {
    let mut bench = bench(vec![bar()], cx);
    let first = bench.at().expect("a place on the taskbar");
    assert_eq!(bench.heard.placements.take(), [Some(first)]);
    for hidden in [true, false] {
        bench.cx.update(|cx| bench.strip.update(cx, |strip, cx| strip.hide(hidden, cx)));
        bench.cx.run_until_parked();
        assert_eq!(bench.heard.placements.take(), [(!hidden).then_some(first)]);
    }
    assert_eq!(bench.windows(), 1);
}

#[gpui::test]
fn manual_hide_stops_scanning_and_resume_waits_for_one_fresh_look(cx: &mut TestAppContext) {
    let mut bench = bench(vec![bar()], cx);
    let _ = bench.heard.placements.take();
    bench.cx.update(|cx| bench.strip.update(cx, |strip, cx| {
        strip.hide(true, cx);
        strip.hide(true, cx);
        strip.set_spec(spec(120.0), cx);
    }));
    bench.cx.run_until_parked();
    assert_eq!(bench.windows(), 0);
    assert_eq!(bench.heard.placements.take(), [None]);
    let count = bench.scans.load(Ordering::Relaxed);
    let top = Bar { id: 12, area: Rect::new(0, 0, 1920, 48), parts: Some(vec![]), ..bar() };
    bench.change(vec![top]);
    bench.wait(LEAVES_AFTER_MS);
    assert_eq!(bench.scans.load(Ordering::Relaxed), count);
    bench.cx.update(|cx| bench.strip.update(cx, |strip, cx| {
        strip.hide(false, cx);
        strip.hide(false, cx);
        assert_eq!(strip.state(), State::NoBar);
        assert!(!strip.unavailable());
    }));
    bench.cx.run_until_parked();
    assert_eq!(bench.heard.placements.take(), [Some(Rect::new(1792, 0, 120, 48))]);
    assert_eq!(bench.windows(), 1);
    bench.wait(LOOK_AGAIN_MS);
    assert_eq!(bench.scans.load(Ordering::Relaxed), count + 2);
}

#[gpui::test]
fn the_selected_screen_keeps_physical_position_and_reports_logical_size(cx: &mut TestAppContext) {
    let screen = Rect::new(-1920, -120, 1920, 1080);
    let second = Bar {
        id: 9,
        screen,
        area: Rect::new(-1920, -120, 1920, 72),
        primary: false,
        scale: 1.5,
        parts: Some(vec![]),
        ..bar()
    };
    let mut bench = bench(vec![bar(), second.clone()], cx);
    let _ = bench.heard.placements.take();
    bench.cx.update(|cx| bench.strip.update(cx, |strip, cx| {
        strip.set_spec(StripSpec { target: Target::Screen(screen), ..spec(100.0) }, cx);
    }));
    bench.cx.run_until_parked();
    assert_eq!(bench.at(), Some(Rect::new(-162, -120, 150, 72)));
    assert_eq!(bench.heard.placements.take(), [Some(Rect::new(-162, -120, 100, 48))]);
    bench.change(vec![bar(), Bar { covered: true, ..second.clone() }]);
    assert_eq!(bench.at(), None);
    bench.change(vec![bar(), Bar { area: Rect::new(-1920, 958, 1920, 72), ..second.clone() }]);
    assert_eq!(bench.at(), None);
    bench.change(vec![bar(), Bar { light: true, id: 17, scale: 2.0, ..second }]);
    assert_eq!(bench.at(), Some(Rect::new(-212, -120, 200, 72)));
    assert_eq!(bench.heard.placements.borrow().last(), Some(&Some(Rect::new(-212, -120, 100, 36))));
    assert!(!bench.cx.read(|cx| bench.strip.read(cx).dark()));
}

#[gpui::test]
fn the_screen_watch_only_lives_while_the_strip_is_wanted(cx: &mut TestAppContext) {
    use futures::{StreamExt, channel::mpsc};

    #[derive(Default)]
    struct Displays(RefCell<Vec<mpsc::UnboundedSender<Target>>>);

    impl StripHost for Displays {
        fn content(&self, _: &mut Window, _: &mut App) -> AnyElement {
            div().into_any_element()
        }

        fn follow_screen(&self, cx: &mut Context<Strip>) -> Option<Task<()>> {
            let (send, mut next) = mpsc::unbounded();
            self.0.borrow_mut().push(send);
            Some(cx.spawn(async move |strip, cx| {
                while let Some(target) = next.next().await {
                    drop(strip.update(cx, |strip, cx| strip.select_target(target, cx)));
                }
            }))
        }
    }

    let host = Rc::new(Displays::default());
    let screen = Rect::new(-1920, 0, 1920, 1080);
    let eyes: Bars = Arc::new(move || vec![bar(), Bar {
        id: 20, primary: false, screen, area: Rect::new(-1920, 1032, 1920, 48),
        parts: Some(vec![]), ..bar()
    }]);
    let strip = cx.update(|cx| {
        install(Theme::new(&Spec::default()), cx);
        cx.new(|cx| Strip::seeing(eyes, spec(130.0), host.clone(), cx))
    });
    cx.run_until_parked();
    assert!(cx.windows().is_empty());
    host.0.borrow()[0].unbounded_send(Target::Screen(screen)).unwrap();
    cx.run_until_parked();
    cx.update(|cx| strip.update(cx, |strip, cx| {
        strip.set_spec(StripSpec { name: "New".into(), ..spec(120.0) }, cx);
        assert_eq!(strip.seat.at, Some(Rect::new(-128, 1032, 120, 48)));
        strip.hide(true, cx);
        strip.refresh_screen(cx);
    }));
    cx.run_until_parked();
    assert!(host.0.borrow()[0].is_closed());
    assert_eq!(host.0.borrow().len(), 1);
    cx.update(|cx| strip.update(cx, |strip, cx| {
        strip.hide(false, cx);
        strip.hide(false, cx);
    }));
    cx.run_until_parked();
    assert!(cx.windows().is_empty());
    assert_eq!(host.0.borrow().len(), 2);
    host.0.borrow()[1].unbounded_send(Target::Primary).unwrap();
    cx.run_until_parked();
    assert_eq!(cx.read(|cx| strip.read(cx).seat.bar), Some(7));
    cx.update(|_| drop(strip));
    cx.run_until_parked();
    assert!(host.0.borrow()[1].is_closed());
    assert!(cx.windows().is_empty());
}

#[gpui::test]
fn all_screens_opens_a_window_per_display_and_hides_only_the_unplugged_one(cx: &mut TestAppContext) {
    let second_screen = Rect::new(1920, 0, 1920, 1080);
    let second = Bar {
        id: 11,
        primary: false,
        screen: second_screen,
        area: Rect::new(1920, 1032, 1920, 48),
        parts: Some(vec![]),
        ..bar()
    };
    let bars = Arc::new(Mutex::new(vec![bar(), second.clone()]));
    let seen = Arc::clone(&bars);
    let heard = Rc::new(Heard::default());
    let host = Rc::clone(&heard);
    let strip = cx.update(|cx| {
        install(Theme::new(&Spec::default()), cx);
        let eyes: Bars = Arc::new(move || seen.lock().unwrap().clone());
        cx.new(|cx| Strip::seeing(eyes, StripSpec { target: Target::All, ..spec(160.0) }, host, cx))
    });
    cx.run_until_parked();
    assert_eq!(cx.windows().len(), 2);
    assert_eq!(cx.read(|cx| strip.read(cx).windows().len()), 2);
    *bars.lock().unwrap() = vec![bar()];
    cx.executor().advance_clock(Duration::from_secs_f64(LOOK_AGAIN_MS / 1000.0));
    cx.run_until_parked();
    assert_eq!(cx.windows().len(), 1);
    assert_eq!(cx.read(|cx| strip.read(cx).windows().len()), 1);
    *bars.lock().unwrap() = vec![bar(), second];
    cx.executor().advance_clock(Duration::from_secs_f64(LOOK_AGAIN_MS / 1000.0));
    cx.run_until_parked();
    assert_eq!(cx.windows().len(), 2);
    cx.update(|_| drop(strip));
    cx.run_until_parked();
    assert!(cx.windows().is_empty());
}

#[gpui::test]
fn unplugging_a_named_screen_hides_the_strip_without_falling_back_to_primary(cx: &mut TestAppContext) {
    let second_screen = Rect::new(1920, 0, 1920, 1080);
    let second = Bar {
        id: 14,
        primary: false,
        screen: second_screen,
        area: Rect::new(1920, 1032, 1920, 48),
        parts: Some(vec![]),
        ..bar()
    };
    let mut bench = bench(vec![bar(), second], cx);
    bench.cx.update(|cx| {
        bench.strip.update(cx, |strip, cx| strip.select_target(Target::Screen(second_screen), cx))
    });
    bench.cx.run_until_parked();
    assert_eq!(bench.windows(), 1);
    assert_eq!(bench.cx.read(|cx| bench.strip.read(cx).seat.bar), Some(14));
    bench.cx.update(|cx| {
        bench.strip.update(cx, |strip, cx| strip.select_target(Target::Missing, cx))
    });
    bench.cx.run_until_parked();
    assert_eq!(bench.windows(), 0);
    assert_eq!(bench.cx.read(|cx| bench.strip.read(cx).state()), State::NoBar);
    let count = bench.scans.load(Ordering::Relaxed);
    bench.wait(LOOK_AGAIN_MS * 3.0);
    assert_eq!(bench.scans.load(Ordering::Relaxed), count);
    bench.cx.update(|cx| {
        bench.strip.update(cx, |strip, cx| strip.select_target(Target::Screen(second_screen), cx))
    });
    bench.cx.run_until_parked();
    assert_eq!(bench.windows(), 1);
    assert_eq!(bench.cx.read(|cx| bench.strip.read(cx).seat.bar), Some(14));
}

#[gpui::test]
fn two_strips_share_different_screens_and_contend_only_on_the_same_screen(cx: &mut TestAppContext) {
    use app_shell_core::taskbar::Slots;

    struct Shared {
        owner: &'static str,
        slots: Rc<RefCell<Slots>>,
    }

    impl StripHost for Shared {
        fn content(&self, _: &mut Window, _: &mut App) -> AnyElement {
            div().into_any_element()
        }

        fn claim(&self, screens: &[Rect]) -> Vec<Rect> {
            self.slots.borrow_mut().claim(self.owner, screens)
        }

        fn release_slots(&self) {
            self.slots.borrow_mut().release(self.owner);
        }
    }

    let second_screen = Rect::new(1920, 0, 1920, 1080);
    let second = Bar {
        id: 21,
        primary: false,
        screen: second_screen,
        area: Rect::new(1920, 1032, 1920, 48),
        parts: Some(vec![]),
        ..bar()
    };
    let bars = vec![bar(), second];
    let eyes: Bars = Arc::new(move || bars.clone());
    let slots = Rc::new(RefCell::new(Slots::default()));
    let make = |owner, target, cx: &mut App| {
        let host = Rc::new(Shared { owner, slots: Rc::clone(&slots) });
        let eyes = Arc::clone(&eyes);
        cx.new(|cx| Strip::seeing(eyes, StripSpec { target, ..spec(140.0) }, host, cx))
    };
    let (primary, all, rival) = cx.update(|cx| {
        install(Theme::new(&Spec::default()), cx);
        (
            make("a", Target::Primary, cx),
            make("b", Target::All, cx),
            make("c", Target::Primary, cx),
        )
    });
    cx.run_until_parked();
    assert_eq!(cx.read(|cx| primary.read(cx).windows().len()), 1);
    assert_eq!(cx.read(|cx| all.read(cx).windows().len()), 1);
    assert_eq!(cx.read(|cx| rival.read(cx).state()), State::NoRoom);
    assert_eq!(cx.windows().len(), 2);
    cx.update(|cx| {
        primary.update(cx, |strip, cx| strip.stop_now(cx));
        all.update(cx, |strip, cx| strip.resit(cx));
    });
    cx.run_until_parked();
    assert_eq!(cx.read(|cx| all.read(cx).windows().len()), 2);
    cx.update(|_| {
        drop(primary);
        drop(all);
        drop(rival);
    });
    cx.run_until_parked();
    assert!(cx.windows().is_empty());
    assert!(slots.borrow().owned_by("a").is_empty());
    assert!(slots.borrow().owned_by("b").is_empty());
}
