use std::{cell::Cell, rc::Rc};

use app_kit::{Lang, Spec, Theme, button::Button, install, stage};
use gpui::{
    AppContext, Context, Entity, IntoElement, KeyUpEvent, Keystroke, Modifiers, MouseButton,
    ParentElement, Render, Role, Styled, TestAppContext, WeakEntity, Window, div, point, px, size,
};

use super::{Bench, Board, BoardDeed, Standing, Told, kind, layout};
use crate::board::welcome::{Inventory, Welcome};

struct Desk {
    real: Entity<Board>,
    picture: Option<WeakEntity<Board>>,
    open: bool,
    pressed: Rc<Cell<bool>>,
}

impl Render for Desk {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let picture = self
            .open
            .then(|| Board::picture_of(&self.real, size(760.0, 250.0), window, cx));
        self.picture = picture.as_ref().map(Entity::downgrade);
        let pressed = self.pressed.clone();
        let toggle = Button::new("toggle", "Open or close").on_press(move |_, _| pressed.set(true));
        let content = div().size_full().children(picture).child(toggle);
        stage(Theme::of(cx), content)
    }
}

fn desk<'a>(cx: &'a mut TestAppContext, items: &[(&str, &str)]) -> (Entity<Desk>, Bench<'a>) {
    cx.update(|cx| {
        let spec = Spec {
            lang: Lang::En,
            ..Spec::default()
        };
        install(Theme::new(&spec), cx);
    });
    let host = Rc::new(Told::default());
    let given = host.clone();
    let items = layout(items);
    let (desk, cx) = cx.add_window_view(move |window, cx| {
        let real = cx.new(|cx| {
            let mut board = Board::new(given, items, window, cx);
            board.set_shown(false, cx);
            board.set_room(size(760.0, 250.0), cx);
            let mut stuck = kind("b", &["s"]);
            stuck.standing = Standing::Stuck;
            board.set_kinds(vec![kind("a", &["s", "l"]), stuck], cx);
            board
        });
        Desk {
            real,
            picture: None,
            open: true,
            pressed: Rc::default(),
        }
    });
    cx.simulate_resize(size(px(800.0), px(400.0)));
    cx.simulate_accessibility_activation();
    let board = desk.read_with(cx, |desk, _| desk.real.clone());
    let mut bench = Bench { board, host, cx };
    bench.redraw();
    (desk, bench)
}

fn picture(desk: &Entity<Desk>, bench: &mut Bench<'_>) -> Entity<Board> {
    desk.read_with(bench.cx, |desk, _| {
        desk.picture.as_ref().unwrap().upgrade().unwrap()
    })
}

fn enter_setting(desk: &Entity<Desk>, bench: &mut Bench<'_>) {
    for key in ["tab", "shift-f10", "f2", "enter"] {
        bench.keys(key);
        let keystroke = Keystroke::parse(key).unwrap();
        bench.cx.simulate_event(KeyUpEvent { keystroke });
    }
    bench.redraw();
    assert!(desk.read_with(bench.cx, |desk, _| desk.pressed.get()));
}

#[gpui::test]
fn tab_and_enter_reach_the_setting_after_a_picture(cx: &mut TestAppContext) {
    let (desk, mut bench) = desk(cx, &[("a", "l"), ("a", "l"), ("b", "s"), ("gone", "l")]);
    assert!(bench.shows("inside 1") && bench.shows("inside 2"));
    let nodes = bench.nodes();
    assert!(nodes.iter().any(|node| {
        node.role() == Role::Button && node.label() == Some("Open or close")
    }));
    let at = point(px(100.0), px(100.0));
    bench.cx.simulate_click(at, Modifiers::default());
    bench.down(at);
    bench.wait(1000);
    bench.drag_to(point(px(440.0), px(120.0)));
    bench.up(point(px(440.0), px(120.0)));
    bench.cx
        .simulate_mouse_down(at, MouseButton::Right, Modifiers::default());
    bench.cx
        .simulate_mouse_up(at, MouseButton::Right, Modifiers::default());
    bench.wheel(120.0);
    enter_setting(&desk, &mut bench);
    let copy = picture(&desk, &mut bench);
    assert_eq!(copy.read_with(bench.cx, |board, _| board.page()), 0);
    assert!(bench.deeds().is_empty() && bench.presses().is_empty());
}

#[gpui::test]
fn stale_picks_and_deferred_messages_from_a_picture_never_reach_home(cx: &mut TestAppContext) {
    let (desk, mut bench) = desk(cx, &[]);
    enter_setting(&desk, &mut bench);
    let copy = picture(&desk, &mut bench);
    bench.cx.update(|window, cx| {
        copy.update(cx, |board, cx| {
            board.picked(&"add:5:makera".into(), window, cx);
            board.set_shown(true, cx);
            board.edit(true, cx);
            assert_eq!(board.add("maker", "a", None, cx), None);
            board.undo(cx);
            board.tell(BoardDeed::Retry { plugin: "maker".into() }, cx);
            board.tell(BoardDeed::Settings { id: "1".into() }, cx);
            board.tell(BoardDeed::Editing(true), cx);
            board.tell(BoardDeed::Showing(Vec::new()), cx);
            board.tell(BoardDeed::Changed(layout(&[("a", "s")])), cx);
            assert!(!board.is_editing() && board.layout().items.is_empty());
        });
    });
    bench.redraw();
    assert!(bench.deeds().is_empty());
    assert!(bench.order().is_empty());
    bench.ask(|board, cx| {
        board.set_shown(true, cx);
        board.edit(true, cx);
        board.add("maker", "a", None, cx);
    });
    let saved = bench.saved();
    assert_eq!(saved.len(), 1);
    let mirrored = copy.read_with(bench.cx, |board, _| board.layout().clone());
    assert_eq!(mirrored, saved[0]);
}

#[gpui::test]
fn recreated_pictures_follow_the_real_page_and_welcome_state(cx: &mut TestAppContext) {
    let (desk, mut bench) = desk(cx, &[]);
    bench.ask(|board, cx| {
        board.set_layout(layout(&[("a", "l"); 4]), cx);
        board.turn_to(1, cx);
    });
    let old = picture(&desk, &mut bench);
    let pages = |board: &Board, _: &gpui::App| (board.page(), board.pages());
    assert_eq!(old.read_with(bench.cx, pages), (1, 2));
    let previous = old.downgrade();
    drop(old);
    for open in [false, true] {
        bench.cx.update(|_, cx| {
            desk.update(cx, |desk, cx| {
                desk.open = open;
                cx.notify();
            });
        });
        bench.redraw();
    }
    let copy = picture(&desk, &mut bench);
    assert!(previous.upgrade().is_none());
    assert_eq!(copy.read_with(bench.cx, pages), (1, 2));
    bench.ask(|board, cx| {
        board.set_layout(layout(&[]), cx);
        board.set_kinds(Vec::new(), cx);
        board.on_welcome(|_| panic!("a picture called home"));
        board.inventory(Inventory::Disabled, true, cx);
        board.welcome(Welcome::Idle, cx);
    });
    assert_eq!(copy.read_with(bench.cx, pages), (0, 1));
    assert!(bench.shows("All plugins are off"));
    enter_setting(&desk, &mut bench);
    assert!(bench.deeds().is_empty());
}
