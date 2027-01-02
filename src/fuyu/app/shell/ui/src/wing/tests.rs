use std::{
    cell::{Cell, RefCell},
    path::PathBuf,
    rc::Rc,
    time::Duration,
};

use app_kit::{Spec, Theme, install};
use app_shell_core::{
    place::Rect,
    wing::{Opens, Side, WingEdge, WingSettings},
};
use app_shell_native::{Fullscreen, Moment};
use gpui::{
    AnyElement, AnyWindowHandle, App, AppContext, Entity, IntoElement, ParentElement, Pixels,
    SharedString, Size, TestAppContext, VisualTestContext, Window, div,
};

use super::{Ground, Seen, SideWing, Which, WingButton, WingDeed, WingHost};
use crate::{PageEntry, Standing};

const SCREEN: Rect = Rect::new(0, 0, 1920, 1080);
const MIDDLE: (i32, i32) = (960, 540);
const ON_HANDLE: (i32, i32) = (1915, 540);

#[derive(Default)]
struct Heard {
    seen: RefCell<Vec<(String, bool)>>,
    lost: RefCell<Vec<(String, AnyWindowHandle)>>,
    shown_size: Cell<Option<Size<Pixels>>>,
    painted_size: Cell<Option<Size<Pixels>>>,
    dropped: RefCell<Vec<(String, Vec<PathBuf>)>>,
    deeds: RefCell<Vec<WingDeed>>,
    takes_escape: Cell<bool>,
    select: Cell<bool>,
    hover_popover: Cell<bool>,
    writes: Cell<bool>,
    input: RefCell<Option<Entity<app_kit::input::Input>>>,
}

impl WingHost for Rc<Heard> {
    fn page(&self, _: &PageEntry, size: Size<Pixels>, window: &mut Window, cx: &mut App) -> AnyElement {
        self.painted_size.set(Some(size));
        if self.writes.get() {
            let spec = app_kit::input::InputSpec { name: "备注".into(), ..Default::default() };
            let input = self.input.borrow_mut().get_or_insert_with(|| cx.new(|cx| app_kit::input::Input::new(spec, window, cx))).clone();
            return input.into_any_element();
        }
        if self.select.get() {
            return app_kit::select::Select::new("pick", "选择", [app_kit::Opt::new("a", "甲")]).into_any_element();
        }
        if self.hover_popover.get() {
            return app_kit::popover::Popover::new("tip-more", div().child("提示"), |_, _| {
                div().child("浮层详情").into_any_element()
            })
            .name("更多提示")
            .how(app_kit::popover::How::Hover)
            .into_any_element();
        }
        div().into_any_element()
    }

    fn seen(&self, page: &SharedString, size: Option<Size<Pixels>>, _: &mut Window, _: &mut App) {
        self.shown_size.set(size);
        self.seen.borrow_mut().push((page.to_string(), size.is_some()));
    }

    fn window_lost(&self, page: &SharedString, window: AnyWindowHandle, _: &mut App) {
        self.lost.borrow_mut().push((page.to_string(), window));
    }

    fn told(&self, _: WingEdge, deed: WingDeed, _: &mut App) {
        self.deeds.borrow_mut().push(deed);
    }

    fn escape(&self, _: &SharedString, _: &mut App) -> bool {
        self.takes_escape.get()
    }

    fn takes_files(&self, page: &SharedString, _: &App) -> bool {
        page == "todo"
    }

    fn files_dropped(&self, page: &SharedString, paths: Vec<PathBuf>, _: &mut App) {
        self.dropped.borrow_mut().push((page.to_string(), paths));
    }
}

struct Bench<'a> {
    wing: Entity<SideWing>,
    heard: Rc<Heard>,
    pointer: Rc<Cell<(i32, i32)>>,
    screens: Rc<RefCell<Vec<Ground>>>,
    looks: Rc<Cell<usize>>,
    cx: &'a mut TestAppContext,
}

fn page(key: &str) -> PageEntry {
    PageEntry {
        key: key.to_owned().into(),
        plugin: key.to_owned().into(),
        title: key.to_owned().into(),
        icon: "notebook".into(),
        rank: None,
        height: None,
        takes_files: false,
        standing: Standing::Ready,
    }
}

fn on(side: Side) -> WingSettings {
    WingSettings {
        right: Side { on: true, ..side },
        ..WingSettings::default()
    }
}

fn bench(settings: WingSettings, cx: &mut TestAppContext) -> Bench<'_> {
    bench_on(WingEdge::Right, settings, cx)
}

fn bench_on(edge: WingEdge, settings: WingSettings, cx: &mut TestAppContext) -> Bench<'_> {
    let heard = Rc::new(Heard::default());
    let host = Rc::new(Rc::clone(&heard));
    let pointer = Rc::new(Cell::new(MIDDLE));
    let eyes = Rc::clone(&pointer);
    let screens = Rc::new(RefCell::new(vec![Ground {
        frame: SCREEN,
        work: SCREEN,
        scale: 1.0,
    }]));
    let looks = Rc::new(Cell::new(0));
    let (desktop, calls) = (Rc::clone(&screens), Rc::clone(&looks));
    let wing = cx.update(|cx| {
        install(Theme::new(&Spec::default()), cx);
        cx.new(|cx| {
            let look = Rc::new(move || {
                calls.set(calls.get() + 1);
                Seen {
                    pointer: Some(eyes.get()),
                    screens: desktop.borrow().clone(),
                    primary: 0,
                }
            });
            let mut wing = SideWing::seeing(look, edge, host, cx);
            let button = WingButton {
                key: "new".into(),
                name: "new".into(),
                icon: "plus".into(),
                tone: None,
                active: false,
            };
            wing.set_pages(vec![page("notes"), page("todo")], vec![button], cx);
            wing.set_settings(settings, true, cx);
            wing
        })
    });
    cx.run_until_parked();
    Bench {
        wing,
        heard,
        pointer,
        screens,
        looks,
        cx,
    }
}

