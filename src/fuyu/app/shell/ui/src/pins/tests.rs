use std::{
    cell::{Cell, RefCell},
    rc::Rc,
    sync::{Arc, Mutex},
    time::Duration,
};

use app_kit::{Spec, Theme, image_annotate::Picture, install};
use app_shell_native::{Moment, Pixels, Point, Screen};
use fuyu_system_capture::pin_window::MenuEntry;
use gpui::{
    Entity, Modifiers, MouseButton, ScrollDelta, ScrollEvent, Subscription, TestAppContext,
    VisualTestContext, point, px,
};

use super::{Eyes, Pin, PinChange, PinDeed, PinSource, PinSpec, open_pin};

#[derive(Default)]
struct Drawn {
    asked: Mutex<Vec<(u32, u32)>>,
}

impl PinSource for Drawn {
    fn decode(&self, width: u32, height: u32) -> Option<Picture> {
        self.asked.lock().ok()?.push((width, height));
        Picture::new(
            width,
            height,
            vec![200; width as usize * height as usize * 4],
        )
    }
}

struct Bench<'a> {
    pin: Entity<Pin>,
    source: Arc<Drawn>,
    cursor: Rc<Cell<Point>>,
    screens: Rc<RefCell<Vec<Screen>>>,
    deeds: Rc<RefCell<Vec<PinDeed>>>,
    cx: &'a mut VisualTestContext,
    _heard: Subscription,
}

fn screen(width: i32, height: i32) -> Screen {
    let area = Pixels::new(0, 0, width, height);
    Screen {
        id: "one".to_owned(),
        area,
        work: area,
        scale: 2.0,
        primary: true,
        notch: None,
    }
}

fn entry(id: &str, keys: &str) -> MenuEntry {
    MenuEntry::new().with_id(id.to_owned()).with_label(id.to_owned()).with_keys(vec![keys.to_owned()])
}

fn spec(source: Arc<Drawn>) -> PinSpec {
    PinSpec {
        source,
        natural: (400, 300),
        name: "shot.png".into(),
        at: Some(Point { x: 100, y: 100 }),
        zoom: 1.0,
        opacity: 1.0,
        folded: false,
        focus: true,
        hidden: false,
        menu: vec![
            entry("copy", "Ctrl+C"),
            entry("close", "Escape"),
            entry("text", "T").with_disabled(true),
        ],
    }
}

fn open<'a>(change: impl FnOnce(&mut PinSpec), cx: &'a mut TestAppContext) -> Bench<'a> {
    let source = Arc::new(Drawn::default());
    let cursor = Rc::new(Cell::new(Point { x: 200, y: 200 }));
    let screens = Rc::new(RefCell::new(vec![screen(1920, 1080)]));
    let (at, seen) = (Rc::clone(&cursor), Rc::clone(&screens));
    let eyes = Eyes {
        cursor: Rc::new(move || Some(at.get())),
        screens: Rc::new(move || seen.borrow().clone()),
        points: false,
    };
    let mut spec = spec(Arc::clone(&source));
    change(&mut spec);
    let made = Rc::new(RefCell::new(None));
    let slot = Rc::clone(&made);
    cx.update(|cx| {
        install(Theme::new(&Spec::default()), cx);
        let opening = open_pin(spec, eyes, cx);
        cx.spawn(async move |_| *slot.borrow_mut() = Some(opening.await))
            .detach();
    });
    cx.run_until_parked();
    let window = made.borrow_mut().take().expect("opened").expect("a window");
    let deeds = Rc::<RefCell<Vec<PinDeed>>>::default();
    let heard = Rc::clone(&deeds);
    let (pin, subscription) = cx.update(|cx| {
        let pin = window.entity(cx).expect("the view");
        let subscription = cx.subscribe(&pin, move |_, deed: &PinDeed, _| {
            heard.borrow_mut().push(deed.clone())
        });
        (pin, subscription)
    });
    let cx = VisualTestContext::from_window(window.into(), cx).into_mut();
    cx.update(|window, _| window.refresh());
    cx.run_until_parked();
    Bench {
        pin,
        source,
        cursor,
        screens,
        deeds,
        cx,
        _heard: subscription,
    }
}

