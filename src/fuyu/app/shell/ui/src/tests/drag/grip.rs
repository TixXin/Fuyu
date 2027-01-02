use app_shell_core::{bar::room::WidthMode, pages::size::PanelSize, settings::{BarResize, IslandSettings}};
use app_shell_native::Row;
use gpui::{Modifiers, MouseButton, MouseDownEvent, MouseUpEvent, ScrollDelta, ScrollEvent, TestAppContext, point, px};

use super::{Desktop, Edge, Position, desktop, desktop_with};
use crate::{SizeChange, tests::banner::{answers, approval}};

fn arrow(desk: &mut Desktop<'_>, label: &str, outward: i32) -> (i32, i32) {
    let (x, y) = desk.window();
    let (left, top, right, bottom) = desk.bench.sides(label).expect("page arrow");
    ((x + (left + right) / 2.0).round() as i32 + 4 * outward, (y + (top + bottom) / 2.0).round() as i32)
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
        let mut desk = desktop_with(cx, crate::tests::plain(), position);
        desk.unfold();
        if position.is_some() {
            insert(&mut desk);
            desk.bench.wait(600);
        }
        let old = arrow(&mut desk, label, sign);
        desk.move_to(old);
        desk.bench.wait(200);
        if position.is_some() {
            desk.bench.ask(|island, window, cx| island.withdraw("a", "long", window, cx));
        } else {
            insert(&mut desk);
        }
        desk.bench.wait(600);
        let new = arrow(&mut desk, label, sign);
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
    let mut desk = desktop_with(cx, crate::tests::plain(), Some(Position::at(550, 300)));
    desk.unfold();
    desk.told();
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

fn pointed(desk: &mut Desktop<'_>, at: (i32, i32), alt: bool) {
    let position = desk.inside(at);
    let modifiers = gpui::Modifiers { alt, ..gpui::Modifiers::default() };
    desk.bench.cx.simulate_mouse_move(position, None, modifiers);
    desk.bench.redraw();
}

#[gpui::test]
fn the_closed_island_is_widened_from_just_outside_and_stays_closed(cx: &mut TestAppContext) {
    let mut desk = desktop(cx);
    let shown = desk.shown();
    let at = (shown.2 as i32 + 6, shown.1 as i32 + 16);
    desk.move_to(at);
    desk.bench.wait(1_000);
    assert_eq!(desk.bench.face(), crate::Face::Bar);
    desk.down(at);
    desk.carry((at.0 + 120, at.1));
    desk.up();
    assert_eq!(desk.bench.face(), crate::Face::Bar);
    let sizes = desk.bench.host.sizes.take();
    let [SizeChange::BarWidth { mode, fixed, extra, percent, target: Some(width) }] = sizes.as_slice() else {
        panic!("{sizes:?}");
    };
    assert_eq!((*mode, *fixed, *extra, *percent), (WidthMode::Auto, 480.0, 0.0, 85.0));
    assert_eq!(*width, (shown.2 - shown.0 + 240.0).round());
}

#[gpui::test]
fn holding_alt_keeps_hover_from_opening_until_it_is_let_go(cx: &mut TestAppContext) {
    let mut desk = desktop(cx);
    let shown = desk.shown();
    let middle = (((shown.0 + shown.2) / 2.0) as i32, shown.1 as i32 + 16);
    pointed(&mut desk, middle, true);
    desk.bench.wait(1_000);
    assert_eq!(desk.bench.face(), crate::Face::Bar);
    pointed(&mut desk, (middle.0 + 1, middle.1), false);
    desk.bench.wait(1_000);
    assert_eq!(desk.bench.face(), crate::Face::Panel);
}

#[gpui::test]
fn the_menu_of_the_closed_island_hides_an_item_and_fits_the_width(cx: &mut TestAppContext) {
    let mut desk = desktop(cx);
    desk.bench.ask(|island, _, cx| island.set_trail(vec![super::trail("a", None)], cx));
    let picked = |desk: &mut Desktop<'_>, row: &'static str| desk.bench.ask(|island, _, cx| island.menu_picked(row, cx));
    assert!(!picked(&mut desk, "desktop|1|lock"));
    assert!(picked(&mut desk, "island-bar|show|a"));
    assert!(picked(&mut desk, "island-bar|fit"));
    assert!(picked(&mut desk, "island-bar|fit"));
    let sizes = desk.bench.host.sizes.take();
    let [
        SizeChange::BarItems(items),
        SizeChange::BarWidth { mode: WidthMode::Auto, fixed: 480.0, extra: 0.0, percent: 85.0, target: Some(width) },
        SizeChange::BarWidth { mode: WidthMode::Fixed, fixed, extra: 0.0, percent: 85.0, target: None },
    ] = sizes.as_slice() else {
        panic!("{sizes:?}");
    };
    assert_eq!(fixed, width);
    assert!(items.iter().any(|item| item.id == "a" && item.hidden));
}

#[gpui::test]
fn bar_width_choices_keep_their_starting_settings_and_revert_conflicting_previews(cx: &mut TestAppContext) {
    let mut initial = crate::tests::plain();
    initial.bar_mode = WidthMode::Fixed;
    initial.bar_fixed_width = 260.0;
    initial.bar_width_extra = 16.0;
    initial.bar_strip_percent = 90.0;
    initial.bar_resize = BarResize::Hover;
    let saved = IslandSettings { bar_fixed_width: 480.0, ..initial.clone() };
    let expected = |target| SizeChange::BarWidth {
        mode: WidthMode::Fixed,
        fixed: 260.0,
        extra: 16.0,
        percent: 90.0,
        target,
    };

    let mut desk = desktop_with(cx, initial.clone(), None);
    let reset = |desk: &mut Desktop<'_>| {
        desk.bench.ask(|island, _, cx| island.set_settings(initial.clone(), cx));
        desk.bench.wait(600);
        let shown = desk.shown();
        assert_eq!((shown.2 - shown.0).round(), 260.0);
        shown
    };

    let shown = reset(&mut desk);
    let grip = (shown.2 as i32 - 4, shown.1 as i32 + 16);
    desk.down(grip);
    desk.carry((grip.0 + 20, grip.1));
    desk.up();
    assert_eq!(desk.bench.host.sizes.take(), [expected(Some(300.0))]);
    desk.bench.wait(600);
    assert_eq!((desk.shown().2 - desk.shown().0).round(), 300.0);
    assert!(desk.bench.says("300"));

    let shown = reset(&mut desk);
    let grip = (shown.2 as i32 - 4, shown.1 as i32 + 16);
    desk.down(grip);
    desk.carry((grip.0 + 10, grip.1));
    desk.bench.ask(|island, _, cx| island.set_settings(saved.clone(), cx));
    desk.carry((grip.0 + 20, grip.1));
    desk.up();
    assert_eq!(desk.bench.host.sizes.take(), [expected(Some(300.0))]);
    desk.bench.wait(200);
    assert!(desk.bench.says("300"));
    desk.bench.ask(|island, _, cx| island.set_settings(saved.clone(), cx));
    desk.bench.wait(600);
    assert_eq!((desk.shown().2 - desk.shown().0).round(), 480.0);
    assert_eq!(desk.bench.ask(|island, _, _| island.settings().bar_fixed_width), 480.0);
    assert!(!desk.bench.says("300"));

    let shown = reset(&mut desk);
    let grip = (shown.2 as i32 - 4, shown.1 as i32 + 16);
    desk.down(grip);
    desk.carry((grip.0 + 20, grip.1));
    desk.carry((grip.0 - 60, grip.1));
    desk.up();
    assert_eq!(desk.bench.host.sizes.take(), [expected(None)]);
    assert_eq!(desk.bench.ask(|island, _, _| island.settings().bar_fixed_width), 260.0);
    desk.bench.ask(|island, _, cx| island.set_settings(saved.clone(), cx));
    desk.bench.wait(600);
    assert_eq!((desk.shown().2 - desk.shown().0).round(), 480.0);
    assert!(!desk.bench.says("跟着内容"));

    let shown = reset(&mut desk);
    let at = desk.inside((shown.2 as i32 - 4, shown.1 as i32 + 16));
    desk.bench.cx.simulate_event(MouseDownEvent {
        position: at,
        modifiers: Modifiers::default(),
        button: MouseButton::Left,
        click_count: 2,
        first_mouse: false,
    });
    desk.bench.redraw();
    desk.up();
    assert_eq!(desk.bench.host.sizes.take(), [expected(None)]);
    desk.bench.ask(|island, _, cx| island.set_settings(saved.clone(), cx));
    desk.bench.wait(600);
    assert_eq!((desk.shown().2 - desk.shown().0).round(), 480.0);

    let shown = reset(&mut desk);
    let middle = desk.inside((((shown.0 + shown.2) / 2.0) as i32, shown.1 as i32 + 16));
    desk.bench.cx.simulate_event(MouseDownEvent {
        position: middle,
        modifiers: Modifiers::default(),
        button: MouseButton::Right,
        click_count: 1,
        first_mouse: false,
    });
    desk.bench.cx.simulate_event(MouseUpEvent {
        position: middle,
        modifiers: Modifiers::default(),
        button: MouseButton::Right,
        click_count: 1,
    });
    desk.bench.redraw();
    let menus = desk.bench.host.menus.take();
    let command = menus.last().unwrap().iter().find_map(|row| match row {
        Row::Command { id, label, .. } if label == "宽度跟着内容" => Some(id.clone()),
        _ => None,
    }).unwrap();
    assert!(desk.bench.ask(|island, _, cx| island.menu_picked(&command, cx)));
    assert_eq!(desk.bench.host.sizes.take(), [expected(None)]);
    desk.bench.ask(|island, _, cx| island.set_settings(saved, cx));
    desk.bench.wait(600);
    assert_eq!((desk.shown().2 - desk.shown().0).round(), 480.0);
}
