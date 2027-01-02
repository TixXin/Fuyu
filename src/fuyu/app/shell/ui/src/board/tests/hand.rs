use app_shell_core::board::layout::Setting;
use gpui::{Modifiers, MouseButton, TestAppContext, point, px};

use super::{Bench, BoardDeed, STEP, bench};

const THREE: &[(&str, &str)] = &[("a", "s"), ("b", "s"), ("c", "s")];

fn cell(bench: &mut Bench, column: f32, row: f32) -> gpui::Point<gpui::Pixels> {
    let (scale, margin) = bench.ask(|board, _| (board.grid().scale as f32, board.margin() as f32));
    point(
        px(margin + (column * STEP + 60.0) * scale),
        px((row * STEP + 60.0) * scale),
    )
}

#[gpui::test]
fn a_widget_dragged_past_the_others_goes_last_and_is_saved_once(cx: &mut TestAppContext) {
    let mut bench = bench(cx, THREE);
    bench.edit();
    bench.deeds();
    let (from, to) = (cell(&mut bench, 0.0, 0.0), cell(&mut bench, 3.0, 0.0));
    bench.down(from);
    bench.drag_to(to);
    assert_eq!(bench.order(), "abc");
    bench.up(to);
    assert_eq!(bench.order(), "bca");
    assert_eq!(bench.saved().len(), 1);
    assert_eq!(bench.here().as_deref(), Some("a"));
}

#[gpui::test]
fn undoing_a_drop_returns_to_the_dragged_copy_on_a_still_existing_page(cx: &mut TestAppContext) {
    let items = &[("a", "s"), ("a", "s"), ("c", "s"), ("d", "s")];
    let mut bench = bench(cx, items);
    let mut original = super::layout(items);
    original.items[2].new_page = true;
    bench.ask(|board, cx| board.set_layout(original.clone(), cx));
    bench.edit();
    let from = cell(&mut bench, 0.0, 1.0);
    let to = cell(&mut bench, 3.0, 0.0);
    bench.down(from);
    bench.drag_to(to);
    bench.keys("2");
    assert_eq!(bench.page(), 1);
    bench.up(to);
    assert_eq!(bench.ask(|board, _| board.pages()), 2);
    let mut moved = original.clone();
    moved.items[1..].rotate_left(1);
    assert_eq!(bench.saved(), [moved]);
    bench.keys("secondary-z");
    assert_eq!(bench.page(), 0);
    assert_eq!(bench.ask(|board, _| board.pages()), 2);
    assert_eq!(bench.ask(|board, _| board.at.clone()).as_deref(), Some("2"));
    let deeds = bench.deeds();
    let [BoardDeed::Changed(saved), BoardDeed::Showing(shown)] = deeds.as_slice() else {
        panic!("{deeds:?}");
    };
    assert_eq!(saved, &original);
    let ids: Vec<_> = shown.iter().map(|piece| piece.id.as_ref()).collect();
    assert_eq!(ids, ["1", "2"]);
    bench.keys("up");
    assert_eq!(bench.ask(|board, _| board.at.clone()).as_deref(), Some("1"));
    assert!(bench.deeds().is_empty());
}

#[gpui::test]
fn settings_arriving_during_a_drag_survive_drop_undo_and_escape(cx: &mut TestAppContext) {
    cx.update(|cx| cx.set_reduce_motion(true));
    let copies = &[("a", "s"), ("a", "s"), ("c", "s")];
    let mut bench = bench(cx, copies);
    bench.edit();
    bench.deeds();
    let (from, to) = (cell(&mut bench, 0.0, 0.0), cell(&mut bench, 3.0, 0.0));
    let mut expected = super::layout(copies);
    for (revision, first, second) in [(1, "Oslo", "Tokyo"), (2, "Rome", "Kyoto")] {
        bench.down(from);
        bench.drag_to(to);
        for (index, city) in [first, second].into_iter().enumerate() {
            let item = &mut expected.items[index];
            item.settings = [("city".into(), Setting::Text(city.into()))].into();
            item.revision = revision;
            bench.ask(|board, cx| board.set_layout(expected.clone(), cx));
        }
        assert!(bench.deeds().is_empty());
        if revision == 1 {
            bench.up(to);
            let mut moved = expected.clone();
            moved.items.rotate_left(1);
            assert_eq!(bench.saved(), [moved]);
            bench.keys("secondary-z");
            assert_eq!(bench.saved(), [expected.clone()]);
        } else {
            bench.keys("escape");
            bench.up(to);
            assert!(bench.deeds().is_empty());
            assert!(bench.ask(|board, _| board.is_editing()));
        }
        assert_eq!(bench.ask(|board, _| board.layout().clone()), expected);
    }
}