impl Bench<'_> {
    fn read<T>(&mut self, look: impl FnOnce(&Pin) -> T) -> T {
        self.cx.update(|_, cx| look(self.pin.read(cx)))
    }

    fn does<T>(
        &mut self,
        work: impl FnOnce(&mut Pin, &mut gpui::Window, &mut gpui::Context<Pin>) -> T,
    ) -> T {
        let pin = self.pin.clone();
        let made = self
            .cx
            .update(|window, cx| pin.update(cx, |pin, cx| work(pin, window, cx)));
        self.cx.run_until_parked();
        made
    }

    fn settle(&mut self) {
        self.cx.executor().advance_clock(Duration::from_secs(1));
        self.cx.run_until_parked();
    }

    fn inside(&self) -> gpui::Point<gpui::Pixels> {
        point(px(30.0), px(30.0))
    }

    fn press(&mut self) {
        let here = self.inside();
        self.cx
            .simulate_mouse_down(here, MouseButton::Left, Modifiers::default());
        self.cx
            .simulate_mouse_up(here, MouseButton::Left, Modifiers::default());
        self.cx.run_until_parked();
    }

    fn turn(&mut self, lines: f32, modifiers: Modifiers) {
        let position = self.inside();
        self.cx.simulate_event(ScrollEvent {
            position,
            delta: ScrollDelta::Lines(point(0.0, lines)),
            modifiers,
            ..ScrollEvent::default()
        });
        self.cx.run_until_parked();
    }

    fn keys(&mut self, keys: &str) {
        self.cx.update(|window, _| window.refresh());
        self.cx.run_until_parked();
        self.cx.simulate_keystrokes(keys);
        self.cx.run_until_parked();
    }

    fn told(&self) -> Vec<PinDeed> {
        self.deeds.take()
    }
}

#[gpui::test]
fn it_opens_where_it_is_told_with_a_margin_and_decodes_only_what_is_shown(cx: &mut TestAppContext) {
    let mut bench = open(|spec| spec.zoom = 0.5, cx);
    assert_eq!(bench.read(Pin::shown), Pixels::new(100, 100, 200, 150));
    assert_eq!(bench.read(Pin::frame), Pixels::new(80, 80, 240, 190));
    assert_eq!(*bench.source.asked.lock().unwrap(), [(200, 150)]);
    assert_eq!(bench.read(Pin::drawn), Some((200, 150)));
    assert_eq!(bench.told(), []);
}

#[gpui::test]
fn without_a_place_it_appears_by_the_pointer_and_an_unreachable_place_is_brought_back(
    cx: &mut TestAppContext,
) {
    let mut bench = open(|spec| spec.at = None, cx);
    assert_eq!(bench.read(Pin::shown), Pixels::new(200, 200, 400, 300));
    let mut bench = open(|spec| spec.at = Some(Point { x: 5000, y: 5000 }), cx);
    assert_eq!(bench.read(Pin::shown), Pixels::new(1520, 780, 400, 300));
}

#[gpui::test]
fn dragging_moves_it_and_it_says_where_once_the_hand_stops(cx: &mut TestAppContext) {
    let mut bench = open(|_| {}, cx);
    let here = bench.inside();
    bench
        .cx
        .simulate_mouse_down(here, MouseButton::Left, Modifiers::default());
    bench.cursor.set(Point { x: 260, y: 230 });
    bench
        .cx
        .simulate_mouse_move(here, MouseButton::Left, Modifiers::default());
    bench.cx.run_until_parked();
    assert_eq!(bench.read(Pin::shown), Pixels::new(160, 130, 400, 300));
    assert_eq!(bench.told(), []);
    bench
        .cx
        .simulate_mouse_up(here, MouseButton::Left, Modifiers::default());
    bench.settle();
    let state = bench.read(Pin::state);
    assert_eq!((state.at, state.scale), (Point { x: 160, y: 130 }, 2.0));
    assert_eq!(bench.told(), [PinDeed::Changed(state)]);
}

