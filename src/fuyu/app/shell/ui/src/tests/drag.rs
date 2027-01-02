use std::{
    cell::{Cell, RefCell},
    rc::Rc,
};

use app_shell_core::{
    open::session::OpenedBy,
    place::{Edge, MonitorFollow, Position},
    settings::IslandSettings,
};
use app_shell_native::{Pixels as Area, Point as Spot, Screen};
use gpui::{Modifiers, MouseButton, Pixels, Point, TestAppContext, point, px, size};

use super::{Bench, bench_with, page, trail};
use crate::{Face, Ground, PageEntry};

mod grip;
const NAME: &str = "浮屿";
const MIDDLE: f64 = 960.0;

fn screen(id: &str, left: i32, primary: bool) -> Screen {
    Screen {
        id: id.to_owned(),
        area: Area::new(left, 0, 1920, 1080),
        work: Area::new(left, 0, 1920, 1040),
        scale: 1.0,
        primary,
        notch: None,
    }
}

struct Desktop<'a> {
    bench: Bench<'a>,
    cursor: Rc<Cell<Spot>>,
    screens: Rc<RefCell<Vec<Screen>>>,
}

fn desktop(cx: &mut TestAppContext) -> Desktop<'_> {
    desktop_with(cx, crate::tests::plain(), None)
}

fn desktop_with(
    cx: &mut TestAppContext,
    settings: IslandSettings,
    kept: Option<Position>,
) -> Desktop<'_> {
    let mut bench = bench_with(cx, settings);
    let cursor = Rc::new(Cell::new(Spot { x: 20, y: 900 }));
    let screens = Rc::new(RefCell::new(vec![screen("one", 0, true)]));
    let ground = Ground {
        cursor: Rc::new({
            let cursor = Rc::clone(&cursor);
            move || Some(cursor.get())
        }),
        screens: Rc::new({
            let screens = Rc::clone(&screens);
            move || screens.borrow().clone()
        }),
    };
    bench.host.kept.set(kept);
    bench.ask(|island, _, cx| island.set_ground(ground, cx));
    let mut desktop = Desktop {
        bench,
        cursor,
        screens,
    };
    desktop.fit();
    desktop
}

impl Desktop<'_> {
    fn window(&mut self) -> (f64, f64) {
        let window = self.bench.ask(|island, _, _| island.put.window());
        (f64::from(window.left), f64::from(window.top))
    }

    fn fit(&mut self) {
        let window = self.bench.ask(|island, _, _| island.put.window());
        let room = size(px(window.width as f32), px(window.height as f32));
        self.bench.cx.simulate_resize(room);
        self.bench.redraw();
    }

    fn inside(&mut self, (x, y): (i32, i32)) -> Point<Pixels> {
        self.cursor.set(Spot { x, y });
        let (left, top) = self.window();
        point(
            px((f64::from(x) - left) as f32),
            px((f64::from(y) - top) as f32),
        )
    }

    fn move_to(&mut self, at: (i32, i32)) {
        let at = self.inside(at);
        self.bench.move_to(at);
    }

    fn down(&mut self, at: (i32, i32)) {
        let at = self.inside(at);
        self.bench
            .cx
            .simulate_mouse_down(at, MouseButton::Left, Modifiers::default());
        self.bench.redraw();
    }

    fn carry(&mut self, to: (i32, i32)) {
        let to = self.inside(to);
        self.bench
            .cx
            .simulate_mouse_move(to, MouseButton::Left, Modifiers::default());
        self.bench.redraw();
    }

    fn up(&mut self) {
        let at = self.cursor.get();
        let at = self.inside((at.x, at.y));
        self.bench
            .cx
            .simulate_mouse_up(at, MouseButton::Left, Modifiers::default());
        self.fit();
    }

    fn drag(&mut self, from: (i32, i32), to: (i32, i32)) {
        self.down(from);
        self.carry((from.0, from.1 + 5));
        self.carry(to);
        self.up();
    }

    fn shown(&mut self) -> (f64, f64, f64, f64) {
        self.fit();
        let (left, top) = self.window();
        let sides = self.bench.sides(NAME).expect("the island is drawn");
        (sides.0 + left, sides.1 + top, sides.2 + left, sides.3 + top)
    }

    fn middle_and_top(&mut self) -> (f64, f64) {
        let shown = self.shown();
        (((shown.0 + shown.2) / 2.0).round(), shown.1)
    }

    fn hugs(&mut self) -> bool {
        self.bench.ask(|island, _, _| island.put.hugs_the_top())
    }

    fn told(&self) -> Vec<Option<Position>> {
        std::mem::take(&mut self.bench.host.positions.borrow_mut())
    }

    fn unfold(&mut self) {
        self.bench
            .ask(|island, window, cx| island.unfold(OpenedBy::Click, window, cx));
        self.bench.wait(1_000);
    }

    fn fold(&mut self) {
        self.bench.ask(|island, window, cx| island.fold(window, cx));
        self.bench.wait(1_000);
    }
}

