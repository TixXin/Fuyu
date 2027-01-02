mod placement;
mod remove_hold;

use std::{
    cell::{Cell, RefCell},
    path::PathBuf,
    sync::Mutex,
};

use app_kit::{Lang, Spec, Theme, icon::IconSource, install};
use app_shell_core::desktop::{ground::Home, resize::{Grip, Side}};
use app_shell_native::{Point, Row, Screen};
use gpui::{
    AnyElement, AppContext, Entity, ExternalPaths, FileDropEvent, FocusHandle, InteractiveElement, IntoElement, Modifiers, MouseButton, Styled, TestAppContext,
    VisualTestContext, Window, div, point, px,
};

use super::{hand::Act, *};
use crate::host::Standing;

#[derive(Default)]
struct Heard {
    deeds: RefCell<Vec<DesktopDeed>>,
    drawn: RefCell<Vec<Piece>>,
    texts: RefCell<BTreeMap<String, FocusHandle>>,
    context: Cell<Option<&'static str>>,
    takes_escape: Cell<bool>,
    takes: Cell<bool>,
    dropped: RefCell<Vec<(String, Vec<PathBuf>)>>,
    hides: Cell<bool>,
}

impl DesktopHost for Heard {
    fn widget(&self, piece: &Piece, _: &mut Window, cx: &mut App) -> AnyElement {
        self.drawn.borrow_mut().push(piece.clone());
        let mut texts = self.texts.borrow_mut();
        let focus = texts.entry(piece.id.to_string()).or_insert_with(|| cx.focus_handle());
        let context = self.context.get().unwrap_or("Input");
        let takes_escape = self.takes_escape.get();
        let text = div()
            .key_context(context)
            .track_focus(focus)
            .on_key_down(move |event: &gpui::KeyDownEvent, _, cx| {
                if takes_escape && event.keystroke.key == "escape" {
                    cx.stop_propagation();
                }
            })
            .w(px(120.0))
            .h(px(40.0));
        text.into_any_element()
    }

    fn menu_guard(&self, _: gpui::EntityId, _: &str, _: &str, _: bool) -> Option<MenuGuard> {
        Some(Box::new(|_| true))
    }

    fn hides_from_capture(&self, _: &str, _: &str) -> bool {
        self.hides.get()
    }

    fn told(&self, deed: DesktopDeed, _: &mut App) {
        self.deeds.borrow_mut().push(deed);
    }

    fn takes_files(&self, _: &Piece, _: &App) -> bool {
        self.takes.get()
    }