#[gpui::test]
fn replacing_a_carried_widget_cancels_the_drop(cx: &mut TestAppContext) {
    let mut bench = bench(cx, THREE);
    bench.edit();
    let (from, to) = (cell(&mut bench, 0.0, 0.0), cell(&mut bench, 3.0, 0.0));
    bench.down(from);
    bench.drag_to(to);
    let mut replaced = super::layout(THREE);
    replaced.items[0].plugin = "other".into();
    bench.ask(|board, cx| board.set_layout(replaced.clone(), cx));
    bench.deeds();
    bench.up(to);
    assert!(bench.deeds().is_empty());
    assert_eq!(bench.ask(|board, _| board.layout().clone()), replaced);
}

#[gpui::test]
fn the_others_make_room_while_a_widget_is_over_them(cx: &mut TestAppContext) {
    let mut bench = bench(cx, THREE);
    bench.edit();
    let (from, to) = (cell(&mut bench, 1.0, 0.0), cell(&mut bench, 0.0, 0.0));
    let before = bench.middle("The a, 1 of 3, 1 by 1");
    bench.down(from);
    bench.drag_to(to - point(px(20.0), px(0.0)));
    bench.wait(1000);
    let after = bench.middle("The a, 2 of 3, 1 by 1");
    assert!(after.y > before.y + px(80.0), "{before:?} {after:?}");
}

#[gpui::test]
fn escape_puts_a_carried_widget_back_and_keeps_editing(cx: &mut TestAppContext) {
    let mut bench = bench(cx, THREE);
    bench.edit();
    bench.deeds();
    let (from, to) = (cell(&mut bench, 0.0, 0.0), cell(&mut bench, 3.0, 0.0));
    bench.down(from);
    bench.drag_to(to);
    bench.keys("escape");
    bench.up(to);
    assert_eq!(bench.order(), "abc");
    assert!(bench.saved().is_empty());
    assert!(bench.ask(|board, _| board.is_editing()));
}

#[gpui::test]
fn a_press_without_a_drag_steps_to_the_next_size(cx: &mut TestAppContext) {
    let mut bench = bench(cx, THREE);
    bench.edit();
    let at = cell(&mut bench, 1.0, 0.0);
    bench.down(at);
    bench.drag_to(at + point(px(2.0), px(1.0)));
    bench.up(at);
    assert_eq!((bench.order(), bench.sizes()), ("abc".into(), "ssm".into()));
}

#[gpui::test]
fn holding_a_widget_still_starts_editing_with_it_in_hand(cx: &mut TestAppContext) {
    let mut bench = bench(cx, THREE);
    let from = cell(&mut bench, 0.0, 0.0);
    bench.down(from);
    bench.wait(499);
    assert!(!bench.ask(|board, _| board.is_editing()));
    bench.wait(2);
    assert!(bench.ask(|board, _| board.is_editing()));
    let to = cell(&mut bench, 3.0, 0.0);
    bench.drag_to(to);
    bench.up(to);
    assert_eq!(bench.order(), "bca");
    assert!(bench.presses().is_empty());
}

#[gpui::test]
fn a_short_press_or_a_moving_one_does_not_start_editing(cx: &mut TestAppContext) {
    let mut bench = bench(cx, THREE);
    let from = cell(&mut bench, 0.0, 0.0);
    bench.down(from);
    bench.wait(100);
    bench.up(from);
    bench.down(from);
    bench.drag_to(from + point(px(9.0), px(0.0)));
    bench.wait(2000);
    bench.up(from);
    assert!(!bench.ask(|board, _| board.is_editing()));
}

#[gpui::test]
fn resting_at_the_edge_turns_to_a_new_page_and_drops_the_widget_there(cx: &mut TestAppContext) {
    let mut bench = bench(cx, THREE);
    bench.edit();
    let from = cell(&mut bench, 0.0, 0.0);
    bench.down(from);
    bench.drag_to(point(px(400.0), px(60.0)));
    bench.wait(1000);
    bench.drag_to(point(px(745.0), px(60.0)));
    bench.wait(300);
    assert_eq!(bench.page(), 0);
    bench.wait(200);
    assert_eq!(bench.page(), 1);
    bench.wait(5000);
    assert_eq!(bench.page(), 1);
    bench.up(point(px(745.0), px(60.0)));
    assert_eq!((bench.page(), bench.order()), (1, "bca".into()));
    assert_eq!(bench.ask(|board, _| board.pages()), 2);
}