#[gpui::test]
fn four_pixels_are_still_a_click_and_more_is_a_drag_that_opens_nothing(cx: &mut TestAppContext) {
    let mut desktop = desktop(cx);
    desktop.down((960, 10));
    desktop.carry((964, 10));
    desktop.up();
    desktop.bench.wait(1_000);
    assert_eq!(desktop.bench.face(), Face::Panel);
    desktop.fold();
    desktop.move_to((20, 900));
    desktop.down((960, 10));
    desktop.carry((960, 15));
    desktop.carry((960, 310));
    desktop.up();
    desktop.bench.wait(1_000);
    assert_eq!(desktop.bench.face(), Face::Bar);
    assert_eq!(desktop.middle_and_top(), (MIDDLE, 300.0));
    desktop.bench.keys("tab");
    desktop.down((960, 310));
    desktop.up();
    desktop.bench.wait(1_000);
    assert_eq!(desktop.bench.face(), Face::Panel);
}

#[gpui::test]
fn holding_for_three_hundred_milliseconds_picks_the_island_up(cx: &mut TestAppContext) {
    let mut desktop = desktop(cx);
    desktop.down((960, 10));
    desktop.bench.wait(290);
    desktop.up();
    desktop.bench.wait(1_000);
    assert_eq!(desktop.bench.face(), Face::Panel);
    desktop.fold();
    desktop.move_to((20, 900));
    desktop.down((960, 10));
    desktop.bench.wait(300);
    desktop.up();
    desktop.bench.wait(1_000);
    assert_eq!(desktop.bench.face(), Face::Bar);
    assert_eq!(desktop.told(), []);
}

#[gpui::test]
fn it_stays_under_the_pointer_and_hangs_where_it_is_dropped_on_the_top_edge(
    cx: &mut TestAppContext,
) {
    let mut desktop = desktop(cx);
    desktop.down((970, 10));
    desktop.carry((970, 20));
    desktop.carry((670, 410));
    assert_eq!(desktop.middle_and_top(), (660.0, 400.0));
    assert!(!desktop.hugs());
    desktop.carry((470, 24));
    desktop.up();
    assert_eq!(desktop.middle_and_top(), (460.0, 0.0));
    assert!(desktop.hugs());
    let told = desktop.told();
    let position = told.first().copied().flatten().expect("told once");
    assert_eq!(told.len(), 1);
    assert_eq!((position.x, position.y), (460 - 410, 0));
    assert_eq!(
        position.screen.map(|mark| (mark.left, mark.width)),
        Some((0, 1920))
    );
}

#[gpui::test]
fn near_the_middle_of_the_top_edge_it_is_pulled_to_the_middle(cx: &mut TestAppContext) {
    let mut desktop = desktop(cx);
    desktop.down((960, 10));
    desktop.carry((960, 300));
    desktop.carry((972, 305));
    assert_eq!(desktop.middle_and_top().0, 972.0);
    desktop.carry((972, 306));
    desktop.carry((972, 20));
    let near = desktop.middle_and_top();
    desktop.carry((973, 20));
    let far = desktop.middle_and_top();
    desktop.up();
    assert_eq!((near.0, far.0), (960.0, 973.0));
}

#[gpui::test]
fn dropped_within_forty_pixels_of_its_usual_place_it_forgets_the_position(cx: &mut TestAppContext) {
    let mut desktop = desktop(cx);
    desktop.drag((960, 10), (500, 400));
    assert_eq!(desktop.middle_and_top(), (500.0, 390.0));
    desktop.drag((500, 400), (999, 15));
    assert_eq!(desktop.middle_and_top(), (MIDDLE, 0.0));
    assert_eq!(desktop.told().last(), Some(&None));
    desktop.drag((960, 10), (1001, 15));
    assert_eq!(desktop.middle_and_top(), (1001.0, 0.0));
}