    fn files_dropped(&self, piece: &Piece, paths: Vec<PathBuf>, _: &mut App) {
        self.dropped.borrow_mut().push((piece.id.to_string(), paths));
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
        screen: Screen { id: id.to_owned(), area, work: area, scale, primary, notch: None },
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
    let mut bench = Bench { desktop, heard, desks, cursor, menus, cx };
    bench.does(|desktop, cx| desktop.set_kinds(vec![kind("sun", Standing::Ready)], cx));
    bench
}

fn on() -> DesktopSettings {
    DesktopSettings { on: true, locked: false }
}

fn frame(left: f64, top: f64) -> Frame {
    Frame::new(left, top, 320.0, 176.0)
}

fn cards(frames: &[(&str, Frame)]) -> Cards {
    let mut cards = Cards::default();
    for (screen, frame) in frames {
        let home = Home { id: (*screen).to_owned(), key: String::new() };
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
        self.cursor.set(Point { x: from.0, y: from.1 });
        self.does(|desktop, cx| desktop.grab(card, act, cx));
        self.cursor.set(Point { x: to.0, y: to.1 });
        self.does(Desktop::carry);
    }

    fn drop_file(&mut self) {
        let mut visual = VisualTestContext::from_window(self.window("1"), self.cx);
        visual.update(|window, _| window.refresh());
        visual.run_until_parked();
        let position = point(px(40.0), px(20.0));
        let paths = ExternalPaths(vec!["甲.txt".into()].into());
        visual.simulate_event(FileDropEvent::Entered { position, paths });
        visual.simulate_event(FileDropEvent::Pending { position });
        visual.simulate_event(FileDropEvent::Submit { position });
        visual.run_until_parked();
    }
}

#[gpui::test]
fn a_card_that_must_be_hidden_draws_nothing_until_its_window_is_kept_out(cx: &mut TestAppContext) {
    let mut bench = bench(cx);
    bench.heard.hides.set(true);
    bench.put(&[("main", frame(16.0, 16.0))]);
    bench.heard.takes.set(true);
    bench.drop_file();
    assert!(bench.heard.dropped.borrow().is_empty());
    assert_eq!(bench.windows(), 1);
    assert!(bench.heard.drawn.borrow().is_empty());
    assert!(!bench.cx.read(|cx| bench.desktop.read(cx).capture_refused("1")));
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
    let lock = bench.choice("1", "锁定位置");
    bench.pick(&lock);
    bench.pick(&lock);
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

fn commands(rows: &[Row]) -> Vec<(&str, &str)> {
    rows.iter().flat_map(|row| match row {
        Row::Command { label, id, enabled: true, .. } => vec![(label.as_str(), id.as_str())],
        Row::More { rows, .. } => commands(rows),
        _ => Vec::new(),
    }).collect()
}

fn command(rows: &[Row], name: &str) -> String {
    commands(rows).into_iter().find(|(label, _)| label.starts_with(name)).unwrap().1.to_owned()
}

impl Bench<'_> {
    fn menu(&mut self, card: &str) -> Vec<Row> {
        let window = self.window(card);
        self.cx.update(|cx| self.desktop.update(cx, |desktop, cx| desktop.rows(card, window, Lang::Zh, cx)))
    }

    fn choice(&mut self, card: &str, label: &str) -> String {
        command(&self.menu(card), label)
    }

    fn pick(&mut self, id: &str) {
        self.does(|desktop, cx| assert!(desktop.picked(id, cx)));
    }
}

#[gpui::test]
fn the_menu_changes_the_size_adds_locks_and_removes(cx: &mut TestAppContext) {
    let mut bench = bench(cx);
    bench.put(&[("main", frame(16.0, 16.0))]);
    let rows = bench.menu("1");
    let labels = commands(&rows).into_iter().map(|(label, _)| label).collect::<Vec<_>>();
    assert_eq!(labels, ["小", "中", "大", "宽", "天气", "锁定位置", "组件设置", "移除"]);
    bench.pick(&command(&rows, "宽"));
    assert_eq!(bench.stored("1").1, Frame::new(16.0, 16.0, 480.0, 160.0));
    bench.pick(&command(&rows, "移除"));
    assert_eq!(bench.windows(), 1);
    let add = bench.choice("1", "天气");
    bench.pick(&add);
    bench.pick(&add);
    assert_eq!((bench.windows(), bench.stored("2").0.as_str()), (2, "main"));
    let remove = bench.choice("1", "移除");
    bench.pick(&remove);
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

const TEXT: gpui::Point<gpui::Pixels> = point(px(40.0), px(30.0));
const BARE: gpui::Point<gpui::Pixels> = point(px(260.0), px(150.0));

impl Bench<'_> {
    fn click(&mut self, card: &str, at: gpui::Point<gpui::Pixels>) {
        let window = self.window(card);
        let mut there = VisualTestContext::from_window(window, self.cx);
        there.run_until_parked();
        there.simulate_click(at, Modifiers::default());
        there.run_until_parked();
    }

    fn window(&mut self, card: &str) -> AnyWindowHandle {
        self.desktop.read_with(self.cx, |desktop, _| desktop.window_of(card)).unwrap()
    }

    fn writing(&mut self) -> Option<String> {
        self.desktop.read_with(self.cx, |desktop, _| desktop.writing.clone())
    }

    fn has_focus(&mut self, card: &str) -> bool {
        let focus = self.heard.texts.borrow()[card].clone();
        let window = self.window(card);
        window.update(self.cx, |_, window, _| focus.is_focused(window)).unwrap()
    }
}

fn two_cards(cx: &mut TestAppContext) -> Bench<'_> {
    let mut bench = bench(cx);
    bench.put(&[("side", frame(16.0, 16.0)), ("side", frame(16.0, 400.0))]);
    assert_eq!(bench.writing(), None);
    bench
}

