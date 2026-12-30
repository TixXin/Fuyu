use std::rc::Rc;

use app_kit::icon::IconSource;
use app_shell_core::{
    board::{layout::Layout, size::WidgetSize},
    open::session::OpenedBy,
};
use gpui::{
    AnyElement, App, AppContext as _, Focusable, IntoElement, Modifiers, MouseButton, MouseDownEvent,
    MouseUpEvent, TestAppContext, Window, div, point, px, size,
};

use super::{bench, page};
use crate::{
    Standing,
    board::{Board, BoardHost, Piece, WidgetKind},
};

struct Plain;

impl BoardHost for Plain {
    fn widget(&self, _: &Piece, _: &mut Window, _: &mut App) -> AnyElement {
        div().into_any_element()
    }
}

#[gpui::test]
fn keys_do_not_reach_the_home_cards_behind_the_size_menu(cx: &mut TestAppContext) {
    let mut bench = bench(cx);
    let mut layout = Layout::default();
    for _ in 0..3 {
        layout.add("maker", "a", WidgetSize::named("m").unwrap()).unwrap();
    }
    let board = bench.ask(|_, window, cx| cx.new(|cx| Board::new(Rc::new(Plain), layout, window, cx)));
    bench.ask(|_, _, cx| {
        board.update(cx, |board, cx| {
            board.set_room(size(524.0, 260.0), cx);
            board.set_kinds(
                vec![WidgetKind {
                    plugin: "maker".into(),
                    widget: "a".into(),
                    title: "a".into(),
                    maker: "Maker".into(),
                    icon: IconSource::Name("timer".into()),
                    sizes: WidgetSize::named("m").into_iter().collect(),
                    standing: Standing::Ready,
                    settings: false,
                }],
                cx,
            );
        });
    });
    *bench.host.board.borrow_mut() = Some(board.clone());
    bench.ask(|island, window, cx| {
        island.set_pages(vec![page("board")], cx);
        island.unfold(OpenedBy::Click, window, cx);
    });
    bench.wait(1_000);
    bench.ask(|_, window, cx| {
        board.update(cx, |board, cx| board.edit(true, cx));
        let focus = board.focus_handle(cx);
        window.focus(&focus, cx);
    });
    bench.wait(1_000);
    bench.keys("down");
    let at = point(px(500.0), px(10.0));
    bench.cx.simulate_event(MouseDownEvent {
        position: at,
        modifiers: Modifiers::default(),
        button: MouseButton::Right,
        click_count: 1,
        first_mouse: false,
    });
    bench.cx.simulate_event(MouseUpEvent {
        position: at,
        modifiers: Modifiers::default(),
        button: MouseButton::Right,
        click_count: 1,
    });
    bench.redraw();
    assert!(bench.shows("紧凑"));
    let count = |bench: &mut super::Bench<'_>| bench.cx.update(|_, cx| board.read(cx).layout().items.len());
    bench.keys("delete");
    bench.keys("backspace");
    assert_eq!(count(&mut bench), 3);
    bench.keys("escape");
    assert!(!bench.shows("紧凑"));
    bench.keys("delete");
    assert_eq!(count(&mut bench), 2);
}