#[gpui::test]
fn a_panel_opened_near_a_corner_stays_in_the_work_area_and_folds_back(cx: &mut TestAppContext) {
    let mut desktop = desktop(cx);
    desktop.drag((960, 10), (1810, 960));
    let bar = desktop.shown();
    assert!(bar.2 <= 1920.0 && bar.3 <= 1040.0, "{bar:?}");
    let window = desktop.window();
    desktop.unfold();
    let panel = desktop.shown();
    assert_eq!((panel.2, panel.3), (1920.0, 1040.0));
    assert!(panel.2 - panel.0 > 600.0);
    let middle = ((panel.0 + panel.2) / 2.0, (panel.1 + panel.3) / 2.0);
    let (left, top) = window;
    let inside = ((middle.0 - left) as f32, (middle.1 - top) as f32);
    assert!(desktop.bench.ask(|island, _, _| island.covers(inside)));
    desktop
        .bench
        .ask(|island, window, cx| island.go("b", window, cx));
    desktop.bench.wait(1_000);
    assert_eq!(desktop.shown(), panel);
    desktop.fold();
    assert_eq!(desktop.shown(), bar);
    assert_eq!(desktop.window(), window);
}

#[gpui::test]
fn a_taller_page_still_opens_inside_the_window_and_the_work_area(cx: &mut TestAppContext) {
    let mut desktop = desktop(cx);
    let sized = |height| {
        vec![PageEntry {
            height: Some(height),
            ..page("a")
        }]
    };
    desktop
        .bench
        .ask(|island, _, cx| island.set_pages(sized(200.0), cx));
    desktop.drag((960, 10), (1810, 960));
    let window = desktop.window();
    assert_eq!(window, (720.0, 280.0));
    desktop.unfold();
    let low = desktop.shown();
    desktop
        .bench
        .ask(|island, _, cx| island.set_pages(sized(650.0), cx));
    desktop.bench.wait(1_000);
    let tall = desktop.shown();
    assert_eq!((low.3, tall.3), (1040.0, 1040.0));
    assert!(tall.3 - tall.1 > low.3 - low.1 + 300.0, "{low:?} {tall:?}");
    assert!(tall.1 >= window.1);
}

#[gpui::test]
fn the_empty_part_of_the_header_moves_the_open_panel_and_a_page_does_not(cx: &mut TestAppContext) {
    let mut desktop = desktop(cx);
    desktop.unfold();
    let before = desktop.shown();
    desktop.drag((960, 200), (700, 300));
    assert_eq!(desktop.shown(), before);
    assert_eq!(desktop.told(), []);
    desktop.drag((960, 25), (800, 225));
    assert_eq!(desktop.bench.face(), Face::Panel);
    let (middle, top) = desktop.middle_and_top();
    assert_eq!((middle, top), (800.0, 200.0));
    desktop.fold();
    assert_eq!(desktop.middle_and_top(), (800.0, 200.0));
}

#[gpui::test]
fn an_item_that_acts_is_no_handle_and_one_that_opens_a_page_is(cx: &mut TestAppContext) {
    let mut desktop = desktop(cx);
    let middle_of = |desktop: &mut Desktop<'_>, label: &str| {
        let (left, _) = desktop.window();
        let sides = desktop.bench.sides(label).expect("on the bar");
        ((left + (sides.0 + sides.2) / 2.0) as i32, 15)
    };
    desktop
        .bench
        .ask(|island, _, cx| island.set_trail(vec![trail("x", None)], cx));
    let label = "trail x：some words";
    let at = middle_of(&mut desktop, label);
    desktop.drag(at, (at.0 - 300, 400));
    assert_eq!(desktop.middle_and_top(), (MIDDLE, 0.0));
    desktop
        .bench
        .ask(|island, _, cx| island.set_trail(vec![trail("x", Some("b"))], cx));
    let at = middle_of(&mut desktop, label);
    desktop.drag(at, (at.0 - 300, 400));
    desktop.bench.wait(1_000);
    assert_eq!(desktop.middle_and_top().0, MIDDLE - 300.0);
    assert_eq!(desktop.bench.face(), Face::Bar);
}

#[gpui::test]
fn an_open_island_stays_while_a_button_is_down_and_closes_when_it_is_let_go_outside(cx: &mut TestAppContext) {
    let mut desktop = desktop(cx);
    desktop.move_to((960, 10));
    desktop.bench.wait(1_000);
    assert_eq!(desktop.bench.face(), Face::Panel);
    let (left, _) = desktop.window();
    let beyond = (left as i32 - 40, 30);
    for out in [beyond, (left as i32 + 20, 700)] {
        desktop.move_to((960, 10));
        desktop.bench.wait(1_000);
        desktop.down((960, 300));
        desktop.carry(out);
        desktop.bench.wait(1_000);
        assert_eq!(desktop.bench.face(), Face::Panel, "held at {out:?}");
        desktop.up();
        desktop.bench.wait(1_000);
        desktop.bench.wait(1_000);
        assert_eq!(desktop.bench.face(), Face::Bar, "let go at {out:?}");
    }
}