#[gpui::test]
fn only_a_press_in_a_text_takes_the_keyboard_and_a_press_beside_it_gives_it_back(
    cx: &mut TestAppContext,
) {
    let mut bench = two_cards(cx);
    bench.click("1", BARE);
    assert_eq!(bench.writing(), None);
    bench.click("1", TEXT);
    assert_eq!(bench.writing().as_deref(), Some("1"));
    bench.click("1", TEXT);
    assert!(bench.has_focus("1") && bench.writing().is_some());
    bench.click("1", BARE);
    assert!(!bench.has_focus("1") && bench.writing().is_none());
    bench.click("1", TEXT);
    bench.click("2", BARE);
    assert!(!bench.has_focus("1") && bench.writing().is_none());
    bench.click("1", TEXT);
    bench.click("2", TEXT);
    assert_eq!(bench.writing().as_deref(), Some("2"));
    assert!(bench.has_focus("2") && !bench.has_focus("1"));
}

#[gpui::test]
fn escape_another_program_and_a_full_screen_end_the_writing(cx: &mut TestAppContext) {
    let mut bench = two_cards(cx);
    bench.click("1", TEXT);
    let window = bench.window("1");
    let mut there = VisualTestContext::from_window(window, bench.cx);
    there.simulate_keystrokes("escape");
    there.run_until_parked();
    assert!(!bench.has_focus("1") && bench.writing().is_none());
    bench.click("1", TEXT);
    bench.does(|desktop, cx| desktop.hear("2", Moment::Deactivated, cx));
    assert!(bench.writing().is_some());
    bench.does(|desktop, cx| desktop.hear("1", Moment::Deactivated, cx));
    assert!(!bench.has_focus("1") && bench.writing().is_none());
    bench.click("1", TEXT);
    bench.desks.lock().unwrap()[1].seen = Seen::Fullscreen;
    bench.does(|desktop, cx| desktop.look(cx));
    assert_eq!(bench.writing(), None);
}

#[gpui::test]
fn a_text_that_has_the_focus_without_a_press_does_not_take_the_keyboard(cx: &mut TestAppContext) {
    let mut bench = two_cards(cx);
    let focus = bench.heard.texts.borrow()["1"].clone();
    let window = bench.window("1");
    let given = window.update(bench.cx, |_, window, cx| window.focus(&focus, cx));
    given.unwrap();
    bench.cx.run_until_parked();
    assert!(bench.has_focus("1") && bench.writing().is_none());
}

#[gpui::test]
fn choosing_text_does_not_carry_the_card(cx: &mut TestAppContext) {
    let mut bench = two_cards(cx);
    let window = bench.window("1");
    bench.cursor.set(Point { x: 1960, y: 40 });
    let mut there = VisualTestContext::from_window(window, bench.cx);
    there.simulate_mouse_down(TEXT, MouseButton::Left, Modifiers::default());
    bench.cursor.set(Point { x: 2100, y: 160 });
    there.simulate_mouse_move(TEXT, MouseButton::Left, Modifiers::default());
    there.simulate_mouse_up(TEXT, MouseButton::Left, Modifiers::default());
    there.run_until_parked();
    assert_eq!(bench.stored("1").1, frame(16.0, 16.0));
    bench.does(|desktop, cx| desktop.remove("1", cx));
    assert_eq!((bench.writing(), bench.windows()), (None, 1));
}

#[gpui::test]
fn a_size_pick_belongs_to_the_opening_copy_and_its_current_offers(cx: &mut TestAppContext) {
    let mut bench = two_cards(cx);
    let original = (bench.stored("1"), bench.stored("2"));
    let other = bench.choice("2", "宽");
    let wide = bench.choice("1", "宽");
    bench.pick(&other);
    bench.does(|desktop, cx| {
        let mut sun = kind("sun", Standing::Ready);
        sun.sizes = vec![WidgetSize::S, WidgetSize::M];
        desktop.set_kinds(vec![sun], cx);
        assert!(desktop.picked(&wide, cx));
    });
    assert_eq!((bench.stored("1"), bench.stored("2")), original);
    bench.does(|desktop, cx| desktop.set_kinds(vec![kind("sun", Standing::Ready)], cx));
    let wide = bench.choice("1", "宽");
    bench.does(|desktop, cx| {
        desktop.set(
            DesktopSettings {
                locked: true,
                ..on()
            },
            desktop.cards().clone(),
            cx,
        );
        assert!(desktop.picked(&wide, cx));
    });
    let locked = bench.menu("2");
    assert!(!locked.iter().any(|row| matches!(row, Row::More { label, .. } if label == "大小")));
    let unlock = command(&locked, "锁定位置");
    bench.click("2", TEXT);
    assert_eq!(bench.writing().as_deref(), Some("2"));
    assert_eq!((bench.stored("1"), bench.stored("2")), original);
    assert!(
        !bench
            .heard
            .deeds
            .take()
            .iter()
            .any(|deed| matches!(deed, DesktopDeed::Changed(_)))
    );
    bench.pick(&unlock);
    let fresh = bench.choice("1", "宽");
    bench.pick(&wide);
    assert_eq!(bench.stored("1"), original.0);
    bench.pick(&fresh);
    assert_eq!(bench.stored("1").1.width, 480.0);
    assert_eq!(bench.stored("2"), original.1);
}

