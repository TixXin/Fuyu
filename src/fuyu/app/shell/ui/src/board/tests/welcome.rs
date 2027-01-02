use std::{cell::RefCell, rc::Rc};

use gpui::TestAppContext;

use super::bench;
use crate::board::welcome::{Action, Inventory, Stage, Welcome};

#[gpui::test]
fn starting_failure_and_no_plugins_have_different_next_steps(cx: &mut TestAppContext) {
    let mut bench = bench(cx, &[]);
    let actions = Rc::new(RefCell::new(Vec::new()));
    let sent = actions.clone();
    bench.ask(|board, cx| {
        board.on_welcome(move |action| sent.borrow_mut().push(action));
        board.set_kinds(Vec::new(), cx);
    });
    assert!(bench.shows("Starting Fuyu"));
    assert!(!bench.shows("Add plugins to Fuyu"));
    bench.ask(|board, cx| board.welcome(Welcome::Failed, cx));
    assert!(bench.shows("Plugins could not start"));
    bench.press("Troubleshoot");
    bench.ask(|board, cx| {
        board.inventory(Inventory::None, false, cx);
        board.welcome(Welcome::Hello, cx);
    });
    bench.press("Browse plugins");
    bench.press("Install from file");
    bench.press("Start empty");
    assert_eq!(*actions.borrow(), [Action::Trouble, Action::Market, Action::File, Action::Empty]);
    bench.ask(|board, cx| board.welcome(Welcome::Idle, cx));
    assert!(bench.shows("Add plugins to Fuyu"));
    assert!(!bench.shows("Install from file"));
    bench.press("Open guide");
    assert_eq!(actions.borrow().last(), Some(&Action::Guide));
}

#[gpui::test]
fn disabled_plugins_no_widgets_and_a_cleared_home_are_distinct(cx: &mut TestAppContext) {
    let mut bench = bench(cx, &[]);
    bench.ask(|board, cx| {
        board.on_welcome(|_| {});
        board.set_kinds(Vec::new(), cx);
        board.inventory(Inventory::Disabled, false, cx);
        board.welcome(Welcome::Idle, cx);
    });
    assert!(bench.shows("All plugins are off") && bench.shows("Manage plugins") && !bench.shows("Install from file"));
    bench.ask(|board, cx| board.inventory(Inventory::Active, false, cx));
    assert!(bench.shows("Add widgets to Home") && bench.shows("Browse plugins") && bench.shows("Open guide"));
    assert!(!bench.shows("Install from file"));
    bench.ask(|board, cx| board.inventory(Inventory::None, true, cx));
    assert!(bench.shows("Home is empty") && !bench.shows("Open guide"));
    assert!(bench.saved().is_empty());
}

#[gpui::test]
fn offline_progress_stays_visible_after_the_first_widget_arrives(cx: &mut TestAppContext) {
    let mut bench = bench(cx, &[("a", "s")]);
    bench.ask(|board, cx| {
        board.on_welcome(|_| {});
        board.inventory(Inventory::Active, false, cx);
        board.welcome(Welcome::Pending {
            stage: Stage::Offline,
            names: vec!["First".to_owned(), "Second".to_owned()],
            total: 3,
            details: false,
        }, cx);
    });
    assert!(bench.shows("2 of 3 plugins left"));
    assert!(bench.shows("Retry") && bench.shows("Install from file"));
    bench.ask(|board, cx| board.welcome(Welcome::Idle, cx));
    assert!(!bench.shows("Retry"));
    assert_eq!(bench.order(), "a");
}