#[gpui::test]
fn a_release_nobody_heard_ends_the_drag_at_the_next_move(cx: &mut TestAppContext) {
    let mut desktop = desktop(cx);
    desktop.down((960, 10));
    desktop.carry((960, 20));
    desktop.carry((600, 410));
    desktop.move_to((620, 500));
    assert!(!desktop.bench.ask(|island, _, _| island.put.is_dragging()));
    assert_eq!(desktop.middle_and_top(), (600.0, 400.0));
}

fn put_at(x: i32, y: i32) -> Option<Position> {
    Some(Position::at(x - 410, y))
}

#[gpui::test]
fn it_starts_where_it_was_left_last_time(cx: &mut TestAppContext) {
    let mut desktop = desktop_with(cx, crate::tests::plain(), put_at(500, 300));
    assert_eq!(desktop.middle_and_top(), (500.0, 300.0));
    let kept = desktop.bench.ask(|island, _, _| island.position());
    assert_eq!(kept.map(|kept| (kept.x, kept.y)), Some((90, 300)));
}

#[gpui::test]
fn docked_positions_keep_the_column_centered_and_the_bottom_inside_work(cx: &mut TestAppContext) {
    let docked = |edge, x, y| Position {
        edge: Some(edge),
        along: Some(0.5),
        ..Position::at(x, y)
    };
    let mut desktop = desktop(cx);
    let mut set = |position| {
        desktop
            .bench
            .ask(|island, _, cx| island.set_position(Some(position), cx));
        desktop.bench.wait(1_000);
        desktop.shown()
    };
    let left = set(docked(Edge::Left, 0, 500));
    assert_eq!((left.0, left.2, (left.1 + left.3) / 2.0), (0.0, 44.0, 520.0));
    let right = set(docked(Edge::Right, 1100, 500));
    assert_eq!((right.0, right.2), (1876.0, 1920.0));
    let bottom = set(docked(Edge::Bottom, 100, 1040 - 460));
    assert_eq!((bottom.0 + bottom.2) / 2.0, 510.0);
    assert!(bottom.3 <= 1040.0 && bottom.3 > 1000.0, "{bottom:?}");
    assert!(!desktop.hugs());
}

#[gpui::test]
fn while_its_screen_is_away_it_waits_on_the_main_one(cx: &mut TestAppContext) {
    let mut desktop = desktop(cx);
    let beside = screen("two", 1920, false);
    desktop.screens.borrow_mut().push(beside.clone());
    desktop
        .bench
        .ask(|island, _, cx| island.screens_changed(cx));
    desktop.drag((960, 10), (2500, 400));
    assert_eq!(desktop.middle_and_top(), (2500.0, 390.0));
    let kept = desktop.bench.ask(|island, _, _| island.position());
    desktop.told();
    desktop.screens.borrow_mut().pop();
    desktop
        .bench
        .ask(|island, _, cx| island.screens_changed(cx));
    assert_eq!(desktop.middle_and_top(), (MIDDLE, 0.0));
    assert_eq!(desktop.bench.ask(|island, _, _| island.position()), kept);
    assert_eq!(desktop.told(), []);
    desktop.screens.borrow_mut().push(beside);
    desktop.bench.wait(400);
    assert_eq!(desktop.middle_and_top(), (2500.0, 390.0));
}

#[gpui::test]
fn two_screens_of_the_same_model_are_told_apart(cx: &mut TestAppContext) {
    let mut desktop = desktop(cx);
    *desktop.screens.borrow_mut() = vec![screen("twin", 0, true), screen("twin", 1920, false)];
    desktop.bench.ask(|island, _, cx| island.sit(cx));
    desktop.drag((960, 10), (2500, 15));
    assert_eq!(desktop.middle_and_top(), (2500.0, 0.0));
    let kept = desktop.bench.ask(|island, _, _| island.position());
    desktop.screens.borrow_mut().reverse();
    desktop.bench.ask(|island, _, cx| {
        island.set_position(None, cx);
        island.set_position(kept, cx);
    });
    assert_eq!(desktop.middle_and_top(), (2500.0, 0.0));
}