impl Bench<'_> {
    fn ask(&mut self, work: impl FnOnce(&mut SideWing, &mut gpui::Context<SideWing>)) {
        self.cx.update(|cx| self.wing.update(cx, work));
        self.cx.run_until_parked();
    }

    fn draw(&mut self) {
        let window = self.drawer().expect("no drawer");
        let mut there = VisualTestContext::from_window(window, self.cx);
        there.update(|window, _| window.refresh());
        there.run_until_parked();
    }

    fn after(&mut self, ms: u64) {
        self.cx.executor().advance_clock(Duration::from_millis(ms));
        self.cx.run_until_parked();
    }

    fn point(&mut self, at: (i32, i32)) {
        self.pointer.set(at);
        let over = at == ON_HANDLE;
        if !self.open() {
            self.ask(|wing, cx| wing.pointer(over, cx));
        }
    }

    fn open(&self) -> bool {
        self.cx.read(|cx| self.wing.read(cx).is_open())
    }

    fn cover(&mut self, here: bool) {
        self.ask(|wing, cx| wing.set_fullscreen(Fullscreen { here, somewhere: true }, cx));
    }

    fn at(&self) -> Option<Rect> {
        self.cx.read(|cx| self.wing.read(cx).drawer.at)
    }

    fn paint(&mut self) -> Size<Pixels> {
        let window = self.drawer().unwrap();
        self.heard.painted_size.set(None);
        let mut there = VisualTestContext::from_window(window, self.cx);
        there.update(|window, _| window.refresh());
        there.run_until_parked();
        self.heard.painted_size.get().unwrap()
    }

    fn drawer(&self) -> Option<AnyWindowHandle> {
        let made = |cx: &App| {
            let made = self.wing.read(cx).drawer.made.as_ref();
            made.map(|made| made.window)
        };
        self.cx.read(made)
    }

    fn key(&mut self, key: &str) {
        let window = self.drawer().expect("no drawer");
        let mut there = VisualTestContext::from_window(window, self.cx);
        there.update(|window, _| window.refresh());
        there.run_until_parked();
        there.simulate_keystrokes(key);
        self.cx.run_until_parked();
    }

    fn kept(&self) -> Option<WingSettings> {
        let deeds = self.heard.deeds.borrow();
        deeds.iter().rev().find_map(|deed| match deed {
            WingDeed::Changed(settings) => Some((**settings).clone()),
            _ => None,
        })
    }
}

fn seen(page: &str, seen: bool) -> (String, bool) {
    (page.to_owned(), seen)
}

fn pinned() -> Side {
    Side {
        on: true,
        pinned: true,
        last_page: Some("todo".to_owned()),
        ..Side::default()
    }
}

#[gpui::test]
fn a_pinned_drawer_alone_survives_a_long_fullscreen_visit(cx: &mut TestAppContext) {
    let mut bench = bench(on(pinned()), cx);
    let window = bench.drawer().unwrap();
    assert_eq!(bench.cx.windows(), [window]);
    assert_eq!(bench.heard.seen.take(), [seen("todo", true)]);
    let looks = bench.looks.get();
    bench.after(2_000);
    assert_eq!(bench.looks.get(), looks);
    bench.cover(true);
    bench.after(61_000);
    assert_eq!(bench.heard.seen.take(), [seen("todo", false)]);
    bench.cover(false);
    assert_eq!(bench.cx.windows(), [window]);
    assert_eq!(bench.heard.seen.take(), [seen("todo", true)]);
    bench.cover(true);
    let settings = WingSettings { hides_in_fullscreen: false, ..on(pinned()) };
    bench.ask(|wing, cx| wing.set_settings(settings, true, cx));
    bench.cover(true);
    assert_eq!(bench.heard.seen.take(), [seen("todo", false), seen("todo", true)]);
}

#[gpui::test]
fn closing_while_covered_does_not_restore_the_drawer(cx: &mut TestAppContext) {
    let mut bench = bench(on(pinned()), cx);
    bench.cover(true);
    bench.ask(|wing, cx| wing.hear(Which::Drawer, Moment::AskedToClose, cx));
    bench.after(61_000);
    bench.cover(false);
    assert!(!bench.open());
    assert!(bench.drawer().is_none());
    assert_eq!(bench.cx.windows().len(), 1);
    assert!(!bench.kept().unwrap().right.pinned);
    assert_eq!(bench.heard.seen.take(), [seen("todo", true), seen("todo", false)]);
}

#[gpui::test]
fn plugging_in_a_left_screen_and_rescaling_keeps_the_page_and_its_window(cx: &mut TestAppContext) {
    let settings = WingSettings { left: pinned(), drawer_width: 420.0, ..WingSettings::default() };
    let mut bench = bench_on(WingEdge::Left, settings, cx);
    let window = bench.drawer().unwrap();
    let original = bench.paint();
    assert_eq!(bench.heard.shown_size.get(), Some(original));
    assert_eq!(original, gpui::size(gpui::px(392.0), gpui::px(486.0)));
    let outer = Ground {
        frame: Rect::new(-1600, -200, 1600, 900),
        work: Rect::new(-1580, -180, 1580, 840),
        scale: 1.0,
    };
    bench.screens.borrow_mut().push(outer);
    bench.ask(SideWing::screens_changed);
    assert_eq!(bench.at(), Some(Rect::new(-1580, -44, 520, 568)));
    bench.screens.borrow_mut()[1].scale = 2.0;
    bench.ask(|wing, cx| wing.hear(Which::Drawer, Moment::Rescaled(2.0), cx));
    assert_eq!(bench.at(), Some(Rect::new(-1580, -180, 1040, 840)));
    let smaller = gpui::size(gpui::px(392.0), gpui::px(338.0));
    assert_eq!(bench.paint(), smaller);
    assert_eq!(bench.heard.seen.take(), [seen("todo", true)]);
    bench.cover(true);
    bench.screens.borrow_mut()[1].work.top += 10;
    bench.ask(|wing, cx| wing.hear(Which::Drawer, Moment::SpaceChanged, cx));
    assert_eq!(bench.at().unwrap().top, -170);
    bench.cover(false);
    assert_eq!(bench.heard.shown_size.get(), Some(smaller));
    bench.screens.borrow_mut().pop();
    bench.ask(|wing, cx| wing.hear(Which::Drawer, Moment::Resumed, cx));
    assert_eq!(bench.at().unwrap().left, 0);
    assert_eq!(bench.paint(), original);
    assert_eq!(bench.drawer(), Some(window));
    assert_eq!(bench.heard.seen.take(), [seen("todo", false), seen("todo", true)]);
}