#[gpui::test]
fn the_page_can_be_turned_from_the_keyboard_with_a_widget_in_hand(cx: &mut TestAppContext) {
    let mut bench = bench(cx, THREE);
    bench.edit();
    let from = cell(&mut bench, 0.0, 0.0);
    let away = from + point(px(200.0), px(0.0));
    bench.down(from);
    bench.drag_to(away);
    bench.keys("right right");
    assert_eq!(bench.page(), 1);
    bench.keys("1");
    assert_eq!(bench.page(), 0);
    bench.keys("escape");
    assert_eq!(bench.order(), "abc");
}

#[gpui::test]
fn a_button_let_go_outside_the_window_drops_nothing(cx: &mut TestAppContext) {
    let mut bench = bench(cx, THREE);
    bench.edit();
    bench.deeds();
    let (from, to) = (cell(&mut bench, 0.0, 0.0), cell(&mut bench, 3.0, 0.0));
    bench.down(from);
    bench.drag_to(to);
    bench.cx.simulate_mouse_move(to, None, Modifiers::default());
    bench.redraw();
    assert_eq!(bench.order(), "abc");
    assert!(bench.saved().is_empty());
}

#[gpui::test]
fn the_right_button_opens_the_menu_and_editing_starts_from_it(cx: &mut TestAppContext) {
    let mut bench = bench(cx, THREE);
    let at = cell(&mut bench, 0.0, 0.0);
    bench
        .cx
        .simulate_mouse_down(at, MouseButton::Right, Modifiers::default());
    bench
        .cx
        .simulate_mouse_up(at, MouseButton::Right, Modifiers::default());
    bench.redraw();
    assert!(!bench.shows("Remove"));
    bench.press("Edit layout");
    assert!(bench.ask(|board, _| board.is_editing()));
}

#[gpui::test]
fn the_wheel_turns_pages_over_widgets_that_are_being_edited(cx: &mut TestAppContext) {
    let mut bench = bench(cx, &[("a", "w"), ("b", "w"), ("c", "l")]);
    bench.edit();
    bench.wheel(120.0);
    assert_eq!(bench.page(), 0);
    bench.keys("end alt-pagedown pageup");
    assert_eq!(bench.page(), 0);
    bench.wheel(120.0);
    assert_eq!(bench.page(), 1);
}

#[gpui::test]
fn a_click_on_a_widget_being_edited_brings_the_keyboard_to_the_board(cx: &mut TestAppContext) {
    let mut bench = bench(cx, THREE);
    bench.ask(|board, cx| board.edit(true, cx));
    let at = cell(&mut bench, 1.0, 0.0);
    bench.down(at);
    bench.up(at);
    bench.keys("delete");
    assert_eq!(bench.order(), "ab");
}

#[gpui::test]
fn a_widget_from_the_hidden_row_of_a_low_board_can_be_dragged_up(cx: &mut TestAppContext) {
    let mut bench = bench(cx, &[("a", "l"), ("b", "s"), ("c", "s"), ("d", "s")]);
    bench.ask(|board, cx| board.set_room(gpui::size(560.0, 190.0), cx));
    bench.edit();
    bench.wheel(400.0);
    let from = bench.middle("The c, 3 of 4, 1 by 1");
    bench.down(from);
    let to = point(from.x - px(20.0), px(40.0));
    bench.drag_to(to);
    bench.wheel(-400.0);
    bench.up(to);
    assert_eq!(bench.order(), "acbd");
}