#[gpui::test]
fn sending_it_home_forgets_the_position_once(cx: &mut TestAppContext) {
    let mut desktop = desktop(cx);
    desktop.drag((960, 10), (500, 400));
    desktop.told();
    for _ in 0..2 {
        desktop.bench.ask(|island, _, cx| island.send_home(cx));
    }
    assert_eq!(desktop.middle_and_top(), (MIDDLE, 0.0));
    assert_eq!(desktop.told(), [None]);
}

#[gpui::test]
fn put_away_it_hides_in_the_top_edge_and_returns_after_the_panel_closes(cx: &mut TestAppContext) {
    let mut desktop = desktop(cx);
    desktop.drag((960, 10), (500, 400));
    desktop
        .bench
        .ask(|island, window, cx| island.tuck_away(window, cx));
    desktop.bench.wait(1_000);
    assert_eq!(desktop.bench.face(), Face::Strip);
    assert_eq!(desktop.middle_and_top(), (500.0, 0.0));
    assert!(desktop.hugs());
    desktop.drag((500, 3), (900, 500));
    assert_eq!(desktop.middle_and_top(), (500.0, 0.0));
    desktop.unfold();
    assert_eq!(desktop.middle_and_top(), (500.0, 0.0));
    desktop.fold();
    assert_eq!(desktop.middle_and_top(), (500.0, 390.0));
}

#[gpui::test]
fn following_the_pointer_to_another_screen_forgets_the_position(cx: &mut TestAppContext) {
    let settings = IslandSettings {
        screen: MonitorFollow::Cursor,
        ..crate::tests::plain()
    };
    let mut desktop = desktop_with(cx, settings, None);
    desktop
        .screens
        .borrow_mut()
        .push(screen("two", 1920, false));
    desktop.bench.ask(|island, _, cx| island.sit(cx));
    desktop.down((960, 10));
    desktop.carry((960, 20));
    desktop.carry((2500, 410));
    desktop.bench.wait(300);
    desktop.bench.wait(300);
    desktop.bench.wait(300);
    assert!(desktop.bench.ask(|island, _, _| island.put.is_dragging()));
    desktop.up();
    desktop.bench.wait(300);
    desktop.bench.wait(300);
    assert_eq!(desktop.middle_and_top(), (2500.0, 400.0));
    assert!(desktop.told().iter().all(Option::is_some));
    desktop.cursor.set(Spot { x: 300, y: 700 });
    for _ in 0..3 {
        desktop.bench.wait(300);
    }
    assert_eq!(desktop.middle_and_top(), (MIDDLE, 0.0));
    assert_eq!(desktop.told(), [None]);
}

#[gpui::test]
fn docked_bottom_and_outer_edge_follow_across_screens_without_overwriting_saved_position(
    cx: &mut TestAppContext,
) {
    let settings = IslandSettings {
        screen: MonitorFollow::Cursor,
        ..crate::tests::plain()
    };
    let mut desktop = desktop_with(cx, settings.clone(), None);
    desktop
        .screens
        .borrow_mut()
        .push(screen("two", 1920, false));
    desktop.bench.ask(|island, _, cx| island.sit(cx));

    desktop.drag((960, 10), (960, 1030));
    let saved_bottom = desktop.bench.ask(|island, _, _| island.position()).expect("docked at bottom");
    assert_eq!(saved_bottom.edge, Some(Edge::Bottom));
    desktop.told();

    desktop.cursor.set(Spot { x: 2500, y: 500 });
    for _ in 0..3 {
        desktop.bench.wait(300);
    }
    let (middle, top) = desktop.middle_and_top();
    assert_eq!(middle, 1920.0 + MIDDLE);
    assert!(top > 900.0, "{top}");
    assert_eq!(desktop.bench.ask(|island, _, _| island.position()), Some(saved_bottom));
    assert!(desktop.told().is_empty());

    desktop.unfold();
    assert_eq!(desktop.middle_and_top().0, 1920.0 + MIDDLE);
    desktop.fold();
    assert_eq!(desktop.bench.ask(|island, _, _| island.position()), Some(saved_bottom));
    assert!(desktop.told().is_empty());

    let upper = Screen {
        area: Area::new(0, -1080, 1920, 1080),
        work: Area::new(0, -1080, 1920, 1080),
        ..screen("upper", 0, false)
    };
    *desktop.screens.borrow_mut() = vec![screen("one", 0, true), upper];
    desktop.cursor.set(Spot { x: 500, y: 500 });
    desktop.bench.ask(|island, _, cx| island.screens_changed(cx));
    desktop.drag((960, 1020), (8, 500));
    let saved_left = desktop.bench.ask(|island, _, _| island.position()).expect("docked at left");
    assert_eq!(saved_left.edge, Some(Edge::Left));
    desktop.told();

    desktop.cursor.set(Spot { x: 500, y: -500 });
    for _ in 0..3 {
        desktop.bench.wait(300);
    }
    let (left, top, _, _) = desktop.shown();
    assert_eq!(left, 0.0);
    assert!(top < 0.0, "{top}");
    assert_eq!(desktop.bench.ask(|island, _, _| island.position()), Some(saved_left));
    assert!(desktop.told().is_empty());

    desktop.bench.ask(|island, _, cx| {
        island.set_settings(
            IslandSettings {
                screen: MonitorFollow::Primary,
                ..settings
            },
            cx,
        );
    });
    let (left, top, _, _) = desktop.shown();
    assert_eq!(left, 0.0);
    assert!(top > 0.0, "{top}");
    assert_eq!(desktop.bench.ask(|island, _, _| island.position()), Some(saved_left));
    assert!(desktop.told().is_empty());
}