#[gpui::test]
fn changing_to_click_cancels_a_pending_leave_and_stops_watching(cx: &mut TestAppContext) {
    let mut bench = bench(on(Side::default()), cx);
    bench.point(ON_HANDLE);
    bench.after(700);
    bench.point(MIDDLE);
    bench.after(150);
    let click = WingSettings { opens: Opens::Click, ..on(Side::default()) };
    bench.ask(|wing, cx| wing.set_settings(click, true, cx));
    let looks = bench.looks.get();
    bench.after(2_000);
    assert!(bench.open());
    assert_eq!(bench.looks.get(), looks);
    bench.ask(|wing, cx| wing.set_settings(on(Side::default()), true, cx));
    bench.after(2_000);
    assert!(!bench.open());
}

#[gpui::test]
fn a_missing_work_area_is_retried_without_losing_the_open_page(cx: &mut TestAppContext) {
    let mut bench = bench(on(pinned()), cx);
    let window = bench.drawer();
    let mut screen = bench.screens.borrow_mut().pop().unwrap();
    bench.ask(SideWing::screens_changed);
    assert_eq!(bench.at(), None);
    screen.work.width -= 90;
    bench.screens.borrow_mut().push(screen);
    bench.ask(|wing, cx| wing.look_above(&[], Duration::ZERO, cx));
    assert_eq!(bench.at().unwrap().right(), screen.work.right());
    assert_eq!(bench.drawer(), window);
    assert_eq!(bench.heard.seen.take(), [seen("todo", true)]);
}

#[gpui::test]
fn resizing_and_moving_keep_the_drop_target_and_pending_button(cx: &mut TestAppContext) {
    let side = Side { pinned: false, ..pinned() };
    let mut bench = bench(on(side.clone()), cx);
    bench.ask(SideWing::files_over);
    let window = bench.drawer();
    let wider = WingSettings { drawer_width: 490.0, ..on(side) };
    bench.ask(|wing, cx| wing.set_settings(wider, true, cx));
    let right = Rect::new(1920, 0, 1440, 900);
    bench.screens.borrow_mut().push(Ground { frame: right, work: right, scale: 1.0 });
    let file = PathBuf::from("note.txt");
    bench.ask(|wing, cx| {
        wing.pick(&"new".into(), false, cx);
        wing.hear(Which::Handle, Moment::ScreensChanged, cx);
        wing.files_dropped(vec![file.clone()], cx);
    });
    assert_eq!(bench.at().unwrap().right(), right.right());
    assert_eq!(bench.drawer(), window);
    assert_eq!(bench.paint().width, gpui::px(462.0));
    assert_eq!(bench.heard.seen.take(), [seen("todo", true)]);
    assert_eq!(bench.heard.deeds.take(), [WingDeed::Pressed("new".into())]);
    assert_eq!(bench.heard.dropped.take(), [("todo".to_owned(), vec![file])]);
}

#[gpui::test]
fn resting_on_the_handle_opens_it_and_leaving_closes_it(cx: &mut TestAppContext) {
    let mut bench = bench(on(Side::default()), cx);
    assert_eq!(bench.cx.windows().len(), 1);
    bench.point(ON_HANDLE);
    assert!(!bench.open());
    bench.after(700);
    assert!(bench.open());
    assert_eq!(bench.heard.seen.take(), [seen("notes", true)]);
    bench.point(MIDDLE);
    bench.after(2_000);
    assert!(!bench.open());
    assert_eq!(bench.heard.seen.take(), [seen("notes", false)]);
}

#[gpui::test]
fn the_handle_opens_it_again_after_it_went_away_under_the_pointer(cx: &mut TestAppContext) {
    let mut bench = bench(on(Side::default()), cx);
    let handle = bench.cx.windows()[0];
    for _ in 0..2 {
        bench.pointer.set(ON_HANDLE);
        let mut there = VisualTestContext::from_window(handle, bench.cx);
        there.update(|window, _| window.refresh());
        there.run_until_parked();
        let size = there.update(|window, _| window.bounds().size);
        there.simulate_mouse_move(
            gpui::point(size.width / 2.0, size.height / 2.0),
            None,
            gpui::Modifiers::none(),
        );
        bench.after(700);
        assert!(bench.open());
        bench.point(MIDDLE);
        bench.after(2_000);
        assert!(!bench.open());
    }
}

#[gpui::test]
fn a_closed_drawer_does_not_keep_its_window(cx: &mut TestAppContext) {
    let mut bench = bench(on(Side::default()), cx);
    bench.ask(|wing, cx| wing.open_page(&"todo".into(), true, cx));
    assert_eq!(bench.cx.windows().len(), 2);
    bench.ask(SideWing::close);
    bench.after(30_000);
    assert_eq!(bench.cx.windows().len(), 2);
    bench.after(31_000);
    assert_eq!(bench.cx.windows().len(), 1);
}

#[gpui::test]
fn switching_off_while_the_drawer_is_opening_leaves_no_window(cx: &mut TestAppContext) {
    let mut bench = bench(on(Side::default()), cx);
    bench.ask(|wing, cx| {
        wing.open_page(&"todo".into(), true, cx);
        wing.look_above(&[], Duration::ZERO, cx);
        wing.screens_changed(cx);
        wing.set_settings(WingSettings::default(), false, cx);
    });
    assert!(bench.cx.windows().is_empty());
    assert!(bench.heard.seen.take().is_empty());
}

#[gpui::test]
fn switched_off_it_has_no_window_at_all(cx: &mut TestAppContext) {
    let mut bench = bench(on(Side::default()), cx);
    bench.ask(|wing, cx| wing.open_page(&"todo".into(), true, cx));
    bench.ask(|wing, cx| wing.set_settings(WingSettings::default(), false, cx));
    assert!(bench.cx.windows().is_empty());
    assert_eq!(bench.heard.seen.take().last(), Some(&seen("todo", false)));
}