#[gpui::test]
fn clicking_another_widget_to_dismiss_a_menu_does_not_resize_it(cx: &mut TestAppContext) {
    let items = &[("a", "s"), ("b", "s"), ("c", "s"), ("d", "m"), ("e", "l"), ("a", "l")];
    let mut bench = bench(cx, items);
    bench.edit();
    bench.deeds();
    let first = cell(&mut bench, 0.0, 0.0);
    let far = cell(&mut bench, 4.0, 0.5);
    bench
        .cx
        .simulate_mouse_down(first, MouseButton::Right, Modifiers::default());
    bench
        .cx
        .simulate_mouse_up(first, MouseButton::Right, Modifiers::default());
    bench.redraw();
    assert!(bench.shows("Remove"));
    bench.wheel(120.0);
    assert_eq!(bench.page(), 0);
    bench.down(far);
    bench.up(far);
    assert!(!bench.shows("Remove"));
    assert_eq!(bench.sizes(), "sssmll");
    assert!(bench.saved().is_empty());
    bench.down(far);
    bench.up(far);
    assert_eq!(bench.sizes(), "sssmwl");
    bench.deeds();
    let to = cell(&mut bench, 3.0, 0.0);
    bench.down(first);
    bench.drag_to(to);
    assert!(bench.ask(|board, _| board.hand.carried().is_some()));
    bench
        .cx
        .simulate_mouse_down(point(px(750.0), px(10.0)), MouseButton::Right, Modifiers::default());
    bench
        .cx
        .simulate_mouse_up(point(px(750.0), px(10.0)), MouseButton::Right, Modifiers::default());
    bench.redraw();
    assert!(bench.ask(|board, _| board.hand.carried().is_none()));
    bench.up(to);
    assert!(bench.saved().is_empty());
}

#[gpui::test]
fn deactivating_or_hiding_during_a_hold_cancels_entering_edit_mode(cx: &mut TestAppContext) {
    let mut bench = bench(cx, THREE);
    let from = cell(&mut bench, 0.0, 0.0);
    bench.cx.update(|window, _| window.activate_window());
    bench.down(from);
    bench.wait(200);
    bench.cx.deactivate_window();
    bench.redraw();
    bench.wait(500);
    assert!(!bench.ask(|board, _| board.is_editing()));
    assert!(bench.ask(|board, _| board.hand.carried().is_none()));

    bench.cx.update(|window, _| window.activate_window());
    bench.down(from);
    bench.wait(200);
    bench.ask(|board, cx| {
        board.set_shown(false, cx);
        board.set_shown(true, cx);
    });
    bench.wait(500);
    assert!(!bench.ask(|board, _| board.is_editing()));
    assert!(bench.ask(|board, _| board.hand.carried().is_none()));
}

#[gpui::test]
fn holding_a_widget_focuses_the_board_for_drag_keys_and_undo(cx: &mut TestAppContext) {
    let mut bench = bench(cx, THREE);
    let from = cell(&mut bench, 0.0, 0.0);
    bench.down(from);
    bench.wait(510);
    assert!(bench.ask(|board, _| board.is_editing()));
    assert!(bench.cx.update(|window, cx| bench.board.read(cx).focus.is_focused(window)));
    bench.keys("right");
    assert_eq!(bench.page(), 1);
    bench.keys("escape");
    bench.up(from);
    assert!(bench.ask(|board, _| board.is_editing()));
    assert_eq!(bench.page(), 0);
    assert_eq!(bench.order(), "abc");
    bench.keys("space");
    assert_eq!(bench.sizes(), "mss");
    bench.keys("secondary-z");
    assert_eq!(bench.sizes(), "sss");
}

#[gpui::test]
fn editing_wheel_creates_a_second_page_while_dragging(cx: &mut TestAppContext) {
    let mut bench = bench(cx, THREE);
    bench.edit();
    let from = cell(&mut bench, 0.0, 0.0);
    let away = from + point(px(200.0), px(0.0));
    bench.down(from);
    bench.drag_to(away);
    bench.wheel(120.0);
    assert_eq!(bench.page(), 1);
    bench.up(away);
    assert_eq!((bench.page(), bench.order()), (1, "bca".into()));
    assert_eq!(bench.ask(|board, _| board.pages()), 2);
}