#[gpui::test]
fn moving_the_pointer_without_dragging_does_not_ask_for_the_screens(cx: &mut TestAppContext) {
    let mut desktop = desktop(cx);
    let asked = Rc::new(Cell::new(0));
    let ground = Ground {
        cursor: Rc::new(|| Some(Spot { x: 20, y: 900 })),
        screens: Rc::new({
            let asked = Rc::clone(&asked);
            move || {
                asked.set(asked.get() + 1);
                vec![screen("one", 0, true)]
            }
        }),
    };
    let island = &mut desktop.bench;
    island.ask(|island, _, cx| island.set_ground(ground, cx));
    let before = asked.get();
    for step in 0..5 {
        island.move_to(point(px(20.0), px(500.0 + step as f32)));
    }
    assert!(before > 0);
    assert_eq!(asked.get(), before);
}

#[gpui::test]
fn on_a_screen_with_a_camera_it_stays_at_the_top_and_is_as_high_as_the_camera(
    cx: &mut TestAppContext,
) {
    let settings = IslandSettings {
        form: app_shell_core::settings::IslandForm::Auto,
        ..crate::tests::plain()
    };
    let mut desktop = desktop_with(cx, settings, None);
    *desktop.screens.borrow_mut() = vec![Screen {
        work: Area::new(0, 34, 1920, 1006),
        notch: Some(Area::new(860, 0, 200, 34)),
        ..screen("one", 0, true)
    }];
    desktop
        .bench
        .ask(|island, _, cx| island.screens_changed(cx));
    desktop.bench.wait(1_000);
    let (left, top, right, bottom) = desktop.shown();
    assert_eq!((top, bottom), (0.0, 34.0));
    assert!(left < 860.0 && right > 1060.0);
    desktop.drag((left as i32 + 4, 10), (500, 400));
    desktop.bench.wait(1_000);
    let (_, top, _, bottom) = desktop.shown();
    assert_eq!(bottom - top, crate::tests::plain().bar_height);
}

#[gpui::test]
fn drag_to_the_bottom_of_the_upper_screen_then_unplug_and_return(cx: &mut TestAppContext) {
    let settings = IslandSettings { collapsed_scale: 1.25, expanded_scale: 0.75, ..crate::tests::plain() };
    let mut desktop = desktop_with(cx, settings, None);
    let upper = Screen {
        area: Area::new(0, -1620, 2880, 1620),
        work: Area::new(0, -1620, 2880, 1620),
        scale: 1.5,
        ..screen("upper", 0, false)
    };
    desktop.screens.borrow_mut().push(upper.clone());
    desktop.drag((960, 10), (1440, -54));
    let saved = desktop.bench.ask(|island, _, _| island.position()).expect("at bottom");
    assert_eq!(saved.edge, Some(Edge::Bottom));
    assert_eq!(saved.screen.unwrap().scale, 1.5);
    desktop.screens.borrow_mut().pop();
    desktop.bench.ask(|island, _, cx| island.screens_changed(cx));
    assert_eq!(desktop.middle_and_top(), (MIDDLE, 0.0));
    desktop.screens.borrow_mut().push(upper);
    desktop.bench.ask(|island, _, cx| island.screens_changed(cx));
    assert_eq!(desktop.bench.ask(|island, _, _| island.position()), Some(saved));
    desktop.unfold();
    let panel = desktop.bench.ask(|island, _, _| island.panel_size());
    assert_eq!((panel.width, panel.height), (600.0, 240.0));
}

