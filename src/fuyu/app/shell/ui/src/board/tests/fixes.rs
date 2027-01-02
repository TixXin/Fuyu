use app_kit::{Lang, Theme};
use app_shell_core::board::layout::{Layout, Setting};
use gpui::{Modifiers, MouseButton, Role, TestAppContext, point, px, size};

use super::{Bench, bench, layout};

const THREE: &[(&str, &str)] = &[("a", "m"), ("b", "m"), ("c", "m")];

fn city(layout: &mut Layout, id: &str, name: &str, revision: u64) {
    let at = layout.index(id).unwrap();
    layout.items[at].settings = [("city".into(), Setting::Text(name.into()))].into();
    layout.items[at].revision = revision;
}

#[gpui::test]
fn deferred_change_keeps_same_turn_settings_and_drops_replaced_layout(cx: &mut TestAppContext) {
    let mut bench = bench(cx, THREE);
    bench.edit();
    bench.deeds();
    let board = bench.board.clone();
    let mut expected = None;
    bench.cx.update(|_, cx| {
        board.update(cx, |board, cx| {
            board.next_size("1", cx);
            let mut updated = board.layout().clone();
            city(&mut updated, "1", "Paris", 1);
            expected = Some(updated.clone());
            board.set_layout(updated, cx);
        });
    });
    bench.redraw();
    assert_eq!(bench.saved(), [expected.unwrap()]);

    bench.cx.update(|_, cx| {
        board.update(cx, |board, cx| {
            board.next_size("1", cx);
            board.set_layout(layout(&[("b", "s")]), cx);
        });
    });
    bench.redraw();
    assert!(bench.saved().is_empty());
    assert_eq!(bench.order(), "b");
}

#[gpui::test]
fn add_button_tracks_its_real_bounds_and_only_marks_expanded_for_add_menu(
    cx: &mut TestAppContext,
) {
    let mut bench = bench(cx, THREE);
    bench.cx.update(|_, cx| {
        Theme::new(&app_kit::Spec {
            lang: Lang::En,
            font_scale: 1.25,
            ..Default::default()
        })
        .install(cx);
    });
    bench.edit();
    bench.cx.simulate_mouse_down(
        point(px(740.0), px(10.0)),
        MouseButton::Right,
        Modifiers::default(),
    );
    bench.cx.simulate_mouse_up(
        point(px(740.0), px(10.0)),
        MouseButton::Right,
        Modifiers::default(),
    );
    bench.redraw();
    let add_expanded = |bench: &mut Bench<'_>| {
        bench
            .nodes()
            .into_iter()
            .find(|node| node.role() == Role::Button && node.label() == Some("Add widget"))
            .and_then(|node| node.is_expanded())
    };
    assert_ne!(add_expanded(&mut bench), Some(true));
    bench.keys("escape");

    let scale = bench.cx.update(|window, _| f64::from(window.scale_factor()));
    let right_edge = bench
        .nodes()
        .into_iter()
        .find(|node| node.role() == Role::Button && node.label() == Some("Add widget"))
        .and_then(|node| node.bounds())
        .map(|bounds| {
            point(
                px((bounds.x1 / scale - 4.0) as f32),
                px(((bounds.y0 + bounds.y1) / 2.0 / scale) as f32),
            )
        })
        .unwrap();
    assert!(right_edge.x > px(100.0));
    bench.cx.simulate_click(right_edge, Modifiers::default());
    bench.wait(500);
    assert!(bench.shows("The a"));
    assert_eq!(add_expanded(&mut bench), Some(true));
    bench.cx.simulate_click(right_edge, Modifiers::default());
    bench.wait(500);
    assert!(!bench.shows("The a"));

    bench.ask(|board, cx| board.set_room(size(380.0, 250.0), cx));
    bench.keys("space");
    bench.press("Add widget");
    assert!(bench.shows("The a"));
    bench.press("Undo");
    assert!(!bench.shows("The a"));
}

#[gpui::test]
fn hole_filled_card_disables_move_later_button_when_nudge_cannot_move_it(
    cx: &mut TestAppContext,
) {
    let mut bench = bench(cx, &[("a", "m"), ("b", "l"), ("c", "m")]);
    bench.ask(|board, cx| board.set_room(size(524.0, 250.0), cx));
    bench.edit();
    let later = bench
        .nodes()
        .into_iter()
        .find(|node| node.role() == Role::Button && node.label() == Some("Move later: The b"))
        .unwrap();
    assert!(later.is_disabled());
}