#[gpui::test]
fn only_the_last_menu_can_act_once_even_back_on_the_first_card(cx: &mut TestAppContext) {
    let mut bench = two_cards(cx);
    let old = bench.choice("1", "移除");
    let other = bench.choice("2", "移除");
    let rows = bench.menu("1");
    let settings = command(&rows, "组件设置");
    let wrong = bench.window("2");
    bench.does(|desktop, cx| {
        assert!(desktop.rows("1", wrong, Lang::Zh, cx).is_empty());
        assert!(!desktop.picked("desktop|1|remove", cx));
        assert!(!desktop.picked("desktop|1|settings", cx));
        assert!(!desktop.picked("bar|settings", cx));
    });
    bench.pick(&old);
    bench.pick(&other);
    bench.pick(&format!("{settings}|extra"));
    bench.does(|desktop, cx| {
        let mut cards = desktop.cards().clone();
        cards.items[0].frame.left += 32.0;
        cards.items[1].revision += 1;
        cards.items[1].click_through = true;
        desktop.set(on(), cards, cx);
    });
    bench.pick(&settings);
    bench.pick(&settings);
    bench.pick(&command(&rows, "移除"));
    assert_eq!(bench.windows(), 2);
    let heard = bench.heard.deeds.take();
    let settings: Vec<_> = heard.iter().filter_map(|deed| match deed {
        DesktopDeed::Settings { id } => Some(id.as_ref()),
        _ => None,
    }).collect();
    assert_eq!(settings, ["1"]);
}

#[gpui::test]
fn size_lock_and_settings_changes_or_an_expired_menu_cancel_the_choice(cx: &mut TestAppContext) {
    let mut bench = two_cards(cx);
    let wide = bench.choice("1", "宽");
    bench.does(|desktop, cx| {
        let mut cards = desktop.cards().clone();
        cards.items[0].frame.width = 352.0;
        desktop.set(on(), cards, cx);
    });
    bench.pick(&wide);
    assert_eq!(bench.stored("1").1.width, 352.0);
    let lock = bench.choice("1", "锁定位置");
    bench.does(|desktop, cx| {
        desktop.set(DesktopSettings { locked: true, ..on() }, desktop.cards().clone(), cx);
    });
    bench.pick(&lock);
    bench.does(|desktop, _| assert!(desktop.settings().locked));
    let settings = bench.choice("1", "组件设置");
    bench.does(|desktop, cx| {
        assert!(desktop.picked(&settings, cx));
        let mut cards = desktop.cards().clone();
        cards.items[0].revision += 1;
        desktop.set(desktop.settings(), cards, cx);
    });
    assert!(!bench.heard.deeds.take().iter().any(|d| matches!(d, DesktopDeed::Settings { .. })));
    let remove = bench.choice("1", "移除");
    bench.cx.executor().advance_clock(Duration::from_secs(121));
    bench.pick(&remove);
    assert_eq!(bench.windows(), 2);
}

#[gpui::test]
fn a_reused_card_id_does_not_inherit_an_old_size_menu(cx: &mut TestAppContext) {
    let mut bench = two_cards(cx);
    let first = bench.window("1");
    let second = bench.window("2");
    let wide = bench.choice("1", "宽");
    bench.does(|desktop, cx| {
        let mut cards = desktop.cards().clone();
        cards.items[0].widget = "moon".into();
        desktop.set_kinds(
            vec![kind("sun", Standing::Ready), kind("moon", Standing::Ready)],
            cx,
        );
        desktop.set(on(), cards, cx);
    });
    assert_ne!(bench.window("1"), first);
    assert_eq!(bench.window("2"), second);
    bench.pick(&wide);
    assert_eq!(bench.stored("1").1, frame(16.0, 16.0));
}