#[gpui::test]
fn escape_closes_a_pinned_drawer_and_unpins_it(cx: &mut TestAppContext) {
    let pinned = Side {
        pinned: true,
        ..Side::default()
    };
    let mut bench = bench(on(pinned), cx);
    assert!(bench.open());
    bench.heard.takes_escape.set(true);
    bench.key("escape");
    assert!(bench.open());
    bench.heard.takes_escape.set(false);
    bench.pointer.set(ON_HANDLE);
    bench.key("escape");
    bench.point(ON_HANDLE);
    bench.after(700);
    assert!(!bench.open());
    assert_eq!(bench.kept().map(|kept| kept.right.pinned), Some(false));
    bench.point(MIDDLE);
    bench.point(ON_HANDLE);
    bench.after(700);
    assert!(bench.open());
    bench.ask(SideWing::pin);
    bench.pointer.set(MIDDLE);
    bench.ask(SideWing::close);
    bench.point(ON_HANDLE);
    bench.after(700);
    assert!(bench.open());
}

#[gpui::test]
fn alt_and_a_number_or_an_arrow_turns_to_a_page_and_remembers_it(cx: &mut TestAppContext) {
    let mut bench = bench(on(Side::default()), cx);
    bench.ask(|wing, cx| wing.open_page(&"notes".into(), true, cx));
    bench.heard.seen.take();
    bench.key("alt-2");
    assert_eq!(
        bench.heard.seen.take(),
        [seen("notes", false), seen("todo", true)]
    );
    assert_eq!(
        bench
            .kept()
            .and_then(|kept| kept.right.last_page)
            .as_deref(),
        Some("todo")
    );
    bench.key("right");
    assert_eq!(
        bench.heard.seen.take(),
        [seen("todo", false), seen("notes", true)]
    );
}

#[gpui::test]
fn dragging_the_handle_moves_it_and_does_not_open_it(cx: &mut TestAppContext) {
    let click = WingSettings {
        opens: Opens::Click,
        ..on(Side::default())
    };
    let mut bench = bench(click, cx);
    bench.pointer.set(ON_HANDLE);
    bench.ask(SideWing::grab);
    bench.pointer.set((1915, 756));
    bench.ask(SideWing::drag);
    bench.ask(SideWing::let_go);
    assert!(!bench.open());
    assert_eq!(bench.kept().map(|kept| kept.right.along), Some(0.7));
    bench.ask(SideWing::grab);
    bench.ask(SideWing::let_go);
    assert!(bench.open());
}

#[gpui::test]
fn a_page_that_goes_away_leaves_its_neighbour_in_the_drawer(cx: &mut TestAppContext) {
    let mut bench = bench(on(Side::default()), cx);
    bench.heard.select.set(true);
    bench.ask(|wing, cx| wing.open_page(&"todo".into(), true, cx));
    bench.draw();
    bench.after(300);
    bench.draw();
    bench.heard.seen.take();
    bench.ask(|wing, cx| wing.set_pages(vec![page("notes")], Vec::new(), cx));
    assert_eq!(
        bench.heard.seen.take(),
        [seen("todo", false), seen("notes", true)]
    );
    bench.ask(|wing, cx| wing.set_pages(Vec::new(), Vec::new(), cx));
    assert!(bench.open());
    assert_eq!(bench.heard.seen.take(), [seen("notes", false)]);
}

#[gpui::test]
fn the_handle_opens_once_from_the_keyboard(cx: &mut TestAppContext) {
    let bench = bench(on(Side::default()), cx);
    let handle = bench.cx.windows()[0];
    let mut there = VisualTestContext::from_window(handle, bench.cx);
    there.simulate_accessibility_activation();
    there.update(|window, _| window.refresh());
    there.run_until_parked();
    there.update(|window, _| {
        let tree = window.last_a11y_tree_update().unwrap();
        let (_, button) = tree.nodes.iter().find(|(_, node)| node.role() == gpui::Role::Button).unwrap();
        assert!(button.supports_action(gpui::accesskit::Action::Click));
        assert!(button.supports_action(gpui::accesskit::Action::Focus));
    });
    there.simulate_keystrokes("tab enter");
    there.simulate_event(gpui::KeyUpEvent { keystroke: gpui::Keystroke::parse("enter").unwrap() });
    there.run_until_parked();
    assert!(bench.open());
    assert_eq!(bench.heard.seen.take(), [seen("notes", true)]);
}

#[gpui::test]
fn an_arrow_inside_a_select_does_not_turn_the_drawer_page(cx: &mut TestAppContext) {
    let mut bench = bench(on(Side::default()), cx);
    bench.heard.select.set(true);
    bench.ask(|wing, cx| wing.open_page(&"notes".into(), true, cx));
    bench.heard.seen.take();
    let window = bench.drawer().unwrap();
    let mut there = VisualTestContext::from_window(window, bench.cx);
    there.simulate_accessibility_activation();
    there.update(|window, _| window.refresh());
    there.run_until_parked();
    for _ in 0..20 {
        there.simulate_keystrokes("tab");
        there.run_until_parked();
        if there.update(|window, _| {
            let tree = window.last_a11y_tree_update().unwrap();
            tree.nodes.iter().any(|(id, node)| *id == tree.focus && node.role() == gpui::Role::ComboBox)
        }) {
            there.simulate_keystrokes("right");
            there.run_until_parked();
            assert!(bench.heard.seen.take().is_empty());
            return;
        }
    }
    panic!("the select was skipped");
}

#[gpui::test]
fn a_failed_drawer_leaves_the_handle_usable_until_the_next_press(cx: &mut TestAppContext) {
    let mut bench = bench(on(Side::default()), cx);
    let handle = bench.cx.windows()[0];
    bench.ask(|wing, cx| {
        wing.needs_panel = true;
        wing.open_page(&"todo".into(), true, cx);
    });
    assert_eq!(bench.cx.windows(), [handle]);
    assert!(!bench.open());
    assert!(bench.heard.seen.take().is_empty());
    assert_eq!(
        bench.kept().unwrap().right.last_page.as_deref(),
        Some("todo")
    );
    bench.ask(|wing, cx| {
        assert!(!wing.drawer.shown && !wing.wants_keyboard);
        wing.needs_panel = false;
        wing.press(cx);
    });
    assert_eq!(bench.heard.seen.take(), [seen("todo", true)]);
    assert_eq!(bench.cx.windows().len(), 2);
}

