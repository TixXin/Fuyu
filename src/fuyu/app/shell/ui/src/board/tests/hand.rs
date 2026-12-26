use gpui::{Modifiers, MouseButton, TestAppContext, point, px};

use super::{Bench, STEP, bench};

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