#[gpui::test]
fn locked_copies_keep_their_recovery_actions_when_native_adoption_fails(cx: &mut TestAppContext) {
    cx.update(|cx| cx.set_quit_mode(gpui::QuitMode::Explicit));
    let mut bench = bench(cx);
    let mut both = cards(&[("side", frame(16.0, 16.0)), ("side", frame(16.0, 400.0))]);
    for card in &mut both.items {
        card.click_through = true;
    }
    both.items[1].revision = 7;
    bench.does(|desktop, cx| {
        desktop.needs_panel = true;
        desktop.set(
            DesktopSettings {
                locked: true,
                ..on()
            },
            both.clone(),
            cx,
        );
    });
    assert_eq!((bench.windows(), bench.showing()), (0, 0));
    assert!(bench.heard.deeds.take().is_empty());
    bench.does(|desktop, _| {
        assert_eq!(desktop.cards(), &both);
        assert!(desktop.window_of("1").is_none());
        desktop.needs_panel = false;
    });
    for _ in 0..3 {
        bench.change(two());
        assert_eq!(bench.windows(), 0);
    }
    bench.does(Desktop::look);
    assert_eq!((bench.windows(), bench.showing()), (2, 2));
    for id in ["1", "2"] {
        let rows = bench.menu(id);
        assert!(!rows.iter().any(|row| matches!(row, Row::More { label, .. } if label == "大小")));
        bench.pick(&command(&rows, &format!("点穿此组件 #{id} ")));
        assert!(both.set_click_through(id, false));
        bench.does(|desktop, _| {
            assert_eq!(desktop.cards(), &both);
            assert!(desktop.settings().locked);
        });
    }
}

#[gpui::test]
fn a_lost_window_releases_only_its_own_input_and_visibility(cx: &mut TestAppContext) {
    let mut bench = two_cards(cx);
    bench.click("1", TEXT);
    let remove = bench.choice("1", "移除");
    let first = bench.window("1");
    let second = bench.window("2");
    first
        .update(bench.cx, |_, window, _| window.remove_window())
        .unwrap();
    bench.cx.run_until_parked();
    assert_eq!(bench.writing(), None);
    assert_eq!((bench.windows(), bench.showing()), (1, 1));
    assert!(matches!(
        bench.heard.deeds.take().as_slice(),
        [DesktopDeed::Showing(pieces)] if pieces.len() == 1 && pieces[0].id == "2"
    ));
    bench.does(Desktop::look);
    assert_ne!(bench.window("1"), first);
    assert_eq!(bench.window("2"), second);
    bench.pick(&remove);
    assert_eq!((bench.windows(), bench.showing()), (2, 2));
}

#[gpui::test]
fn stale_openings_and_a_hidden_plugin_never_report_a_visible_copy(cx: &mut TestAppContext) {
    let mut bench = bench(cx);
    bench.put(&[("main", frame(16.0, 16.0))]);
    let kept = bench.window("1");
    bench.does(|desktop, cx| {
        desktop.add("@a/daily", "sun", None, cx);
        desktop.remove("2", cx);
        desktop.add("@a/daily", "sun", None, cx);
    });
    assert_eq!(bench.window("1"), kept);
    assert_eq!((bench.windows(), bench.showing()), (2, 2));
    let deeds = bench.heard.deeds.take();
    let shown: Vec<_> = deeds
        .iter()
        .filter_map(|deed| match deed {
            DesktopDeed::Showing(pieces) => Some(pieces),
            _ => None,
        })
        .collect();
    assert_eq!(shown.len(), 1);
    assert!(shown[0].iter().all(|piece| piece.id != "2"));
    bench.does(|desktop, cx| desktop.set_kinds(vec![kind("sun", Standing::Stuck)], cx));
    assert_eq!((bench.windows(), bench.showing()), (2, 0));
    bench.does(|desktop, cx| {
        desktop.add("@a/daily", "sun", None, cx);
        desktop.set(DesktopSettings::default(), desktop.cards().clone(), cx);
    });
    assert_eq!((bench.windows(), bench.showing()), (0, 0));
}