#[gpui::test]
fn failed_pinned_windows_wait_for_a_real_event_then_check_fullscreen(cx: &mut TestAppContext) {
    cx.update(|cx| cx.set_quit_mode(gpui::QuitMode::Explicit));
    let mut bench = bench(on(Side::default()), cx);
    bench.ask(|wing, cx| {
        wing.needs_panel = true;
        wing.set_settings(on(pinned()), true, cx);
    });
    assert!(bench.open());
    assert!(bench.cx.windows().is_empty());
    bench.ask(|wing, cx| {
        wing.needs_panel = false;
        for _ in 0..5 {
            wing.look_above(&[], Duration::ZERO, cx);
        }
    });
    assert!(bench.cx.windows().is_empty());
    bench.cover(true);
    bench.ask(SideWing::screens_changed);
    assert!(bench.heard.seen.take().is_empty());
    assert_eq!(bench.cx.windows().len(), 1);
    bench.cover(false);
    assert_eq!(bench.heard.seen.take(), [seen("todo", true)]);
    assert!(bench.kept().is_none());
}

#[gpui::test]
fn cancelling_and_reopening_in_one_turn_only_reports_the_last_drawer(cx: &mut TestAppContext) {
    let mut bench = bench(on(Side::default()), cx);
    bench.ask(|wing, cx| {
        wing.open_page(&"notes".into(), true, cx);
        wing.close(cx);
        wing.open_page(&"todo".into(), true, cx);
    });
    assert_eq!(bench.cx.windows().len(), 2);
    assert_eq!(bench.heard.seen.take(), [seen("todo", true)]);
    let kept = bench.drawer();
    bench.ask(|wing, cx| {
        wing.open_page(&"notes".into(), true, cx);
        wing.set_hidden(true, cx);
    });
    assert_eq!(bench.heard.seen.take(), [seen("todo", false)]);
    bench.ask(|wing, cx| wing.set_hidden(false, cx));
    assert_eq!(bench.drawer(), kept);
    assert_eq!(bench.heard.seen.take(), [seen("notes", true)]);
}

#[gpui::test]
fn only_a_ready_page_in_the_live_drawer_is_reported(cx: &mut TestAppContext) {
    let mut bench = bench(on(Side::default()), cx);
    bench.ask(|wing, cx| {
        let mut entry = page("notes");
        entry.standing = Standing::Stuck;
        wing.set_pages(vec![entry], Vec::new(), cx);
        wing.open_page(&"notes".into(), true, cx);
    });
    assert!(bench.drawer().is_some());
    assert!(bench.heard.seen.take().is_empty());
    bench.ask(|wing, cx| wing.set_pages(vec![page("notes")], Vec::new(), cx));
    assert_eq!(bench.heard.seen.take(), [seen("notes", true)]);
    let gone = bench.drawer().unwrap();
    gone.update(bench.cx, |_, window, _| window.remove_window())
        .unwrap();
    bench.cx.run_until_parked();
    assert_eq!(bench.heard.lost.take(), [("notes".to_owned(), gone)]);
    assert!(!bench.open());
    assert!(bench.drawer().is_none());
    bench.ask(|wing, cx| wing.open_page(&"notes".into(), true, cx));
    assert_ne!(bench.drawer(), Some(gone));
    assert_eq!(bench.heard.seen.take(), [seen("notes", true)]);
}

#[gpui::test]
fn a_failure_from_a_retired_window_cannot_close_the_replacement(cx: &mut TestAppContext) {
    cx.update(|cx| cx.set_quit_mode(gpui::QuitMode::Explicit));
    let mut bench = bench(on(pinned()), cx);
    let gone = bench.drawer().unwrap();
    bench.ask(|wing, cx| {
        wing.set_settings(WingSettings::default(), false, cx);
        wing.set_settings(on(pinned()), true, cx);
    });
    let replacement = bench.drawer().unwrap();
    assert_ne!(replacement, gone);
    assert_eq!(
        bench.heard.seen.take(),
        [seen("todo", true), seen("todo", false), seen("todo", true)]
    );
    let delivery = bench.pending_show();
    bench.ask(|wing, cx| wing.delivered(Which::Drawer, gone, false, cx));
    assert_eq!(bench.drawer(), Some(replacement));
    assert!(bench.heard.seen.take().is_empty());
    assert_eq!(bench.cx.windows(), [replacement]);
    bench.ask(SideWing::close);
    drop(delivery);
    bench.cx.run_until_parked();
}

impl Bench<'_> {
    fn pending_show(&mut self) -> futures::channel::oneshot::Sender<bool> {
        let window = self.drawer().unwrap();
        let (send, done) = futures::channel::oneshot::channel();
        self.ask(|wing, cx| {
            let receipt = crate::desktop::recovery::receipt(cx, done, move |wing, ok, cx| {
                wing.delivered(Which::Drawer, window, ok, cx);
            });
            let show = super::Placement::Show(wing.drawer.at.unwrap(), Vec::new());
            wing.drawer.placing = Some((show, receipt));
        });
        send
    }
}

#[gpui::test]
fn a_retired_hide_or_show_cannot_fail_the_active_drawer(cx: &mut TestAppContext) {
    let mut bench = bench(on(Side::default()), cx);
    bench.ask(|wing, cx| wing.open_page(&"todo".into(), true, cx));
    let window = bench.drawer().unwrap();
    let send = bench.pending_show();
    bench.ask(|wing, cx| {
        wing.close(cx);
        wing.open_page(&"notes".into(), true, cx);
    });
    _ = send.send(false);
    bench.cx.run_until_parked();
    assert_eq!(bench.drawer(), Some(window));
    assert_eq!(
        bench.heard.seen.take(),
        [seen("todo", true), seen("todo", false), seen("notes", true)]
    );
    assert!(bench.open());
}