#[gpui::test]
fn editing_stops_horizontal_swipes_from_bubbling_out_of_single_page_board(
    cx: &mut TestAppContext,
) {
    use gpui::{AppContext, InteractiveElement, IntoElement, ParentElement, Render, Styled};

    struct Outer {
        board: gpui::Entity<crate::board::Board>,
        bubbled: std::rc::Rc<std::cell::Cell<usize>>,
    }

    impl Render for Outer {
        fn render(
            &mut self,
            _: &mut gpui::Window,
            _: &mut gpui::Context<Self>,
        ) -> impl IntoElement {
            let bubbled = std::rc::Rc::clone(&self.bubbled);
            gpui::div()
                .size_full()
                .on_scroll(move |_: &gpui::ScrollEvent, _, _| {
                    bubbled.set(bubbled.get() + 1);
                })
                .child(self.board.clone())
        }
    }

    cx.update(|cx| {
        app_kit::install(
            app_kit::Theme::new(&app_kit::Spec {
                lang: app_kit::Lang::En,
                ..app_kit::Spec::default()
            }),
            cx,
        );
    });
    let bubbled = std::rc::Rc::new(std::cell::Cell::new(0));
    let seen = std::rc::Rc::clone(&bubbled);
    let (outer, view) = cx.add_window_view(move |window, cx| {
        let host = std::rc::Rc::new(super::Told::default());
        let board = cx.new(|cx| {
            let mut board = crate::board::Board::new(host, super::layout(THREE), window, cx);
            board.set_room(gpui::size(760.0, 250.0), cx);
            board.set_kinds(["a", "b", "c"].map(|name| super::kind(name, &["s"])).into(), cx);
            board.edit(true, cx);
            board
        });
        Outer { board, bubbled: seen }
    });
    view.simulate_resize(gpui::size(px(1000.0), px(700.0)));
    view.run_until_parked();
    view.update(|window, _| window.refresh());
    let swipe = gpui::ScrollEvent {
        position: point(px(300.0), px(100.0)),
        delta: gpui::ScrollDelta::Pixels(point(px(-120.0), px(0.0))),
        ..gpui::ScrollEvent::default()
    };
    view.simulate_event(swipe.clone());
    view.run_until_parked();
    assert_eq!(bubbled.get(), 0);
    let board = outer.read_with(view, |outer, _| outer.board.clone());
    view.update(|_, cx| board.update(cx, |board, cx| board.edit(false, cx)));
    view.update(|window, _| window.refresh());
    view.simulate_event(swipe);
    view.run_until_parked();
    assert_eq!(bubbled.get(), 1);
}

#[gpui::test]
fn cross_page_drop_lands_on_turned_page_outside_grid_and_after_scrolling(
    cx: &mut TestAppContext,
) {
    let mut bench = bench(cx, THREE);
    bench.edit();
    let from = cell(&mut bench, 0.0, 0.0);
    let outside = point(px(900.0), px(60.0));
    bench.down(from);
    bench.drag_to(outside);
    bench.keys("right");
    assert_eq!(bench.page(), 1);
    bench.up(outside);
    assert_eq!((bench.page(), bench.order()), (1, "bca".into()));
    assert_eq!(bench.ask(|board, _| board.pages()), 2);

    let items = &[
        ("a", "l"),
        ("b", "s"),
        ("c", "s"),
        ("d", "s"),
        ("e", "l"),
        ("d", "m"),
        ("e", "s"),
    ];
    let mut two = super::layout(items);
    two.items[4].new_page = true;
    bench.ask(|board, cx| {
        board.set_layout(two, cx);
        board.set_room(gpui::size(560.0, 190.0), cx);
        board.turn_to(0, cx);
    });
    bench.wheel(400.0);
    assert!(bench.ask(|board, _| board.down > 50.0));
    let bottom = bench.middle("The c, 3 of 7, 1 by 1");
    let edge = point(px(548.0), px(36.0));
    bench.down(bottom);
    bench.drag_to(point(px(300.0), px(36.0)));
    bench.wait(1000);
    bench.drag_to(edge);
    bench.wait(500);
    assert_eq!(bench.page(), 1);
    assert_eq!(bench.ask(|board, _| board.down), 0.0);
    let inside = cell(&mut bench, 3.0, 0.0);
    bench.drag_to(inside);
    bench.up(inside);
    assert_eq!(bench.order(), "abdedce");
}

#[gpui::test]
fn pressing_or_dragging_the_top_title_pill_resizes_and_moves_the_widget(cx: &mut TestAppContext) {
    let mut bench = bench(cx, THREE);
    bench.edit();
    let margin = bench.ask(|board, _| board.margin() as f32);
    let title = point(px(margin + 24.0), px(14.0));
    bench.down(title);
    bench.up(title);
    assert_eq!(bench.sizes(), "mss");
    let to = cell(&mut bench, 3.0, 0.0);
    bench.down(title);
    bench.drag_to(to);
    bench.up(to);
    assert_eq!(bench.order(), "bca");
    bench
        .cx
        .simulate_mouse_down(title, MouseButton::Right, Modifiers::default());
    bench
        .cx
        .simulate_mouse_up(title, MouseButton::Right, Modifiers::default());
    bench.redraw();
    assert!(bench.shows("Remove"));
}