#[gpui::test]
fn resizing_a_page_changes_only_its_size_and_releasing_keeps_it_open(cx: &mut TestAppContext) {
    let mut desktop = desktop(cx);
    desktop.unfold();
    desktop.move_to((1355, 130));
    desktop.down((1355, 130));
    assert!(!desktop.bench.ask(|island, _, _| island.resizing()));
    desktop.up();
    desktop.move_to((1355, 130));
    desktop.bench.wait(200);
    desktop.down((1355, 130));
    desktop.carry((1415, 130));
    desktop.up();
    desktop.bench.wait(1_000);
    assert_eq!(desktop.bench.face(), Face::Panel);
    let width = |desktop: &mut Desktop<'_>| desktop.bench.ask(|island, _, _| island.panel_size().width);
    assert_eq!(width(&mut desktop), 920.0);
    assert_eq!(desktop.bench.host.sizes.take(), [crate::SizeChange::Page(
        "a".into(), app_shell_core::pages::size::PanelSize { width: 920.0, height: 320.0 }
    )]);
    desktop.bench.ask(|island, window, cx| island.go("b", window, cx));
    assert_eq!(width(&mut desktop), 800.0);
    desktop.bench.ask(|island, window, cx| island.go("a", window, cx));
    assert_eq!(width(&mut desktop), 920.0);
}

#[gpui::test]
fn returning_to_the_start_keeps_shared_and_per_page_sizes(cx: &mut TestAppContext) {
    use app_shell_core::pages::size::PanelSize;

    for (shared, fixed) in [(false, false), (false, true), (true, false), (true, true)] {
        let mut settings = IslandSettings { same_size_everywhere: shared, ..crate::tests::plain() };
        let key = if shared { "a" } else { "b" };
        if fixed {
            settings.page_sizes.insert(key.into(), PanelSize { width: 822.0, height: 320.0 });
        }
        let kept = settings.page_sizes.clone();
        let mut desktop = desktop_with(cx, settings, None);
        desktop.unfold();
        desktop.bench.ask(|island, window, cx| island.go("b", window, cx));
        desktop.bench.wait(1_000);
        let start = (960, 315);
        desktop.down(start);
        desktop.carry((980, 315));
        assert_eq!(desktop.bench.ask(|i, _, _| i.panel_size().width), if fixed { 862.0 } else { 840.0 });
        if shared {
            desktop.cursor.set(Spot { x: start.0, y: start.1 });
        } else {
            desktop.carry(if fixed { start } else { (963, 315) });
        }
        desktop.up();
        assert_eq!(desktop.bench.ask(|i, _, _| i.settings().page_sizes.clone()), kept);
        assert!(desktop.bench.host.sizes.borrow().is_empty());
        desktop.down(start);
        desktop.carry((990, 315));
        desktop.carry(start);
        desktop.cursor.set(Spot { x: 980, y: 315 });
        desktop.up();
        assert_eq!(desktop.bench.host.sizes.take().len(), 1);
        assert_eq!(desktop.bench.ask(|i, _, _| i.panel_size().width), if fixed { 862.0 } else { 840.0 });
    }
}

#[gpui::test]
fn waiting_over_the_arrows_and_bottom_tabs_still_turns_pages(cx: &mut TestAppContext) {
    let bottom = Position { edge: Some(Edge::Bottom), ..Position::at(550, 580) };
    let mut desktop = desktop_with(cx, crate::tests::plain(), Some(bottom));
    desktop.unfold();
    let (left, top, right, _) = desktop.shown();
    for (x, y, page) in [
        (right - 8.0, 179, "b"),
        (left + 8.0, 179, "a"),
        (right - 2.0, 179, "b"),
        (left + 24.0, 18, "a"),
    ] {
        let at = (x as i32, top as i32 + y);
        desktop.move_to(at);
        desktop.bench.wait(200);
        desktop.down(at);
        desktop.up();
        assert_eq!(desktop.bench.active().as_deref(), Some(page));
    }
    assert!(desktop.bench.host.sizes.borrow().is_empty());
}