#[gpui::test]
fn a_dropped_delivery_releases_the_page_but_not_the_handle(cx: &mut TestAppContext) {
    let mut bench = bench(on(Side::default()), cx);
    let handle = bench.cx.windows()[0];
    bench.ask(|wing, cx| wing.open_page(&"todo".into(), true, cx));
    let window = bench.drawer().unwrap();
    drop(bench.pending_show());
    bench.cx.run_until_parked();
    assert_eq!(bench.cx.windows(), [handle]);
    assert_eq!(
        bench.heard.seen.take(),
        [seen("todo", true), seen("todo", false)]
    );
    bench.ask(|wing, cx| wing.open_page(&"notes".into(), true, cx));
    assert_ne!(bench.drawer(), Some(window));
    assert_eq!(bench.heard.seen.take(), [seen("notes", true)]);
}

#[gpui::test]
fn a_page_being_written_in_is_not_swapped_for_one_nobody_asked_for(cx: &mut TestAppContext) {
    let mut bench = bench(on(pinned()), cx);
    bench.heard.writes.set(true);
    bench.draw();
    bench.after(1_000);
    let input = bench.heard.input.borrow().clone().expect("no input");
    let mut there = VisualTestContext::from_window(bench.drawer().unwrap(), bench.cx);
    there.update(|window, cx| input.update(cx, |input, cx| input.focus(window, cx)));
    there.run_until_parked();
    bench.draw();
    let notes: SharedString = "notes".into();
    let todo: SharedString = "todo".into();
    bench.ask(|wing, cx| wing.open_page(&notes, false, cx));
    assert_eq!(bench.cx.read(|cx| bench.wing.read(cx).active().map(|page| page.key.clone())), Some(todo));
    bench.ask(|wing, cx| wing.open_page(&notes, true, cx));
    assert_eq!(bench.cx.read(|cx| bench.wing.read(cx).active().map(|page| page.key.clone())), Some(notes));
}

#[gpui::test]
fn a_page_that_is_not_ready_takes_the_keyboard_when_asked_and_not_again_later(cx: &mut TestAppContext) {
    let mut bench = bench(on(pinned()), cx);
    for standing in [Standing::Stuck, Standing::Starting] {
        let pages = vec![page("notes"), PageEntry { standing, ..page("todo") }];
        bench.ask(|wing, cx| {
            wing.set_pages(pages.clone(), Vec::new(), cx);
            wing.open_page(&"notes".into(), false, cx);
            wing.open_page(&"todo".into(), true, cx);
        });
        bench.draw();
        assert!(bench.cx.read(|cx| !bench.wing.read(cx).wants_keyboard), "{standing:?}");
    }
}

#[gpui::test]
fn consecutive_arrows_and_digits_turn_across_pages_before_repaint(cx: &mut TestAppContext) {
    let mut bench = bench(on(Side::default()), cx);
    bench.ask(|wing, cx| {
        wing.set_pages(vec![page("first"), page("second"), page("third")], Vec::new(), cx);
        wing.open_page(&"first".into(), true, cx);
    });
    bench.draw();
    bench.heard.deeds.take();
    let window = bench.drawer().expect("no drawer");
    {
        let mut there = VisualTestContext::from_window(window, bench.cx);
        there.simulate_keystrokes("right");
        there.simulate_keystrokes("right");
        there.run_until_parked();
    }
    assert_eq!(
        bench.cx.read(|cx| bench.wing.read(cx).active().map(|entry| entry.key.clone())),
        Some("third".into())
    );
    assert_eq!(
        bench.kept().and_then(|kept| kept.right.last_page).as_deref(),
        Some("third")
    );
    {
        let mut there = VisualTestContext::from_window(window, bench.cx);
        there.simulate_keystrokes("alt-1");
        there.simulate_keystrokes("alt-2");
        there.run_until_parked();
    }
    assert_eq!(
        bench.cx.read(|cx| bench.wing.read(cx).active().map(|entry| entry.key.clone())),
        Some("second".into())
    );
    assert_eq!(
        bench.kept().and_then(|kept| kept.right.last_page).as_deref(),
        Some("second")
    );
}

