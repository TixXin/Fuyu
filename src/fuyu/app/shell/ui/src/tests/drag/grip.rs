use app_shell_core::pages::size::PanelSize;
use gpui::{ScrollDelta, ScrollEvent, TestAppContext, point, px};

use super::{Desktop, Edge, IslandSettings, Position, desktop, desktop_with};
use crate::{SizeChange, tests::banner::{answers, approval}};

fn arrow(desk: &mut Desktop<'_>, label: &str) -> (i32, i32) {
    let (x, y) = desk.window();
    let (left, top, right, bottom) = desk.bench.sides(label).expect("page arrow");
    ((x + (left + right) / 2.0).round() as i32, (y + (top + bottom) / 2.0).round() as i32)
}

fn insert(desk: &mut Desktop<'_>) {
    desk.bench.ask(|island, window, cx| island.notify_user(approval("long"), window, cx));
}

#[gpui::test]
fn a_moved_arrow_leaves_no_width_grip_under_the_pointer(cx: &mut TestAppContext) {
    let bottom = Position { edge: Some(Edge::Bottom), ..Position::at(550, 580) };
    for (position, label, page, sign) in [
        (None, "上一页：page c", "c", -1),
        (Some(bottom), "下一页：page b", "b", 1),
    ] {
        let mut desk = desktop_with(cx, IslandSettings::default(), position);
        desk.unfold();
        if position.is_some() {
            insert(&mut desk);
            desk.bench.wait(600);
        }
        let old = arrow(&mut desk, label);
        desk.move_to(old);
        desk.bench.wait(200);
        if position.is_some() {
            desk.bench.ask(|island, window, cx| island.withdraw("a", "long", window, cx));
        } else {
            insert(&mut desk);
        }
        desk.bench.wait(600);
        let new = arrow(&mut desk, label);
        assert_eq!(new.0, old.0);
        assert!(new.1.abs_diff(old.1) > 28);
        desk.move_to(old);
        desk.bench.wait(200);
        desk.down(old);
        desk.up();
        desk.bench.wait(200);
        desk.down(old);
        desk.carry((old.0 + sign * 7, old.1));
        desk.up();
        assert_eq!(desk.bench.active().as_deref(), Some("a"));
        assert!(desk.bench.host.sizes.borrow().is_empty());
        assert!(answers(&desk.bench).is_empty());

        desk.move_to(new);
        desk.bench.wait(200);
        desk.down(new);
        desk.up();
        assert_eq!(desk.bench.active().as_deref(), Some(page));
        desk.bench.wait(600);
        desk.move_to(old);
        desk.bench.wait(100);
        desk.move_to(old);
        desk.bench.wait(90);
        desk.down(old);
        desk.carry((old.0 + sign * 24, old.1));
        desk.up();
        assert_eq!(desk.bench.host.sizes.take(), [SizeChange::Page(
            page.into(), PanelSize { width: 848.0, height: 320.0 }
        )]);
    }
}

#[gpui::test]
fn a_free_side_keeps_its_dwell_while_the_arrow_moves(cx: &mut TestAppContext) {
    let mut desk = desktop(cx);
    desk.unfold();
    let at = (1355, 120);
    desk.move_to(at);
    desk.bench.wait(100);
    insert(&mut desk);
    desk.bench.wait(90);
    desk.down(at);
    desk.carry((1375, 120));
    desk.up();
    assert_eq!(desk.bench.host.sizes.take(), [SizeChange::Page(
        "a".into(), PanelSize { width: 840.0, height: 320.0 }
    )]);
}

fn swipe(desk: &mut Desktop<'_>, dx: f32) {
    let (left, top, _, _) = desk.bench.sides(super::NAME).unwrap();
    desk.bench.cx.simulate_event(ScrollEvent {
        position: point(px(left as f32 + 4.0), px(top as f32 + 120.0)),
        delta: ScrollDelta::Pixels(point(px(dx), px(0.0))),
        ..ScrollEvent::default()
    });
    desk.bench.redraw();
}