#[gpui::test]
fn the_wheel_zooms_about_the_pointer_and_with_ctrl_fades(cx: &mut TestAppContext) {
    let mut bench = open(|_| {}, cx);
    bench.turn(3.0, Modifiers::default());
    let state = bench.read(Pin::state);
    assert!((state.zoom - 1.1).abs() < 1e-6, "{}", state.zoom);
    assert_eq!(bench.read(Pin::shown), Pixels::new(90, 90, 440, 330));
    bench.turn(-3.0, Modifiers::control());
    bench.turn(-3.0, Modifiers::control());
    assert_eq!(bench.read(Pin::state).opacity, 0.8);
    bench.settle();
    let state = bench.read(Pin::state);
    assert_eq!(bench.told(), [PinDeed::Changed(state)]);
    bench.turn(-3.0, Modifiers::default());
    assert_eq!(bench.read(Pin::state).zoom, 1.0);
}

#[gpui::test]
fn a_double_click_folds_it_to_a_square_where_the_wheel_does_nothing(cx: &mut TestAppContext) {
    let mut bench = open(|_| {}, cx);
    bench.press();
    bench.press();
    assert_eq!(bench.read(Pin::shown), Pixels::new(100, 100, 112, 112));
    assert_eq!(bench.read(Pin::drawn), Some((150, 112)));
    bench.turn(3.0, Modifiers::default());
    assert_eq!(bench.read(Pin::state).zoom, 1.0);
    bench.cx.executor().advance_clock(Duration::from_secs(1));
    bench.press();
    assert!(bench.read(Pin::state).folded);
    bench.press();
    assert!(!bench.read(Pin::state).folded);
    assert_eq!(bench.read(Pin::shown), Pixels::new(100, 100, 400, 300));
}

#[gpui::test]
fn entry_keys_choose_and_greyed_ones_do_not(cx: &mut TestAppContext) {
    let mut bench = open(|_| {}, cx);
    bench.keys("ctrl-c t c escape");
    let chosen = if cfg!(target_os = "macos") {
        vec![PinDeed::Chosen("close".into())]
    } else {
        vec![
            PinDeed::Chosen("copy".into()),
            PinDeed::Chosen("close".into()),
        ]
    };
    assert_eq!(bench.told(), chosen);
}

#[cfg(target_os = "macos")]
#[gpui::test]
fn command_w_closes_it_but_not_while_it_is_marked_up(cx: &mut TestAppContext) {
    let mut bench = open(|_| {}, cx);
    bench.keys("cmd-w");
    assert_eq!(bench.told(), [PinDeed::Closed]);
    assert!(bench.does(Pin::annotate));
    bench.keys("cmd-w");
    assert!(bench.read(Pin::annotating));
    assert!(!bench.told().contains(&PinDeed::Closed));
}

#[gpui::test]
fn the_right_button_opens_the_menu_in_a_window_grown_to_hold_it(cx: &mut TestAppContext) {
    let mut bench = open(|_| {}, cx);
    let here = bench.inside();
    let small = bench.read(Pin::frame);
    bench
        .cx
        .simulate_mouse_down(here, MouseButton::Right, Modifiers::default());
    bench.cx.run_until_parked();
    let grown = bench.read(Pin::frame);
    assert_eq!(
        grown,
        Pixels {
            left: small.left,
            top: small.top,
            right: 800,
            bottom: 800
        }
    );
    bench.keys("escape");
    assert_eq!(bench.told(), []);
    assert_eq!(bench.read(Pin::frame), small);
    bench
        .cx
        .simulate_mouse_down(here, MouseButton::Right, Modifiers::default());
    bench.cx.run_until_parked();
    bench.keys("t");
    assert_eq!(bench.told(), []);
    let chord = if cfg!(target_os = "macos") {
        "cmd-c"
    } else {
        "ctrl-c"
    };
    bench.keys(chord);
    assert_eq!(bench.told(), [PinDeed::Chosen("copy".into())]);
    assert_eq!(bench.read(Pin::frame), small);
}