#[gpui::test]
fn stale_page_order_reopening_and_pending_tray_reject_turn_keys(cx: &mut TestAppContext) {
    let mut bench = bench(on(Side::default()), cx);
    bench.ask(|wing, cx| {
        wing.set_pages(vec![page("first"), page("second"), page("third")], Vec::new(), cx);
        wing.open_page(&"first".into(), true, cx);
    });
    bench.draw();
    bench.heard.deeds.take();
    let window = bench.drawer().expect("no drawer");
    window
        .update(bench.cx, |_, window, cx| {
            bench.wing.update(cx, |wing, cx| {
                wing.set_pages(vec![page("first"), page("third"), page("second")], Vec::new(), cx);
            });
            let os = cx.platform_info().os;
            for keys in ["alt-2", "right"] {
                let stroke = gpui::Keystroke::parse_with_os(keys, os).unwrap();
                window.dispatch_keystroke(stroke, cx);
            }
        })
        .unwrap();
    bench.cx.run_until_parked();
    assert_eq!(
        bench.cx.read(|cx| bench.wing.read(cx).active().map(|entry| entry.key.clone())),
        Some("first".into())
    );
    assert!(bench.kept().is_none());

    bench.draw();
    bench.key("alt-2");
    assert_eq!(
        bench.cx.read(|cx| bench.wing.read(cx).active().map(|entry| entry.key.clone())),
        Some("third".into())
    );
    assert_eq!(
        bench.kept().and_then(|kept| kept.right.last_page).as_deref(),
        Some("third")
    );

    bench.draw();
    bench.heard.deeds.take();
    window
        .update(bench.cx, |_, window, cx| {
            bench.wing.update(cx, |wing, cx| {
                wing.close(cx);
                wing.open_page(&"second".into(), true, cx);
            });
            let os = cx.platform_info().os;
            for keys in ["alt-1", "right"] {
                let stroke = gpui::Keystroke::parse_with_os(keys, os).unwrap();
                window.dispatch_keystroke(stroke, cx);
            }
        })
        .unwrap();
    bench.cx.run_until_parked();
    assert_eq!(
        bench.cx.read(|cx| bench.wing.read(cx).active().map(|entry| entry.key.clone())),
        Some("second".into())
    );
    assert_eq!(
        bench.kept().and_then(|kept| kept.right.last_page).as_deref(),
        Some("second")
    );

    let pending = PageEntry { standing: Standing::Starting, ..page("third") };
    bench.ask(|wing, cx| {
        wing.set_pages(vec![page("first"), page("second"), pending.clone()], Vec::new(), cx);
        assert!(wing.open_tray_page(&pending, None, Rc::new(()), cx));
    });
    assert!(bench.cx.read(|cx| {
        let wing = bench.wing.read(cx);
        wing.has_tray_arrival() && wing.wants_keyboard == !cfg!(target_os = "macos")
    }));
    bench.draw();
    bench.heard.deeds.take();
    {
        let mut there = VisualTestContext::from_window(window, bench.cx);
        there.simulate_keystrokes("alt-1");
        there.simulate_keystrokes("right");
        there.run_until_parked();
    }
    assert_eq!(
        bench.cx.read(|cx| bench.wing.read(cx).active().map(|entry| entry.key.clone())),
        Some("third".into())
    );
    assert!(bench.cx.read(|cx| bench.wing.read(cx).awaits_tray_arrival()));
    assert!(bench.kept().is_none());

    let pinned_first = Side {
        on: true,
        pinned: true,
        last_page: Some("first".to_owned()),
        ..Side::default()
    };
    let first = page("first");
    bench.ask(|wing, cx| {
        wing.set_settings(on(pinned_first), true, cx);
        wing.set_pages(vec![first.clone(), page("second"), page("third")], Vec::new(), cx);
        assert!(wing.open_tray_page(&first, None, Rc::new(()), cx));
        assert!(!wing.check_tray_page(None, |_, _, _| false, cx));
    });
    assert!(bench.cx.read(|cx| {
        let wing = bench.wing.read(cx);
        wing.has_tray_arrival() && !wing.awaits_tray_arrival()
    }));
    let window = bench.drawer().expect("pinned drawer");
    bench.draw();
    bench.heard.deeds.take();
    {
        let mut there = VisualTestContext::from_window(window, bench.cx);
        there.simulate_keystrokes("right");
        there.run_until_parked();
    }
    assert_eq!(
        bench.cx.read(|cx| bench.wing.read(cx).active().map(|entry| entry.key.clone())),
        Some("second".into())
    );
    assert!(!bench.cx.read(|cx| bench.wing.read(cx).has_tray_arrival()));
    assert_eq!(
        bench.kept().and_then(|kept| kept.right.last_page).as_deref(),
        Some("second")
    );
}

#[gpui::test]
fn settings_sync_during_handle_drag_keeps_the_dragged_position(cx: &mut TestAppContext) {
    let click = WingSettings {
        opens: Opens::Click,
        ..on(Side::default())
    };
    let mut bench = bench(click.clone(), cx);
    bench.pointer.set(ON_HANDLE);
    bench.ask(SideWing::grab);
    bench.pointer.set((1915, 756));
    bench.ask(SideWing::drag);
    let synced = WingSettings { drawer_width: 460.0, ..click };
    bench.ask(|wing, cx| wing.set_settings(synced, true, cx));
    assert_eq!(bench.cx.read(|cx| bench.wing.read(cx).settings.right.along), 0.7);
    bench.ask(SideWing::let_go);
    let kept = bench.kept().expect("saved wing settings");
    assert_eq!(kept.right.along, 0.7);
    assert_eq!(kept.drawer_width, 460.0);
}

#[gpui::test]
fn hover_drawer_stays_open_while_a_popup_or_drag_is_active(cx: &mut TestAppContext) {
    let mut bench = bench(on(Side::default()), cx);
    bench.heard.select.set(true);
    bench.ask(|wing, cx| {
        wing.set_pages(vec![page("first"), page("second")], Vec::new(), cx);
    });
    bench.point(ON_HANDLE);
    bench.after(700);
    assert!(bench.open());
    let window = bench.drawer().expect("no drawer");
    {
        let mut there = VisualTestContext::from_window(window, bench.cx);
        there.simulate_accessibility_activation();
        there.update(|window, _| window.refresh());
        there.run_until_parked();
        for _ in 0..20 {
            there.simulate_keystrokes("tab");
            there.run_until_parked();
            if there.update(|window, _| {
                let tree = window.last_a11y_tree_update().unwrap();
                tree.nodes.iter().any(|(id, node)| *id == tree.focus && node.role() == gpui::Role::ComboBox)
            }) {
                there.simulate_keystrokes("space");
                there.update(|window, _| window.refresh());
                there.run_until_parked();
                break;
            }
        }
    }
    assert!(bench.cx.read(|cx| bench.wing.read(cx).layers.is_open()));
    bench.ask(|wing, cx| {
        let mut hover_item = wing.settings.clone();
        hover_item.reveals = app_shell_core::wing::Reveals::HoverItem;
        wing.set_settings(hover_item, true, cx);
    });
    bench.draw();
    assert!(bench.cx.read(|cx| bench.wing.read(cx).layers.is_open()));
    bench.ask(|wing, cx| wing.over_item(Some(&"second".into()), cx));
    bench.point(MIDDLE);
    bench.after(2_000);
    assert!(bench.open());
    assert_eq!(
        bench.cx.read(|cx| bench.wing.read(cx).active().map(|entry| entry.key.to_string())),
        Some("first".to_owned())
    );
    bench.key("escape");
    bench.draw();
    assert!(!bench.cx.read(|cx| bench.wing.read(cx).layers.is_open()));
    let (done, wait) = futures::channel::oneshot::channel::<bool>();
    let wait = std::cell::RefCell::new(Some(wait));
    bench.cx.update(|cx| {
        app_kit::DragOut::drive(
            move |_, _, cx| {
                let wait = wait.borrow_mut().take()?;
                Some(cx.background_executor().spawn(async move { wait.await.unwrap_or(false) }))
            },
            cx,
        );
    });
    window
        .update(bench.cx, |_, window, cx| {
            assert!(app_kit::DragOut::send(vec![PathBuf::from("a.txt")], window, cx, |_, _| {}));
        })
        .unwrap();
    bench.after(2_000);
    assert!(bench.open());
    let _ = done.send(true);
    bench.cx.run_until_parked();
    bench.after(2_000);
    assert!(!bench.open());
}

