use std::{
    cell::{Cell, RefCell},
    sync::Mutex,
};

use app_kit::{Lang, Spec, Theme, icon::IconSource, install};
use app_shell_core::desktop::{
    ground::Home,
    resize::{Grip, Side},
};
use app_shell_native::{Point, Row, Screen};
use gpui::{
    AnyElement, AppContext, Entity, IntoElement, Modifiers, MouseButton, TestAppContext,
    VisualTestContext, Window, div, point, px,
};

use super::{hand::Act, *};
use crate::host::Standing;

#[derive(Default)]
struct Heard {
    deeds: RefCell<Vec<DesktopDeed>>,
    drawn: RefCell<Vec<Piece>>,
}

impl DesktopHost for Heard {
    fn widget(&self, piece: &Piece, _: &mut Window, _: &mut App) -> AnyElement {
        self.drawn.borrow_mut().push(piece.clone());
        div().into_any_element()
    }

    fn told(&self, deed: DesktopDeed, _: &mut App) {
        self.deeds.borrow_mut().push(deed);
    }
}

struct Bench<'a> {
    desktop: Entity<Desktop>,
    heard: Rc<Heard>,
    desks: Arc<Mutex<Vec<Desk>>>,
    cursor: Rc<Cell<Point>>,
    menus: Rc<RefCell<Vec<Row>>>,
    cx: &'a mut TestAppContext,
}

fn desk(id: &str, area: Pixels, scale: f32, primary: bool) -> Desk {
    Desk {
        screen: Screen {
            id: id.to_owned(),
            area,
            work: area,
            scale,
            primary,
            notch: None,
        },
        seen: Seen::Open,
    }
}

fn two() -> Vec<Desk> {
    vec![
        desk("main", Pixels::new(0, 0, 1920, 1080), 1.5, true),
        desk("side", Pixels::new(1920, 0, 1920, 1080), 1.0, false),
    ]
}

fn kind(widget: &str, standing: Standing) -> WidgetKind {
    WidgetKind {
        plugin: "@a/daily".into(),
        widget: widget.to_owned().into(),
        title: "天气".into(),
        maker: "日常".into(),
        icon: IconSource::Name("house".into()),
        sizes: Vec::new(),
        standing,
        settings: true,
    }
}

fn bench(cx: &mut TestAppContext) -> Bench<'_> {
    let heard = Rc::new(Heard::default());
    let desks = Arc::new(Mutex::new(two()));
    let cursor = Rc::new(Cell::new(Point { x: 0, y: 0 }));
    let menus: Rc<RefCell<Vec<Row>>> = Rc::default();
    let (seen, at, asked) = (Arc::clone(&desks), Rc::clone(&cursor), Rc::clone(&menus));
    let eyes = Eyes {
        cursor: Rc::new(move || Some(at.get())),
        desks: Arc::new(move || seen.lock().unwrap().clone()),
        menu: Rc::new(move |rows, _, _| *asked.borrow_mut() = rows),
        points: false,
    };
    let host = Rc::clone(&heard);
    let desktop = cx.update(|cx| {
        install(Theme::new(&Spec::default()), cx);
        cx.new(|cx| Desktop::new(host, eyes, cx))
    });
    let mut bench = Bench {
        desktop,
        heard,
        desks,
        cursor,
        menus,
        cx,
    };
    bench.does(|desktop, cx| desktop.set_kinds(vec![kind("sun", Standing::Ready)], cx));
    bench
}

fn on() -> DesktopSettings {
    DesktopSettings {
        on: true,
        locked: false,
    }
}

fn frame(left: f64, top: f64) -> Frame {
    Frame::new(left, top, 320.0, 176.0)
}

fn cards(frames: &[(&str, Frame)]) -> Cards {
    let mut cards = Cards::default();
    for (screen, frame) in frames {
        let home = Home {
            id: (*screen).to_owned(),
            key: String::new(),
        };
        cards.add("@a/daily", "sun", home, *frame);
    }
    cards
}

impl Bench<'_> {
    fn does(&mut self, work: impl FnOnce(&mut Desktop, &mut Context<Desktop>)) {
        self.cx.update(|cx| self.desktop.update(cx, work));
        self.cx.run_until_parked();
    }

    fn put(&mut self, frames: &[(&str, Frame)]) {
        self.does(|desktop, cx| desktop.set(on(), cards(frames), cx));
        self.heard.deeds.take();
    }

    fn change(&mut self, desks: Vec<Desk>) {
        *self.desks.lock().unwrap() = desks;
        self.cx.executor().advance_clock(LOOK_AGAIN);
        self.cx.run_until_parked();
    }

    fn windows(&mut self) -> usize {
        self.cx.windows().len()
    }

    fn at(&mut self, card: &str) -> Option<Pixels> {
        self.cx.read(|cx| self.desktop.read(cx).seats.get(card)?.at)
    }

    fn stored(&mut self, card: &str) -> (String, Frame) {
        self.cx.read(|cx| {
            let card = self.desktop.read(cx).cards.get(card).unwrap();
            (card.home.id.clone(), card.frame)
        })
    }

    fn showing(&mut self) -> usize {
        self.cx.read(|cx| self.desktop.read(cx).showing.len())
    }

    fn drag(&mut self, card: &str, act: Act, from: (i32, i32), to: (i32, i32)) {
        self.cursor.set(Point {
            x: from.0,
            y: from.1,
        });
        self.does(|desktop, cx| desktop.grab(card, act, cx));
        self.cursor.set(Point { x: to.0, y: to.1 });
        self.does(Desktop::carry);
    }
}