#[gpui::test]
fn marking_up_keeps_the_marks_on_enter_and_drops_them_on_escape(cx: &mut TestAppContext) {
    let mut bench = open(|spec| spec.at = Some(Point { x: 0, y: 0 }), cx);
    let small = bench.read(Pin::frame);
    assert!(bench.does(Pin::annotate));
    assert!(bench.read(Pin::annotating));
    assert!(bench.read(Pin::frame).width() > small.width());
    bench.turn(3.0, Modifiers::default());
    bench.keys("enter");
    assert!(!bench.read(Pin::annotating));
    assert_eq!(bench.read(Pin::frame), small);
    assert_eq!(bench.told(), []);
    bench.does(Pin::annotate);
    bench.keys("r");
    let (from, to) = (point(px(40.0), px(40.0)), point(px(120.0), px(90.0)));
    bench
        .cx
        .simulate_mouse_down(from, MouseButton::Left, Modifiers::default());
    bench
        .cx
        .simulate_mouse_move(to, MouseButton::Left, Modifiers::default());
    bench
        .cx
        .simulate_mouse_up(to, MouseButton::Left, Modifiers::default());
    bench.keys("enter");
    let told = bench.told();
    let [PinDeed::Annotated(made)] = told.as_slice() else {
        panic!("{told:?}")
    };
    assert_eq!((made.width(), made.height()), (400, 300));
    bench.does(Pin::annotate);
    bench.keys("escape");
    assert!(!bench.read(Pin::annotating));
    assert_eq!(bench.told(), []);
}

#[gpui::test]
fn an_update_keeps_the_centre_and_passing_clicks_through_stops_keys(cx: &mut TestAppContext) {
    let mut bench = open(|_| {}, cx);
    bench.does(|pin, window, cx| {
        pin.set(
            PinChange {
                zoom: Some(2.0),
                opacity: Some(0.5),
                ..PinChange::default()
            },
            window,
            cx,
        )
    });
    assert_eq!(bench.read(Pin::shown), Pixels::new(-100, -50, 800, 600));
    assert_eq!(bench.read(Pin::drawn), Some((400, 300)));
    bench.does(|pin, window, cx| {
        pin.set(
            PinChange {
                click_through: Some(true),
                ..PinChange::default()
            },
            window,
            cx,
        )
    });
    bench.keys("escape");
    bench.turn(3.0, Modifiers::default());
    assert_eq!(bench.read(Pin::state).zoom, 2.0);
    bench.settle();
    assert_eq!(bench.told(), []);
}

#[gpui::test]
fn hidden_it_holds_no_picture_and_a_new_one_takes_its_place(cx: &mut TestAppContext) {
    let mut bench = open(|_| {}, cx);
    bench.does(|pin, window, cx| pin.hide(true, window, cx));
    assert_eq!(bench.read(Pin::drawn), None);
    bench.does(|pin, window, cx| pin.hide(false, window, cx));
    assert_eq!(bench.read(Pin::drawn), Some((400, 300)));
    let next = Arc::new(Drawn::default());
    bench.does(move |pin, window, cx| pin.swap(next, (200, 100), window, cx));
    assert_eq!(bench.read(Pin::shown), Pixels::new(200, 200, 200, 100));
    assert_eq!(bench.read(Pin::drawn), Some((200, 100)));
}

#[gpui::test]
fn a_screen_taken_away_brings_it_back_and_it_says_so(cx: &mut TestAppContext) {
    let mut bench = open(|spec| spec.at = Some(Point { x: 1500, y: 700 }), cx);
    *bench.screens.borrow_mut() = vec![screen(1280, 720)];
    bench.does(|pin, window, cx| pin.hear(Moment::ScreensChanged, window, cx));
    bench.settle();
    let state = bench.read(Pin::state);
    assert_eq!(state.at, Point { x: 880, y: 420 });
    assert_eq!(bench.told(), [PinDeed::Changed(state)]);
}

