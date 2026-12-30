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
fn the_first_card_says_it_is_a_preview_and_leads_to_the_market(cx: &mut TestAppContext) {
    let mut bench = bench(cx, &[]);
    let actions = Rc::new(RefCell::new(Vec::new()));
    let sent = actions.clone();
    bench.ask(|board, cx| {
        board.on_welcome(move |action| sent.borrow_mut().push(action));
        board.set_kinds(Vec::new(), cx);
        board.inventory(Inventory::None, false, cx);
        board.welcome(Welcome::Fresh { tour: None }, cx);
    });
    assert!(bench.shows("Welcome to Fuyu"));
    bench.press("Browse plugins");
    assert_eq!(*actions.borrow(), [Action::Market]);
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