#[gpui::test]
fn only_the_drawn_middle_grip_resizes_and_it_saves_once_on_release(cx: &mut TestAppContext) {
    use app_shell_core::pages::size::PanelSize;

    let bottom = Position { edge: Some(Edge::Bottom), ..Position::at(550, 580) };
    for (position, expanded_scale, start, content, step) in [
        (None, 1.0, 315, 5, 40_i32),
        (Some(bottom), 1.0, 725, 1035, -40),
        (None, 0.75, 235, 270, 30),
    ] {
        let settings = IslandSettings { collapsed_scale: 1.25, expanded_scale, ..crate::tests::plain() };
        let mut desktop = desktop_with(cx, settings, position);
        desktop.unfold();
        let before = desktop.shown();
        desktop.down((960, start));
        desktop.up();
        desktop.down((960, start));
        desktop.carry((960, start + step.signum()));
        desktop.up();
        assert!(desktop.bench.host.sizes.borrow().is_empty());

        desktop.down((960, start));
        desktop.carry((960, start + step));
        let halfway = desktop.shown();
        assert_eq!(halfway.3 - halfway.1, 360.0 * expanded_scale);
        desktop.carry((960, start + 2 * step));
        assert!(desktop.bench.host.sizes.borrow().is_empty());
        desktop.up();
        let after = desktop.shown();
        if step > 0 {
            assert_eq!((halfway.1, after.1), (before.1, before.1));
        } else {
            assert_eq!((halfway.3, after.3), (before.3, before.3));
        }
        assert_eq!(desktop.bench.face(), Face::Panel);
        assert_eq!(desktop.bench.host.sizes.take(), [crate::SizeChange::Page(
            "a".into(), PanelSize { width: 800.0, height: 400.0 }
        )]);
        desktop.down((960, content));
        assert!(!desktop.bench.ask(|island, _, _| island.resizing()));
        desktop.carry((960, content + step));
        desktop.up();
        assert!(desktop.bench.host.sizes.borrow().is_empty());
    }
}

#[gpui::test]
fn the_wall_corner_leaves_the_page_alone_and_the_outer_corner_grows_away_from_it(
    cx: &mut TestAppContext,
) {
    let mut desktop = desktop_with(cx, crate::tests::plain(), Some(Position {
        edge: Some(Edge::Left),
        along: Some(0.5),
        ..Position::at(0, 500)
    }));
    desktop.unfold();
    let before = desktop.shown();
    let x = before.2 as i32 - 5;
    let y = before.3 as i32 - 5;
    desktop.down((x, y));
    desktop.carry((x + 80, y + 80));
    desktop.up();
    let after = desktop.shown();
    assert_eq!(after.0, before.0);
    assert_eq!(after.2 - before.2, 80.0);
    assert_eq!(before.1 + before.3, after.1 + after.3);
    assert_eq!(after.3 - after.1, 400.0);
    assert_eq!(desktop.bench.host.sizes.take().len(), 1);
    let x = after.0 as i32 + 18;
    for y in [after.3 as i32 - 14, after.1 as i32 + 14] {
        desktop.down((x, y));
        assert!(!desktop.bench.ask(|island, _, _| island.resizing()));
        desktop.carry((x + 40, y + 40));
        desktop.up();
    }
    assert!(desktop.bench.host.sizes.borrow().is_empty());
}

#[gpui::test]
fn simulated_camera_tucks_to_six_and_a_pill_has_a_gap(cx: &mut TestAppContext) {
    use app_shell_core::settings::IslandForm;
    let mut desktop = desktop(cx);
    desktop.bench.ask(|island, window, cx| {
        island.set_settings(IslandSettings { form: IslandForm::Notch, ..crate::tests::plain() }, cx);
        island.tuck_away(window, cx);
    });
    desktop.bench.wait(1_000);
    let strip = desktop.shown();
    assert_eq!((strip.1, strip.3), (0.0, 6.0));
    desktop.bench.ask(|island, window, cx| {
        island.bring_out(window, cx);
        island.set_settings(IslandSettings { form: IslandForm::Pill, ..crate::tests::plain() }, cx);
    });
    desktop.bench.wait(1_000);
    assert_eq!(desktop.middle_and_top(), (MIDDLE, 10.0));
}

#[gpui::test]
fn moving_horizontally_to_a_scaled_screen_uses_its_outer_edge(cx: &mut TestAppContext) {
    let settings = IslandSettings { collapsed_scale: 1.25, expanded_scale: 0.75, ..crate::tests::plain() };
    let mut desktop = desktop_with(cx, settings, None);
    desktop.screens.borrow_mut().push(Screen {
        area: Area::new(1920, 0, 2880, 1620),
        work: Area::new(1920, 0, 2880, 1560),
        scale: 1.5,
        ..screen("right", 1920, false)
    });
    desktop.drag((960, 10), (4740, 760));
    let (edge, width) = desktop.bench.ask(|island, _, _| (island.beside_wings().0, island.bar_size().0));
    assert_eq!(edge, Some(Edge::Right));
    assert_eq!(width, 55.0);
    desktop.unfold();
    let panel = desktop.bench.ask(|island, _, _| island.panel_size());
    assert_eq!((panel.width, panel.height), (600.0, 240.0));
}