#[gpui::test]
fn on_a_screen_of_another_scale_the_margin_follows_and_the_picture_keeps_its_pixels(
    cx: &mut TestAppContext,
) {
    let mut bench = open(|_| {}, cx);
    bench.does(|pin, window, cx| pin.hear(Moment::Rescaled(1.0), window, cx));
    bench.settle();
    assert_eq!(bench.read(Pin::shown), Pixels::new(100, 100, 400, 300));
    assert_eq!(bench.read(Pin::frame), Pixels::new(90, 90, 420, 320));
    assert_eq!(bench.read(Pin::state).scale, 1.0);
    assert_eq!(bench.told(), []);
}

#[gpui::test]
fn whatever_is_asked_it_is_never_fainter_than_a_fifth_nor_bigger_than_four_fifths_of_the_screen(
    cx: &mut TestAppContext,
) {
    let mut bench = open(
        |spec| {
            spec.zoom = 8.0;
            spec.opacity = 0.0;
        },
        cx,
    );
    let state = bench.read(Pin::state);
    assert_eq!((state.opacity, state.zoom), (0.2, 2.88));
    assert_eq!(bench.read(Pin::shown), Pixels::new(100, 100, 1152, 864));
    bench.turn(3.0, Modifiers::default());
    assert_eq!(bench.read(Pin::state).zoom, 2.88);
    bench.does(|pin, window, cx| {
        pin.set(
            PinChange {
                zoom: Some(8.0),
                opacity: Some(0.1),
                ..PinChange::default()
            },
            window,
            cx,
        )
    });
    let state = bench.read(Pin::state);
    assert_eq!((state.opacity, state.zoom), (0.2, 2.88));
    let next = Arc::new(Drawn::default());
    bench.does(move |pin, window, cx| pin.swap(next, (4000, 1000), window, cx));
    let shown = bench.read(Pin::shown);
    assert_eq!((shown.width(), shown.height()), (1536, 384));
}

#[gpui::test]
fn a_smaller_screen_makes_it_smaller_and_a_bigger_one_gives_the_zoom_back(cx: &mut TestAppContext) {
    let mut bench = open(|spec| spec.zoom = 2.0, cx);
    assert_eq!(bench.read(Pin::shown), Pixels::new(100, 100, 800, 600));
    *bench.screens.borrow_mut() = vec![screen(800, 600)];
    bench.does(|pin, window, cx| pin.hear(Moment::ScreensChanged, window, cx));
    bench.settle();
    let state = bench.read(Pin::state);
    assert_eq!((state.zoom, state.at), (1.6, Point { x: 180, y: 160 }));
    assert_eq!(bench.told(), [PinDeed::Changed(state)]);
    *bench.screens.borrow_mut() = vec![screen(1920, 1080)];
    bench.does(|pin, window, cx| pin.hear(Moment::ScreensChanged, window, cx));
    bench.settle();
    let state = bench.read(Pin::state);
    assert_eq!((state.zoom, state.at), (2.0, Point { x: 100, y: 100 }));
}

#[gpui::test]
fn dragged_onto_a_smaller_screen_it_fits_there(cx: &mut TestAppContext) {
    let mut bench = open(|spec| spec.zoom = 2.0, cx);
    let small = Screen {
        area: Pixels::new(1920, 0, 800, 600),
        work: Pixels::new(1920, 0, 800, 600),
        id: "two".to_owned(),
        primary: false,
        ..screen(800, 600)
    };
    bench.screens.borrow_mut().push(small);
    let here = bench.inside();
    bench
        .cx
        .simulate_mouse_down(here, MouseButton::Left, Modifiers::default());
    bench.cursor.set(Point { x: 2100, y: 200 });
    bench
        .cx
        .simulate_mouse_move(here, MouseButton::Left, Modifiers::default());
    bench.cx.run_until_parked();
    assert_eq!(bench.read(Pin::shown).width(), 800);
    bench
        .cx
        .simulate_mouse_up(here, MouseButton::Left, Modifiers::default());
    bench.settle();
    let shown = bench.read(Pin::shown);
    assert_eq!((shown.width(), shown.height()), (640, 480));
    assert_eq!(bench.read(Pin::state).zoom, 1.6);
}