#[gpui::test]
fn nothing_opens_until_the_desktop_is_on_and_has_cards(cx: &mut TestAppContext) {
    let mut bench = bench(cx);
    bench.does(|desktop, cx| desktop.set(on(), Cards::default(), cx));
    assert_eq!(bench.windows(), 0);
    assert!(bench.cx.read(|cx| bench.desktop.read(cx).looking.is_none()));
    let some = cards(&[("main", frame(16.0, 16.0)), ("side", frame(16.0, 16.0))]);
    let kept = some.clone();
    bench.does(|desktop, cx| desktop.set(on(), some, cx));
    assert_eq!((bench.windows(), bench.showing()), (2, 2));
    assert_eq!(bench.at("1"), Some(Pixels::new(24, 24, 480, 264)));
    assert_eq!(bench.at("2"), Some(Pixels::new(1936, 16, 320, 176)));
    bench.does(|desktop, cx| desktop.set(DesktopSettings::default(), kept, cx));
    assert_eq!((bench.windows(), bench.showing()), (0, 0));
    assert!(bench.cx.read(|cx| bench.desktop.read(cx).looking.is_none()));
}

#[gpui::test]
fn a_full_screen_hides_its_cards_and_a_covered_one_rests_them(cx: &mut TestAppContext) {
    let mut bench = bench(cx);
    bench.put(&[("main", frame(16.0, 16.0)), ("side", frame(16.0, 16.0))]);
    let mut desks = two();
    desks[0].seen = Seen::Fullscreen;
    desks[1].seen = Seen::Covered;
    bench.change(desks);
    assert_eq!(bench.at("1"), None);
    assert!(bench.at("2").is_some());
    assert_eq!(bench.showing(), 0);
    bench.change(two());
    assert!(bench.at("1").is_some());
    assert_eq!(bench.showing(), 2);
}

#[gpui::test]
fn a_card_follows_the_pointer_to_the_other_screen_and_lands_on_its_grid(cx: &mut TestAppContext) {
    let mut bench = bench(cx);
    bench.put(&[("main", frame(16.0, 16.0))]);
    bench.drag("1", Act::Move, (54, 54), (57, 54));
    assert_eq!(bench.at("1"), Some(Pixels::new(24, 24, 480, 264)));
    bench.drag("1", Act::Move, (54, 54), (2520, 420));
    assert_eq!(bench.at("1"), Some(Pixels::new(2500, 400, 320, 176)));
    assert_eq!(bench.stored("1").0, "main");
    bench.does(Desktop::drop_it);
    assert_eq!(bench.stored("1"), ("side".to_owned(), frame(576.0, 400.0)));
    assert_eq!(bench.at("1"), Some(Pixels::new(2496, 400, 320, 176)));
    assert!(matches!(
        bench.heard.deeds.take().last(),
        Some(DesktopDeed::Changed(_))
    ));
}

#[gpui::test]
fn a_locked_or_unmoved_card_changes_nothing(cx: &mut TestAppContext) {
    let mut bench = bench(cx);
    bench.put(&[("main", frame(16.0, 16.0))]);
    bench.drag("1", Act::Move, (54, 54), (54, 54));
    bench.does(Desktop::drop_it);
    assert!(bench.heard.deeds.take().is_empty());
    bench.does(|desktop, cx| assert!(desktop.picked("desktop|1|lock", cx)));
    bench.drag("1", Act::Move, (54, 54), (900, 700));
    bench.does(Desktop::drop_it);
    assert_eq!(bench.stored("1").1, frame(16.0, 16.0));
}

#[gpui::test]
fn pulling_an_edge_gives_the_plugin_another_room(cx: &mut TestAppContext) {
    let mut bench = bench(cx);
    bench.put(&[("side", frame(16.0, 16.0))]);
    let grip = Grip {
        across: None,
        down: Some(Side::End),
    };
    bench.drag("1", Act::Resize(grip), (2000, 192), (2000, 290));
    bench.does(Desktop::drop_it);
    assert_eq!(bench.stored("1").1, Frame::new(16.0, 16.0, 320.0, 272.0));
    let deeds = bench.heard.deeds.take();
    let shown = deeds.iter().rev().find_map(|deed| match deed {
        DesktopDeed::Showing(pieces) => Some(pieces[0].widget_size),
        _ => None,
    });
    assert_eq!(shown, Some(WidgetSize::L));
}