#[gpui::test]
fn above_board_card_fits_multi_page_dots_and_keeps_long_press_aligned(cx: &mut TestAppContext) {
    let items = &[("a", "l"), ("b", "l"), ("c", "l"), ("d", "l")];
    let mut bench = bench(cx, items);
    bench.ask(|board, cx| {
        board.set_room(gpui::size(760.0, 280.0), cx);
        board.on_welcome(|_| {});
        board.inventory(Inventory::Active, false, cx);
        board.welcome(Welcome::Changes(vec!["Faster board".to_owned()]), cx);
    });
    assert!(bench.shows("What’s new"));
    let scale = bench.cx.update(|window, _| f64::from(window.scale_factor()));
    let dots_bottom = bench
        .nodes()
        .into_iter()
        .find(|node| node.label() == Some("Page 2 of 2"))
        .and_then(|node| node.bounds())
        .map(|bounds| bounds.y1 / scale)
        .unwrap();
    assert!(dots_bottom <= 280.5, "dots clipped below room: {dots_bottom}");
    assert!(bench.ask(|board, _| board.above > 0.0 && board.deepest() > 0.0));
    let before_origin = bench.ask(|board, _| f64::from(f32::from(board.origin.y)));
    let wheel_on_board = |bench: &mut super::Bench, down: f32| {
        bench.cx.simulate_event(gpui::ScrollEvent {
            position: gpui::point(gpui::px(300.0), gpui::px((before_origin + 40.0) as f32)),
            delta: gpui::ScrollDelta::Pixels(gpui::point(gpui::px(0.0), gpui::px(-down))),
            ..gpui::ScrollEvent::default()
        });
        bench.wait(1000);
    };
    wheel_on_board(&mut bench, 60.0);
    assert!(bench.ask(|board, _| board.down > 0.0 && board.page() == 0));
    wheel_on_board(&mut bench, 400.0);
    wheel_on_board(&mut bench, 120.0);
    assert_eq!(bench.page(), 1);
    bench.ask(|board, cx| board.turn_to(0, cx));
    let press_at = gpui::point(gpui::px(120.0), gpui::px((before_origin + 40.0) as f32));
    bench.down(press_at);
    bench.wait(510);
    let (after_origin, float_top) = bench.ask(|board, _| {
        let float = board.float().unwrap();
        (f64::from(f32::from(board.origin.y)), float.top)
    });
    assert!(after_origin < before_origin - 40.0);
    assert!((after_origin + float_top - before_origin).abs() < 2.0);
}

#[gpui::test]
fn full_screen_welcome_clears_showing_pieces_until_the_board_returns(cx: &mut TestAppContext) {
    let mut bench = bench(cx, &[("a", "s"), ("b", "s")]);
    assert_eq!(bench.showing().unwrap().len(), 2);
    bench.ask(|board, cx| {
        board.on_welcome(|_| {});
        board.inventory(Inventory::Active, false, cx);
        board.welcome(Welcome::Failed, cx);
    });
    assert_eq!(bench.showing(), Some(Vec::new()));
    bench.ask(|board, cx| board.welcome(Welcome::Idle, cx));
    assert_eq!(bench.showing().unwrap().len(), 2);
}

#[gpui::test]
fn dismissing_above_board_card_clamps_page_and_refreshes_showing_pieces(cx: &mut TestAppContext) {
    let mut bench = bench(cx, &[("a", "s"); 12]);
    bench.ask(|board, cx| board.set_room(gpui::size(760.0, 280.0), cx));
    assert_eq!(bench.ask(|board, _| board.showing.len()), 12);
    bench.deeds();
    bench.ask(|board, cx| {
        board.on_welcome(|_| {});
        board.inventory(Inventory::Active, false, cx);
        board.welcome(Welcome::Changes(vec!["Faster board".to_owned()]), cx);
    });
    assert_eq!(bench.showing().unwrap().len(), 6);
    assert_eq!(bench.ask(|board, _| board.pages()), 2);
    bench.ask(|board, cx| board.turn_to(1, cx));
    assert_eq!(bench.page(), 1);

    bench.deeds();
    bench.ask(|board, cx| board.welcome(Welcome::Idle, cx));
    assert_eq!(bench.page(), 0);
    assert_eq!(bench.showing().unwrap().len(), 12);

    bench.deeds();
    bench.ask(|board, cx| {
        board.on_welcome(|_| {});
        board.welcome(Welcome::Starting, cx);
    });
    assert_eq!(bench.showing(), Some(Vec::new()));
}
