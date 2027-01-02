use app_kit::{Lang, Theme};
use gpui::{
    AppContext, Entity, Focusable, Modifiers, MouseButton, ParentElement, Pixels, Point, Render,
    Role, Styled, TestAppContext, VisualTestContext, Window, div, point, px, size,
};

use super::{Told, kind, layout};
use crate::board::Board;

struct HostedBoard {
    board: Entity<Board>,
    input: Entity<app_kit::input::Input>,
}

impl Render for HostedBoard {
    fn render(&mut self, _: &mut Window, cx: &mut gpui::Context<Self>) -> impl gpui::IntoElement {
        let board = self.board.clone();
        let adjust = app_kit::button::Button::new("adjust", "Adjust layout").on_press(move |_, cx| {
            board.update(cx, |board, cx| board.edit(true, cx));
        });
        app_kit::stage(
            Theme::of(cx),
            div()
                .size_full()
                .flex()
                .flex_col()
                .child(div().flex().child(adjust).child(self.input.clone()))
                .child(self.board.clone()),
        )
    }
}

fn hosted_board<'a>(
    cx: &'a mut TestAppContext,
    items: &[(&str, &str)],
) -> (Entity<HostedBoard>, &'a mut VisualTestContext) {
    cx.update(|cx| {
        app_kit::install(Theme::new(&app_kit::Spec { lang: Lang::En, ..Default::default() }), cx);
    });
    let layout = layout(items);
    let (hosted, view) = cx.add_window_view(move |window, cx| {
        let host = std::rc::Rc::new(Told::default());
        let board = cx.new(|cx| {
            let mut board = Board::new(host, layout, window, cx);
            board.set_room(size(760.0, 250.0), cx);
            board.set_kinds(["a", "b"].map(|name| kind(name, &["s", "m"])).into(), cx);
            board
        });
        let input = cx.new(|cx| {
            let spec = app_kit::input::InputSpec { name: "Search".into(), ..Default::default() };
            app_kit::input::Input::new(spec, window, cx)
        });
        let _ = board.focus_handle(cx);
        HostedBoard { board, input }
    });
    view.simulate_resize(size(px(1000.0), px(700.0)));
    view.simulate_accessibility_activation();
    view.executor().advance_clock(std::time::Duration::from_secs(1));
    view.run_until_parked();
    view.update(|window, _| window.refresh());
    view.run_until_parked();
    (hosted, view)
}

fn middle_node(view: &mut VisualTestContext, label: &str, role: Option<Role>) -> Point<Pixels> {
    view.update(|window, _| window.refresh());
    view.run_until_parked();
    view.update(|window, _| {
        let tree = window.last_a11y_tree_update().unwrap();
        let (_, node) = tree
            .nodes
            .iter()
            .find(|(_, node)| {
                node.label() == Some(label) && role.is_none_or(|role| node.role() == role)
            })
            .unwrap();
        let bounds = node.bounds().unwrap();
        let scale = f64::from(window.scale_factor());
        point(
            px(((bounds.x0 + bounds.x1) / 2.0 / scale) as f32),
            px(((bounds.y0 + bounds.y1) / 2.0 / scale) as f32),
        )
    })
}

#[gpui::test]
fn removing_from_the_context_menu_returns_focus_for_first_undo(cx: &mut TestAppContext) {
    let (hosted, view) = hosted_board(cx, &[("a", "m")]);
    let board = hosted.read_with(view, |hosted, _| hosted.board.clone());

    let adjust = middle_node(view, "Adjust layout", Some(Role::Button));
    view.simulate_click(adjust, Modifiers::default());
    view.run_until_parked();
    assert!(board.read_with(view, |board, _| board.is_editing()));
    assert!(!view.update(|window, cx| board.read(cx).focus.is_focused(window)));

    let card = middle_node(view, "The a, 1 of 1, 2 by 1", Some(Role::ListItem));
    view.simulate_mouse_down(card, MouseButton::Right, Modifiers::default());
    view.run_until_parked();
    let remove = middle_node(view, "Remove", Some(Role::MenuItem));
    view.simulate_click(remove, Modifiers::default());
    view.run_until_parked();
    assert!(board.read_with(view, |board, _| board.layout().items.is_empty()));
    assert!(view.update(|window, cx| board.read(cx).focus.is_focused(window)));

    view.simulate_keystrokes("secondary-z");
    view.executor().advance_clock(std::time::Duration::from_millis(200));
    view.run_until_parked();
    assert_eq!(board.read_with(view, |board, _| board.layout().items.len()), 1);

    view.update(|window, cx| window.blur(cx));
    view.run_until_parked();
    let card = middle_node(view, "The a, 1 of 1, 2 by 1", Some(Role::ListItem));
    view.simulate_mouse_down(card, MouseButton::Right, Modifiers::default());
    view.run_until_parked();
    let remove = middle_node(view, "Remove", Some(Role::MenuItem));
    view.simulate_click(remove, Modifiers::default());
    view.run_until_parked();
    assert!(board.read_with(view, |board, _| board.layout().items.is_empty()));
    view.simulate_keystrokes("secondary-z");
    view.executor().advance_clock(std::time::Duration::from_millis(200));
    view.run_until_parked();
    assert_eq!(board.read_with(view, |board, _| board.layout().items.len()), 1);
}

#[gpui::test]
fn removing_from_the_context_menu_does_not_steal_focus_from_an_input(cx: &mut TestAppContext) {
    let (hosted, view) = hosted_board(cx, &[("a", "m"), ("b", "m")]);
    let (board, input) =
        hosted.read_with(view, |hosted, _| (hosted.board.clone(), hosted.input.clone()));
    view.update(|_, cx| board.update(cx, |board, cx| board.edit(true, cx)));
    view.update(|window, cx| input.update(cx, |input, cx| input.focus(window, cx)));
    view.run_until_parked();
    assert!(view.update(|window, cx| input.focus_handle(cx).is_focused(window)));

    let card = middle_node(view, "The a, 1 of 2, 2 by 1", Some(Role::ListItem));
    view.simulate_mouse_down(card, MouseButton::Right, Modifiers::default());
    view.run_until_parked();
    let remove = middle_node(view, "Remove", Some(Role::MenuItem));
    view.simulate_click(remove, Modifiers::default());
    view.run_until_parked();
    assert_eq!(board.read_with(view, |board, _| board.layout().items.len()), 1);
    assert!(view.update(|window, cx| input.focus_handle(cx).is_focused(window)));
    assert!(!view.update(|window, cx| board.read(cx).focus.is_focused(window)));

    view.update(|window, cx| window.blur(cx));
    view.run_until_parked();
    let second = middle_node(view, "The b, 1 of 1, 2 by 1", Some(Role::ListItem));
    view.simulate_mouse_down(second, MouseButton::Right, Modifiers::default());
    view.run_until_parked();
    view.update(|window, cx| {
        input.update(cx, |input, cx| input.focus(window, cx));
        board.update(cx, |board, cx| board.picked(&"remove".into(), window, cx));
    });
    view.run_until_parked();
    assert!(board.read_with(view, |board, _| board.layout().items.is_empty()));
    assert!(view.update(|window, cx| input.focus_handle(cx).is_focused(window)));
    assert!(!view.update(|window, cx| board.read(cx).focus.is_focused(window)));
}
