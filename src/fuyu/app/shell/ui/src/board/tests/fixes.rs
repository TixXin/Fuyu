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
    assert!(bench.shows("The d"));
    assert_eq!(add_expanded(&mut bench), Some(true));
    bench.cx.simulate_click(right_edge, Modifiers::default());
    bench.wait(500);
    assert!(!bench.shows("The d"));
    assert_eq!(add_expanded(&mut bench), Some(false));

    bench.ask(|board, cx| board.set_room(size(380.0, 250.0), cx));
    bench.keys("space");
    bench.press("Add widget");
    assert!(bench.shows("The d"));
    bench.press("Undo");
    assert!(!bench.shows("The d"));
    assert_eq!(add_expanded(&mut bench), Some(false));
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

#[gpui::test]
fn dismissing_menu_on_card_button_does_not_act_and_mid_drag_menu_clamps_new_page(
    cx: &mut TestAppContext,
) {
    let mut bench = bench(cx, THREE);
    bench.edit();
    bench.deeds();
    let first = bench.middle("The a, 1 of 3, 2 by 1");
    bench
        .cx
        .simulate_mouse_down(first, MouseButton::Right, Modifiers::default());
    bench
        .cx
        .simulate_mouse_up(first, MouseButton::Right, Modifiers::default());
    bench.redraw();
    assert!(bench.ask(|board, cx| board.menu().unwrap().read(cx).is_open()));

    let remove_b = bench.middle("Remove: The b");
    bench.down(remove_b);
    bench.up(remove_b);
    assert!(!bench.ask(|board, cx| board.menu().unwrap().read(cx).is_open()));
    assert_eq!(bench.order(), "abc");
    assert!(bench.saved().is_empty());

    bench.down(remove_b);
    bench.up(remove_b);
    assert_eq!(bench.order(), "ac");

    let first = bench.middle("The a, 1 of 2, 2 by 1");
    let away = first + point(px(160.0), px(0.0));
    bench.down(first);
    bench.drag_to(away);
    bench.wheel(120.0);
    assert_eq!(bench.page(), 1);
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
    bench.up(away);
    bench.keys("escape");
    assert_eq!(bench.page(), 0);
    assert_eq!(bench.ask(|board, _| board.showing.len()), 2);
}

#[gpui::test]
fn open_board_menu_stops_unmodified_horizontal_swipes_from_bubbling(cx: &mut TestAppContext) {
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
            Theme::new(&app_kit::Spec {
                lang: Lang::En,
                ..Default::default()
            }),
            cx,
        );
    });
    let bubbled = std::rc::Rc::new(std::cell::Cell::new(0));
    let seen = std::rc::Rc::clone(&bubbled);
    let (_, view) = cx.add_window_view(move |window, cx| {
        let host = std::rc::Rc::new(super::Told::default());
        let board = cx.new(|cx| {
            let mut board = crate::board::Board::new(host, layout(THREE), window, cx);
            board.set_room(size(760.0, 250.0), cx);
            board.set_kinds(["a", "b", "c"].map(|name| super::kind(name, &["m"])).into(), cx);
            board.edit(true, cx);
            board
        });
        Outer { board, bubbled: seen }
    });
    view.simulate_resize(size(px(1000.0), px(700.0)));
    view.run_until_parked();
    view.update(|window, _| window.refresh());
    view.simulate_mouse_down(
        point(px(740.0), px(10.0)),
        MouseButton::Right,
        Modifiers::default(),
    );
    view.simulate_mouse_up(
        point(px(740.0), px(10.0)),
        MouseButton::Right,
        Modifiers::default(),
    );
    view.run_until_parked();
    view.update(|window, _| window.refresh());

    let swipe = gpui::ScrollEvent {
        position: point(px(300.0), px(100.0)),
        delta: gpui::ScrollDelta::Pixels(point(px(-120.0), px(0.0))),
        ..gpui::ScrollEvent::default()
    };
    view.simulate_event(swipe);
    view.run_until_parked();
    assert_eq!(bubbled.get(), 0);

    let modified = gpui::ScrollEvent {
        position: point(px(300.0), px(100.0)),
        delta: gpui::ScrollDelta::Pixels(point(px(-120.0), px(0.0))),
        modifiers: Modifiers {
            alt: true,
            ..Modifiers::default()
        },
        ..gpui::ScrollEvent::default()
    };
    view.simulate_event(modified);
    view.run_until_parked();
    assert_eq!(bubbled.get(), 1);
}