#[gpui::test]
fn a_missing_delivery_expires_once_and_its_late_answer_cannot_take_the_new_copy(
    cx: &mut TestAppContext,
) {
    let mut bench = two_cards(cx);
    let old = bench.window("1");
    let other = bench.window("2");
    let (send, done) = futures::channel::oneshot::channel();
    bench.does(|desktop, cx| {
        let receipt = recovery::receipt(cx, done, |desktop, ok, cx| desktop.placed("1", ok, cx));
        desktop.seats.get_mut("1").unwrap().placing = Some(receipt);
    });
    bench.cx.executor().advance_clock(recovery::DELIVERY_LIMIT);
    bench.cx.run_until_parked();
    assert_eq!((bench.windows(), bench.showing()), (1, 1));
    assert_eq!(bench.window("2"), other);
    bench.does(Desktop::look);
    let current = bench.window("1");
    assert_ne!(current, old);
    assert!(send.send(true).is_err());
    bench.cx.run_until_parked();
    assert_eq!(bench.window("1"), current);
    assert_eq!((bench.windows(), bench.showing()), (2, 2));
}

#[gpui::test]
fn the_desktop_can_be_released_with_an_unfinished_open(cx: &mut TestAppContext) {
    let mut bench = bench(cx);
    bench.put(&[("side", frame(16.0, 16.0))]);
    bench.cx.update(|cx| {
        bench
            .desktop
            .update(cx, |desktop, cx| desktop.add("@a/daily", "sun", None, cx));
    });
    drop(bench.desktop);
    bench.cx.run_until_parked();
    assert!(bench.cx.windows().is_empty());
    let deeds = bench.heard.deeds.take();
    assert!(
        deeds
            .iter()
            .any(|deed| matches!(deed, DesktopDeed::Showing(pieces) if pieces.is_empty()))
    );
    assert!(
        !deeds
            .iter()
            .any(|deed| matches!(deed, DesktopDeed::Showing(pieces) if !pieces.is_empty()))
    );
}

#[gpui::test]
fn files_dropped_anywhere_on_a_card_that_takes_them_reach_the_host(cx: &mut TestAppContext) {
    let mut bench = bench(cx);
    bench.put(&[("main", frame(16.0, 16.0))]);
    bench.heard.takes.set(true);
    bench.drop_file();
    assert_eq!(bench.heard.dropped.take(), [("1".to_owned(), vec![PathBuf::from("甲.txt")])]);
}

#[gpui::test]
fn an_added_card_waiting_for_screens_survives_external_settings_sync(cx: &mut TestAppContext) {
    let mut bench = bench(cx);
    bench.put(&[("main", frame(16.0, 16.0))]);
    let before = bench.cx.read(|cx| bench.desktop.read(cx).cards().clone());
    bench.does(|desktop, cx| {
        desktop.look(cx);
        desktop.add("@a/daily", "sun", Some(0), cx);
        desktop.set(on(), before, cx);
    });
    assert_eq!(bench.windows(), 2);
    assert!(bench.stored("2").1.is_good());
    let saved = bench.heard.deeds.take().into_iter().any(|deed| {
        matches!(deed, DesktopDeed::Changed(cards) if cards.get("2").is_some_and(|card| card.frame.is_good()))
    });
    assert!(saved);
}

#[gpui::test]
fn typing_controls_take_keyboard_and_escape_respects_modifiers_and_bubbling(cx: &mut TestAppContext) {
    let mut bench = two_cards(cx);
    bench.heard.context.set(Some("Typing"));
    bench.heard.takes_escape.set(true);
    let window = bench.window("1");
    window.update(bench.cx, |_, window, _| window.refresh()).unwrap();
    bench.cx.run_until_parked();
    bench.click("1", TEXT);
    assert_eq!(bench.writing().as_deref(), Some("1"));
    {
        let mut there = VisualTestContext::from_window(window, bench.cx);
        there.simulate_keystrokes("shift-escape");
        there.simulate_keystrokes("escape");
        there.run_until_parked();
    }
    assert!(bench.has_focus("1") && bench.writing().as_deref() == Some("1"));
    bench.heard.takes_escape.set(false);
    window.update(bench.cx, |_, window, _| window.refresh()).unwrap();
    bench.cx.run_until_parked();
    {
        let mut there = VisualTestContext::from_window(window, bench.cx);
        there.simulate_keystrokes("escape");
        there.run_until_parked();
    }
    assert!(!bench.has_focus("1") && bench.writing().is_none());
}