#[gpui::test]
fn the_menu_names_the_keys_that_choose_an_entry(cx: &mut TestAppContext) {
    let bench = open(|_| {}, cx);
    bench.cx.simulate_accessibility_activation();
    let here = bench.inside();
    bench
        .cx
        .simulate_mouse_down(here, MouseButton::Right, Modifiers::default());
    bench.cx.update(|window, _| window.refresh());
    bench.cx.run_until_parked();
    let drawn = bench.cx.update(|window, _| {
        let tree = window.last_a11y_tree_update().expect("a tree");
        let copy = tree.nodes.iter().find(|(_, node)| node.label() == Some("copy"));
        copy.and_then(|(_, node)| node.keyboard_shortcut().map(str::to_owned))
    });
    let wanted = if cfg!(target_os = "macos") { "⌘C" } else { "Ctrl+C" };
    assert_eq!(drawn.as_deref(), Some(wanted));
}

#[gpui::test]
fn screen_changes_reframe_open_bar_or_menu_and_unfolding_with_zoom_stays_centred(
    cx: &mut TestAppContext,
) {
    let mut bench = open(|spec| spec.at = Some(Point { x: 2100, y: 200 }), cx);
    let side = Screen {
        id: "two".to_owned(),
        area: Pixels::new(1920, 0, 1920, 1080),
        work: Pixels::new(1920, 0, 1920, 1080),
        primary: false,
        ..screen(1920, 1080)
    };
    bench.screens.borrow_mut().push(side.clone());
    bench.does(|pin, window, cx| {
        pin.origin = Point { x: 2100, y: 200 };
        pin.annotate(window, cx);
    });
    assert!(bench.read(Pin::annotating));
    assert!(bench.read(Pin::frame).left >= 1920);
    bench.screens.borrow_mut().pop();
    bench.does(|pin, window, cx| pin.hear(Moment::ScreensChanged, window, cx));
    let on_main = bench.read(Pin::frame);
    assert!(on_main.left < 1920 && on_main.right <= 1940, "{on_main:?}");
    bench.screens.borrow_mut()[0] = screen(1200, 900);
    bench.cx.executor().advance_clock(Duration::from_secs(1));
    bench.cx.run_until_parked();
    let settled = bench.read(Pin::frame);
    assert!(settled.right <= 1220, "{settled:?}");

    bench.screens.borrow_mut()[0] = screen(1920, 1080);
    bench.does(|pin, window, cx| pin.leave(window, cx));
    bench.screens.borrow_mut().push(side);
    bench.does(|pin, window, cx| {
        pin.origin = Point { x: 2100, y: 200 };
        pin.apply(window, cx);
    });
    bench.cursor.set(Point { x: 2200, y: 250 });
    let here = bench.inside();
    bench.cx.simulate_mouse_down(here, MouseButton::Right, Modifiers::default());
    bench.cx.run_until_parked();
    assert!(bench.read(Pin::frame).right > 1920);
    bench.screens.borrow_mut().pop();
    bench.does(|pin, window, cx| pin.hear(Moment::ScreensChanged, window, cx));
    let after_menu = bench.read(Pin::frame);
    assert!(after_menu.right <= 1940, "{after_menu:?}");

    bench.cursor.set(Point { x: 1850, y: 250 });
    let edge_spot = bench.inside();
    bench.cx.simulate_mouse_down(edge_spot, MouseButton::Right, Modifiers::default());
    bench.cx.run_until_parked();
    let with_menu = bench.read(Pin::frame);
    bench.does(|pin, window, cx| {
        pin.set(
            PinChange {
                folded: Some(true),
                ..PinChange::default()
            },
            window,
            cx,
        );
    });
    assert!(bench.read(Pin::frame).width() < with_menu.width());

    let mut folded = open(
        |spec| {
            spec.at = Some(Point { x: 600, y: 400 });
            spec.folded = true;
        },
        cx,
    );
    folded.does(|pin, window, cx| {
        pin.set(
            PinChange {
                zoom: Some(2.0),
                folded: Some(false),
                ..PinChange::default()
            },
            window,
            cx,
        )
    });
    assert_eq!(folded.read(Pin::shown), Pixels::new(256, 156, 800, 600));
}
