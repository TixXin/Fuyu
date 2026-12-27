use std::cell::RefCell;

use gpui::{Modifiers, MouseExitEvent, Pixels, Point, TestAppContext, VisualTestContext, point, px, size};

use super::*;
use crate::testing::{Log, Seen, show};

fn sample() -> OrderSpec {
    let mut spec = OrderSpec::new("顺序")
        .group("a", "左", vec![Row::new("rust", "时钟"), Row::new("fixed", "天气")])
        .group("b", "中", vec![])
        .group("c", "右", vec![Row::new("node", "时钟")]);
    spec.sources.insert("rust".into(), "Rust".into());
    spec.sources.insert("node".into(), "Node".into());
    spec.locked.insert("fixed".into());
    spec
}

fn drawn(cx: &mut TestAppContext) -> (Entity<GroupOrder>, Log<OrderEvent>, &mut VisualTestContext) {
    let kept = Rc::new(RefCell::new(None));
    let view = Rc::clone(&kept);
    let cx = show(cx, move |window, cx| {
        view.borrow_mut().get_or_insert_with(|| cx.new(|cx| GroupOrder::new(sample(), window, cx))).clone()
    });
    let order = kept.borrow().clone().expect("order is drawn");
    let log = Log::default();
    let events = log.clone();
    cx.update(|window, cx| {
        cx.subscribe(&order, move |_, event: &OrderEvent, _| events.add(event.clone())).detach();
        window.focus(&order.focus_handle(cx), cx);
    });
    cx.redraw();
    (order, log, cx)
}

fn to(group: &'static str, before: Option<&'static str>) -> Placement {
    Placement { id: "rust".into(), group: group.into(), before: before.map(Into::into) }
}

fn center(cx: &mut VisualTestContext, label: &str) -> Point<Pixels> {
    let bounds = cx.need(Role::ListItem, label).bounds().expect("row has bounds");
    let scale = cx.update(|window, _| f64::from(window.scale_factor()));
    point(px(((bounds.x0 + bounds.x1) / (2.0 * scale)) as f32), px(((bounds.y0 + bounds.y1) / (2.0 * scale)) as f32))
}

fn lift(cx: &mut VisualTestContext) -> Point<Pixels> {
    let start = center(cx, "时钟 · Rust，左，第 1 项，共 2 项");
    cx.simulate_mouse_down(start, MouseButton::Left, Modifiers::default());
    cx.simulate_mouse_move(start + point(px(8.0), px(0.0)), MouseButton::Left, Modifiers::default());
    start
}

#[gpui::test]
fn keyboard_follows_the_same_id_across_an_empty_group_and_locked_rows(cx: &mut TestAppContext) {
    let (_, log, cx) = drawn(cx);
    cx.keys("down alt-right up alt-down alt-right alt-right alt-up");
    assert_eq!(log.take(), [
        OrderEvent::Confirm(to("a", None)),
        OrderEvent::Confirm(to("b", None)),
        OrderEvent::Confirm(to("c", None)),
        OrderEvent::Confirm(to("c", Some("node"))),
    ]);
    cx.need(Role::ListItem, "时钟 · Rust，右，第 1 项，共 2 项");
    cx.need(Role::ListItem, "天气，左，第 1 项，共 1 项");
    cx.need(Role::ListItem, "时钟 · Node，右，第 2 项，共 2 项");
}

#[gpui::test]
fn a_wide_drop_previews_one_stable_gap_then_confirms_it_once(cx: &mut TestAppContext) {
    let (_, log, cx) = drawn(cx);
    cx.simulate_resize(size(px(720.0), px(400.0)));
    cx.redraw();
    let target = center(cx, "时钟 · Node，右，第 1 项，共 1 项");
    let start = lift(cx);
    assert!(target.x > start.x + px(300.0));
    for dy in [-8.0, -1.0, 1.0, -1.0] {
        cx.simulate_mouse_move(target + point(px(0.0), px(dy)), MouseButton::Left, Modifiers::default());
    }
    cx.redraw();
    assert_eq!(log.take(), [OrderEvent::Preview(to("c", Some("node")))]);
    cx.simulate_mouse_up(target, MouseButton::Left, Modifiers::default());
    cx.run_until_parked();
    assert_eq!(log.take(), [OrderEvent::Confirm(to("c", Some("node")))]);
}

#[gpui::test]
fn leaving_the_window_or_removing_the_source_cancels_and_ignores_a_late_release(cx: &mut TestAppContext) {
    for remove in [false, true] {
        let (order, log, cx) = drawn(cx);
        let target = center(cx, "中 · 拖到这里");
        lift(cx);
        cx.simulate_mouse_move(target, MouseButton::Left, Modifiers::default());
        cx.redraw();
        if remove {
            let spec = OrderSpec::new("顺序").group("b", "中", vec![Row::new("other", "新内容")]);
            cx.update(|window, cx| order.update(cx, |order, cx| order.respec(spec, window, cx)));
        } else {
            cx.simulate_event(MouseExitEvent { position: target, pressed_button: Some(MouseButton::Left), modifiers: Modifiers::default() });
        }
        cx.simulate_mouse_up(target, MouseButton::Left, Modifiers::default());
        cx.run_until_parked();
        assert_eq!(log.take(), [OrderEvent::Preview(to("b", None)), OrderEvent::Cancel(to("a", Some("fixed")))]);
        if remove {
            cx.need(Role::ListItem, "新内容，中，第 1 项，共 1 项");
        }
    }
}

#[gpui::test]
fn returning_home_or_pressing_escape_never_confirms(cx: &mut TestAppContext) {
    let (_, log, cx) = drawn(cx);
    let target = center(cx, "中 · 拖到这里");
    for escape in [false, true] {
        let start = lift(cx);
        cx.simulate_mouse_move(target, MouseButton::Left, Modifiers::default());
        if escape {
            cx.keys("escape");
        } else {
            cx.simulate_mouse_move(start, MouseButton::Left, Modifiers::default());
        }
        cx.simulate_mouse_up(start, MouseButton::Left, Modifiers::default());
        cx.run_until_parked();
        let events = log.take();
        assert_eq!(events.last(), Some(&OrderEvent::Cancel(to("a", Some("fixed")))));
        assert!(!events.iter().any(|event| matches!(event, OrderEvent::Confirm(_))));
    }
}

#[gpui::test]
fn a_release_after_focus_is_lost_cannot_commit_the_preview(cx: &mut TestAppContext) {
    let (_, log, cx) = drawn(cx);
    let target = center(cx, "中 · 拖到这里");
    lift(cx);
    cx.simulate_mouse_move(target, MouseButton::Left, Modifiers::default());
    cx.update(|window, cx| window.blur(cx));
    cx.redraw();
    cx.simulate_mouse_up(target, MouseButton::Left, Modifiers::default());
    cx.run_until_parked();
    assert_eq!(log.take(), [OrderEvent::Preview(to("b", None)), OrderEvent::Cancel(to("a", Some("fixed")))]);
}

#[gpui::test]
fn the_row_menu_moves_once_without_starting_a_drag(cx: &mut TestAppContext) {
    let (_, log, cx) = drawn(cx);
    cx.press(Role::Button, "更多 · 时钟 · Rust");
    cx.press(Role::MenuItem, "移到中");
    assert_eq!(log.take(), [OrderEvent::Confirm(to("b", None))]);
    cx.keys("alt-right");
    assert_eq!(log.take(), [OrderEvent::Confirm(to("c", None))]);
}