#[gpui::test]
fn strip_tab_activates_once_from_the_keyboard(cx: &mut TestAppContext) {
    let mut bench = bench(on(Side::default()), cx);
    bench.ask(|wing, cx| wing.open_page(&"notes".into(), true, cx));
    bench.draw();
    bench.heard.seen.take();
    let window = bench.drawer().unwrap();
    let mut there = VisualTestContext::from_window(window, bench.cx);
    there.simulate_accessibility_activation();
    there.update(|window, _| window.refresh());
    there.run_until_parked();
    let mut found = false;
    for _ in 0..25 {
        there.simulate_keystrokes("tab");
        there.run_until_parked();
        if there.update(|window, _| {
            let tree = window.last_a11y_tree_update().unwrap();
            tree.nodes.iter().any(|(id, node)| {
                *id == tree.focus
                    && node.role() == gpui::Role::Tab
                    && node.label() == Some("todo")
            })
        }) {
            found = true;
            break;
        }
    }
    assert!(found, "strip tab for todo was skipped");
    there.simulate_keystrokes("space");
    there.simulate_event(gpui::KeyUpEvent {
        keystroke: gpui::Keystroke::parse("space").unwrap(),
    });
    there.run_until_parked();
    assert_eq!(
        bench.cx.read(|cx| bench.wing.read(cx).active().map(|entry| entry.key.to_string())),
        Some("todo".to_owned())
    );
}

#[gpui::test]
fn open_drawer_popups_and_pending_tray_block_turning_and_close_on_hide_or_switch(
    cx: &mut TestAppContext,
) {
    let mut bench = bench(on(pinned()), cx);
    bench.heard.hover_popover.set(true);
    bench.draw();

    let swipe = |bench: &mut Bench<'_>| {
        let window = bench.drawer().expect("no drawer");
        for (phase, dx) in [
            (gpui::TouchPhase::Started, 0.0),
            (gpui::TouchPhase::Started, -25.0),
            (gpui::TouchPhase::Moved, -40.0),
            (gpui::TouchPhase::Moved, -40.0),
            (gpui::TouchPhase::Ended, 0.0),
        ] {
            let mut there = VisualTestContext::from_window(window, bench.cx);
            there.simulate_event(gpui::ScrollEvent {
                position: gpui::point(gpui::px(200.0), gpui::px(200.0)),
                delta: gpui::ScrollDelta::Pixels(gpui::point(gpui::px(dx), gpui::px(0.0))),
                touch_phase: phase,
                ..gpui::ScrollEvent::default()
            });
            bench.after(16);
        }
    };
    swipe(&mut bench);
    assert_eq!(
        bench.cx.read(|cx| bench.wing.read(cx).active().map(|entry| entry.key.to_string())),
        Some("notes".to_owned())
    );
    swipe(&mut bench);
    assert_eq!(
        bench.cx.read(|cx| bench.wing.read(cx).active().map(|entry| entry.key.to_string())),
        Some("todo".to_owned())
    );

    let open_popover = |bench: &mut Bench<'_>| {
        let window = bench.drawer().expect("no drawer");
        let mut there = VisualTestContext::from_window(window, bench.cx);
        there.simulate_accessibility_activation();
        there.update(|window, _| window.refresh());
        there.run_until_parked();
        let mut found = false;
        for _ in 0..25 {
            there.simulate_keystrokes("tab");
            there.run_until_parked();
            if there.update(|window, _| {
                let tree = window.last_a11y_tree_update().unwrap();
                tree.nodes.iter().any(|(id, node)| {
                    *id == tree.focus
                        && node.role() == gpui::Role::Button
                        && node.label() == Some("更多提示")
                })
            }) {
                found = true;
                break;
            }
        }
        assert!(found, "hover popover trigger was skipped");
        there.simulate_keystrokes("space");
        there.update(|window, cx| {
            window.blur(cx);
            window.refresh();
        });
        there.run_until_parked();
        assert!(bench.cx.read(|cx| bench.wing.read(cx).layers.is_open()));
    };

    open_popover(&mut bench);
    bench.key("right");
    bench.key("alt-1");
    swipe(&mut bench);
    assert_eq!(
        bench.cx.read(|cx| bench.wing.read(cx).active().map(|entry| entry.key.to_string())),
        Some("todo".to_owned())
    );

    bench.key("escape");
    bench.draw();
    assert!(!bench.cx.read(|cx| bench.wing.read(cx).layers.is_open()));
    assert!(bench.open());
    assert!(bench.cx.read(|cx| bench.wing.read(cx).settings.right.pinned));

    open_popover(&mut bench);
    bench.ask(|wing, cx| wing.pick(&"notes".into(), true, cx));
    bench.draw();
    assert!(!bench.cx.read(|cx| bench.wing.read(cx).layers.is_open()));
    bench.ask(|wing, cx| wing.pick(&"todo".into(), true, cx));
    bench.draw();
    assert!(!bench.cx.read(|cx| bench.wing.read(cx).layers.is_open()));

    open_popover(&mut bench);
    bench.ask(SideWing::close);
    bench.after(1_000);
    bench.ask(|wing, cx| wing.open_page(&"todo".into(), true, cx));
    bench.draw();
    assert!(!bench.cx.read(|cx| bench.wing.read(cx).layers.is_open()));

    bench.heard.hover_popover.set(false);
    let pending = PageEntry {
        standing: Standing::Starting,
        ..page("third")
    };
    bench.ask(|wing, cx| {
        wing.set_pages(
            vec![page("notes"), page("todo"), pending.clone()],
            Vec::new(),
            cx,
        );
        assert!(wing.open_tray_page(&pending, None, Rc::new(()), cx));
    });
    bench.draw();
    swipe(&mut bench);
    assert_eq!(
        bench.cx.read(|cx| bench.wing.read(cx).active().map(|entry| entry.key.to_string())),
        Some("third".to_owned())
    );
    assert!(bench.cx.read(|cx| bench.wing.read(cx).awaits_tray_arrival()));
}
