use std::{cell::Cell, rc::Rc};

use app_kit::{
    DragOut,
    context_menu::{MenuButton, MenuGroup, MenuItem, MenuSpec},
    list::{List, ListSpec, Row, Ways},
};
use app_shell_core::open::session::OpenedBy;
use gpui::{
    AnyElement, App, AppContext, Context, DragMoveEvent, Entity, FileDropEvent, InteractiveElement,
    IntoElement, Modifiers, MouseButton, ParentElement, Pixels, Point, Render,
    StatefulInteractiveElement, Styled, TestAppContext, Window, div, point, px,
};

use super::{AWAY, Bench, bench, page};
use crate::Face;

const FAR: Point<Pixels> = point(px(-30.0), px(-30.0));

pub fn shelf(cx: &mut App) -> Entity<List> {
    let here = std::env::current_dir().expect("a folder");
    let spec = ListSpec {
        name: "files".into(),
        total: 1,
        ..ListSpec::default()
    };
    cx.new(|cx| {
        let mut list = List::new(spec, cx);
        let ways = Ways {
            files: Some(Rc::new(move |_, _, _| vec![(here.clone(), true)])),
            ..Ways::default()
        };
        list.set_ways(ways, cx);
        list.put_rows(0, vec![Row::new("notes", "notes")], cx);
        list
    })
}

pub type Pulled = Rc<Cell<Option<Point<Pixels>>>>;

struct Handle;

impl Render for Handle {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        div()
    }
}

pub fn pulled(at: &Pulled) -> AnyElement {
    let at = at.clone();
    div()
        .id("pulled")
        .size_full()
        .on_drag((), |(), _, _, cx| cx.new(|_| Handle))
        .on_drag_move(move |moved: &DragMoveEvent<()>, _, _| at.set(Some(moved.event.position)))
        .into_any_element()
}

pub fn low_menu() -> AnyElement {
    let spec = || {
        let item = |at: usize| MenuItem::new(format!("{at}"), format!("item {at}"));
        MenuSpec::new(
            "long menu",
            vec![MenuGroup::new((0..20).map(item).collect())],
        )
    };
    let button = MenuButton::new("low", move |_, _| spec()).name("low button");
    div()
        .size_full()
        .flex()
        .items_end()
        .child(button)
        .into_any_element()
}

fn opened<'a>(key: &'static str, cx: &'a mut TestAppContext) -> Bench<'a> {
    let mut bench = bench(cx);
    bench.ask(|island, window, cx| {
        island.set_pages(vec![page(key)], cx);
        island.open_at(Some(key), OpenedBy::Hover, window, cx);
    });
    bench.wait(1_000);
    bench
}

fn grab(bench: &mut Bench<'_>) {
    let (left, top, right, bottom) = bench.sides("notes").expect("the row is drawn");
    let middle = point(
        px(((left + right) / 2.0) as f32),
        px(((top + bottom) / 2.0) as f32),
    );
    bench.move_to(middle);
    bench
        .cx
        .simulate_mouse_down(middle, MouseButton::Left, Modifiers::default());
    carry(bench, middle + point(px(20.0), px(0.0)));
}

fn carry(bench: &mut Bench<'_>, to: Point<Pixels>) {
    bench
        .cx
        .simulate_mouse_move(to, MouseButton::Left, Modifiers::default());
    bench.wait(3_000);
}

#[gpui::test]
fn the_page_stays_while_its_file_is_carried_out_and_goes_when_it_landed(cx: &mut TestAppContext) {
    let mut bench = opened("shelf", cx);
    grab(&mut bench);
    carry(&mut bench, AWAY);
    assert_eq!(bench.face(), Face::Panel);
    carry(&mut bench, FAR);
    assert!(bench.cx.update(|_, cx| DragOut::is_on(cx)));
    assert_eq!(bench.face(), Face::Panel);
    bench.cx.simulate_event(FileDropEvent::Ended);
    bench.wait(3_000);
    assert_eq!(bench.face(), Face::Bar);
}

#[gpui::test]
fn a_file_beside_the_island_belongs_to_the_system_and_the_island_makes_way(
    cx: &mut TestAppContext,
) {
    let mut bench = opened("shelf", cx);
    grab(&mut bench);
    assert!(!bench.cx.update(|_, cx| DragOut::is_on(cx)));
    let inside = point(px(500.0), px(120.0));
    for (to, aside) in [(AWAY, true), (inside, false), (AWAY, true)] {
        let none = Modifiers::default();
        bench.cx.simulate_mouse_move(to, MouseButton::Left, none);
        assert!(bench.cx.update(|_, cx| DragOut::is_on(cx)));
        assert_eq!(bench.ask(|island, _, _| island.stands_aside()), aside);
        assert_eq!(bench.face(), Face::Panel);
    }
    bench.cx.simulate_event(FileDropEvent::Ended);
    bench.wait(3_000);
    assert!(!bench.ask(|island, _, _| island.stands_aside()));
    assert_eq!(bench.face(), Face::Bar);
}

#[gpui::test]
fn what_is_no_file_stays_where_the_pointer_is(cx: &mut TestAppContext) {
    let mut bench = opened("pull", cx);
    let none = Modifiers::default();
    let from = point(px(500.0), px(100.0));
    bench.move_to(from);
    bench.cx.simulate_mouse_down(from, MouseButton::Left, none);
    carry(&mut bench, from + point(px(20.0), px(0.0)));
    carry(&mut bench, AWAY);
    assert_eq!(bench.host.pulled.get(), Some(AWAY));
    assert!(!bench.ask(|island, _, _| island.stands_aside()));
}

#[gpui::test]
fn letting_a_file_go_beside_the_island_folds_it(cx: &mut TestAppContext) {
    let mut bench = opened("shelf", cx);
    grab(&mut bench);
    carry(&mut bench, AWAY);
    bench
        .cx
        .simulate_mouse_up(AWAY, MouseButton::Left, Modifiers::default());
    bench.wait(3_000);
    assert_eq!(bench.face(), Face::Bar);
}

#[gpui::test]
fn a_menu_stays_inside_the_island(cx: &mut TestAppContext) {
    let mut bench = opened("menu", cx);
    bench.press("low button");
    let island = bench.sides("浮屿").expect("the island is drawn");
    let menu = bench.sides("long menu").expect("the menu is open");
    assert!(
        menu.0 >= island.0 && menu.1 >= island.1,
        "{menu:?} {island:?}"
    );
    assert!(
        menu.2 <= island.2 && menu.3 <= island.3,
        "{menu:?} {island:?}"
    );
}