fn ids(rows: &[Row]) -> Vec<String> {
    let id = |row: &Row| match row {
        Row::Command { id, .. } => vec![id.clone()],
        Row::More { rows, .. } => ids(rows),
        Row::Line => Vec::new(),
    };
    rows.iter().flat_map(id).collect()
}

#[gpui::test]
fn the_menu_changes_the_size_adds_locks_and_removes(cx: &mut TestAppContext) {
    let mut bench = bench(cx);
    bench.put(&[("main", frame(16.0, 16.0))]);
    let mut rows = Vec::new();
    bench.does(|desktop, _| rows = ids(&desktop.rows("1", Lang::Zh)));
    assert_eq!(
        rows,
        [
            "desktop|1|size|s",
            "desktop|1|size|m",
            "desktop|1|size|l",
            "desktop|1|size|w",
            "desktop|1|add|@a/daily|sun",
            "desktop|1|lock",
            "desktop|1|settings",
            "desktop|1|remove",
        ]
    );
    bench.does(|desktop, cx| assert!(desktop.picked("desktop|1|size|w", cx)));
    assert_eq!(bench.stored("1").1, Frame::new(16.0, 16.0, 480.0, 160.0));
    bench.does(|desktop, cx| assert!(desktop.picked("desktop|1|add|@a/daily|sun", cx)));
    assert_eq!((bench.windows(), bench.stored("2").0.as_str()), (2, "main"));
    bench.does(|desktop, cx| assert!(desktop.picked("desktop|1|remove", cx)));
    assert_eq!(bench.windows(), 1);
    bench.does(|desktop, cx| {
        assert!(!desktop.picked("quit", cx) && !desktop.picked("desktop|2|fly", cx));
    });
}

#[gpui::test]
fn the_mouse_reaches_the_card(cx: &mut TestAppContext) {
    let mut bench = bench(cx);
    bench.put(&[("side", frame(16.0, 16.0))]);
    let window = bench.cx.windows()[0];
    let mut there = VisualTestContext::from_window(window, bench.cx);
    there.run_until_parked();
    let piece = bench.heard.drawn.borrow()[0].clone();
    assert!((piece.room.width * piece.scale - 296.0).abs() < 0.01);
    let at = point(px(100.0), px(80.0));
    there.simulate_mouse_down(at, MouseButton::Right, Modifiers::default());
    assert!(!bench.menus.borrow().is_empty());
    bench.cursor.set(Point { x: 2036, y: 96 });
    there.simulate_mouse_down(at, MouseButton::Left, Modifiers::default());
    bench.cursor.set(Point { x: 2100, y: 160 });
    there.simulate_mouse_move(at, MouseButton::Left, Modifiers::default());
    there.simulate_mouse_up(at, MouseButton::Left, Modifiers::default());
    there.run_until_parked();
    assert_eq!(bench.stored("1").1, frame(80.0, 80.0));
}

#[gpui::test]
fn a_card_without_its_plugin_stays_and_says_so(cx: &mut TestAppContext) {
    let mut bench = bench(cx);
    bench.put(&[("main", frame(16.0, 16.0))]);
    bench.does(|desktop, cx| desktop.set_kinds(Vec::new(), cx));
    assert_eq!((bench.windows(), bench.showing()), (1, 0));
    bench.does(|desktop, cx| desktop.set_kinds(vec![kind("sun", Standing::Stuck)], cx));
    let window = bench.cx.windows()[0];
    let mut there = VisualTestContext::from_window(window, bench.cx);
    there.update(|window, _| window.refresh());
    there.run_until_parked();
    assert_eq!(bench.windows(), 1);
}

#[test]
fn every_word_is_there_in_both_languages() {
    for word in Word::ALL {
        assert!(!word.text(Lang::Zh).is_ascii(), "{word:?}");
        assert!(word.text(Lang::En).is_ascii(), "{word:?}");
    }
}

#[gpui::test]
fn a_new_card_waits_for_a_place_and_gets_one_on_the_screen_of_the_pointer(cx: &mut TestAppContext) {
    let mut bench = bench(cx);
    let mut some = Cards::default();
    some.add("@a/daily", "sun", Home::default(), Frame::default());
    some.add("@a/daily", "sun", Home::default(), Frame::default());
    bench.cursor.set(Point { x: 2000, y: 40 });
    bench.does(|desktop, cx| desktop.set_kinds(Vec::new(), cx));
    bench.does(|desktop, cx| desktop.set(on(), some, cx));
    assert_eq!(bench.windows(), 0);
    let sun = kind("sun", Standing::Ready);
    bench.does(|desktop, cx| desktop.set_kinds(vec![sun], cx));
    assert_eq!(bench.windows(), 2);
    let (one, other) = (bench.stored("1"), bench.stored("2"));
    assert_eq!((one.0.as_str(), other.0.as_str()), ("side", "side"));
    assert!(one.1.is_good() && !one.1.meets(&other.1, 0.0));
    assert!(matches!(bench.heard.deeds.take()[0], DesktopDeed::Changed(_)));
}