#[gpui::test]
fn page_shortcuts_and_swipes_leave_the_dragged_page_in_place(cx: &mut TestAppContext) {
    let mut desk = desktop(cx);
    desk.unfold();
    let at = (565, 120);
    desk.move_to(at);
    desk.bench.wait(200);
    desk.down(at);
    desk.carry((545, 120));
    swipe(&mut desk, -96.0);
    assert_eq!(desk.bench.active().as_deref(), Some("a"));
    for key in ["alt-2", "right", "left", "ctrl-tab", "ctrl-shift-tab"] {
        desk.bench.keys(key);
        assert_eq!(desk.bench.active().as_deref(), Some("a"), "{key}");
    }
    desk.bench.host.takes_escape.set(true);
    desk.bench.keys("escape");
    assert_eq!(desk.bench.host.escapes.take(), ["a"]);
    assert!(desk.bench.host.sizes.borrow().is_empty());
    desk.up();
    assert_eq!(desk.bench.host.sizes.take(), [SizeChange::Page(
        "a".into(), PanelSize { width: 840.0, height: 320.0 }
    )]);
    desk.bench.keys("ctrl-tab");
    assert_eq!(desk.bench.active().as_deref(), Some("b"));
}

#[gpui::test]
fn swipes_on_either_side_of_a_grip_do_not_add_up(cx: &mut TestAppContext) {
    let mut desk = desktop(cx);
    desk.unfold();
    let at = (960, 315);
    swipe(&mut desk, -55.0);
    desk.down(at);
    desk.carry((980, 315));
    swipe(&mut desk, -55.0);
    assert_eq!(desk.bench.active().as_deref(), Some("a"));
    desk.carry(at);
    desk.up();
    assert!(desk.bench.host.sizes.borrow().is_empty());
    swipe(&mut desk, -40.0);
    assert_eq!(desk.bench.active().as_deref(), Some("a"));
    swipe(&mut desk, -45.0);
    assert_eq!(desk.bench.active().as_deref(), Some("b"));
}

#[gpui::test]
fn a_floating_panel_pulled_from_above_keeps_its_bottom_and_remembers_its_new_place(cx: &mut TestAppContext) {
    let mut desk = desktop_with(cx, IslandSettings::default(), Some(Position::at(550, 300)));
    desk.unfold();
    let before = desk.shown();
    let at = (before.0 as i32 + 100, before.1 as i32 + 4);
    desk.move_to(at);
    desk.bench.wait(250);
    desk.down(at);
    desk.carry((at.0, at.1 - 60));
    let during = desk.shown();
    assert_eq!((during.1, during.3), (before.1 - 60.0, before.3));
    assert!(desk.told().is_empty());
    desk.up();
    assert_eq!(desk.shown(), during);
    assert_eq!(desk.told().last().copied().flatten().map(|position| position.y), Some(240));
    assert_eq!(desk.bench.host.sizes.take().len(), 1);

    let corner = (during.2 as i32 - 4, during.1 as i32 + 4);
    desk.down(corner);
    desk.carry((corner.0 + 40, corner.1 + 40));
    desk.up();
    let after = desk.shown();
    assert_eq!((after.1, after.3), (during.1 + 40.0, during.3));
    assert_eq!(after.2 - after.0, during.2 - during.0 + 80.0);
}

#[gpui::test]
fn a_panel_at_the_top_edge_has_no_grip_above(cx: &mut TestAppContext) {
    let mut desk = desktop(cx);
    desk.unfold();
    let shown = desk.shown();
    let at = (shown.0 as i32 + 4, shown.1 as i32 + 4);
    desk.move_to(at);
    desk.bench.wait(100);
    desk.down((shown.0 as i32 + 16, shown.1 as i32 + 4));
    assert!(!desk.bench.ask(|island, _, _| island.resizing()));
    desk.up();
}

#[gpui::test]
fn a_panel_opened_by_hover_stays_and_can_be_pulled_from_just_outside(cx: &mut TestAppContext) {
    let mut desk = desktop(cx);
    desk.bench.ask(|island, window, cx| island.unfold(app_shell_core::open::session::OpenedBy::Hover, window, cx));
    desk.bench.wait(1_000);
    let shown = desk.shown();
    let middle = (shown.1 + 90.0) as i32;
    desk.move_to((shown.2 as i32 - 100, middle));
    let at = (shown.2 as i32 + 8, middle);
    desk.move_to(at);
    desk.bench.wait(1_000);
    assert_eq!(desk.bench.face(), crate::Face::Panel);
    desk.down(at);
    desk.carry((at.0 + 20, at.1));
    desk.up();
    assert_eq!(desk.shown().2 - desk.shown().0, shown.2 - shown.0 + 40.0);
    desk.move_to((at.0 + 60, middle));
    desk.bench.wait(1_000);
    assert_eq!(desk.bench.face(), crate::Face::Bar);
}
