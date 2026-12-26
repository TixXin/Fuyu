use std::{
    cell::{Cell, RefCell},
    sync::Mutex,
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
        screen: None,
    }
}

fn bench(first: Vec<Bar>, cx: &mut TestAppContext) -> Bench<'_> {
    let heard = Rc::new(Heard::default());
    let bars = Arc::new(Mutex::new(first));
    let (host, seen) = (Rc::clone(&heard), Arc::clone(&bars));
    let strip = cx.update(|cx| {
        install(Theme::new(&Spec::default()), cx);
        let eyes: Bars = Arc::new(move || seen.lock().unwrap().clone());
        cx.new(|cx| Strip::seeing(eyes, spec(280.0), host, cx))
    });
    cx.run_until_parked();
    Bench {
        strip,
        heard,
        bars,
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
            pulse: Some(app_kit::image_annotate::INKS[5]),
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
