use app_shell_core::open::session::OpenedBy;
use gpui::{KeyDownEvent, Keystroke, TestAppContext};

use super::{Bench, bench, page};
use crate::Face;

fn opened(cx: &mut TestAppContext) -> Bench<'_> {
    let mut bench = bench(cx);
    bench.ask(|island, window, cx| island.unfold(OpenedBy::Click, window, cx));
    bench.wait(1_000);
    bench
}

fn hold(bench: &mut Bench<'_>) {
    bench.cx.simulate_event(KeyDownEvent {
        keystroke: Keystroke::parse("escape").expect("a key"),
        is_held: true,
        prefer_character_input: false,
    });
    bench.redraw();
}

#[gpui::test]
fn the_page_that_is_open_is_asked_before_escape_folds_the_island(cx: &mut TestAppContext) {
    let mut bench = opened(cx);
    bench.ask(|island, window, cx| island.go("b", window, cx));
    bench.wait(1_000);
    bench.host.takes_escape.set(true);
    bench.keys("escape");
    assert_eq!(bench.face(), Face::Panel);
    assert_eq!(bench.host.escapes.take(), ["b"]);
    bench.host.takes_escape.set(false);
    bench.keys("escape");
    assert_eq!(bench.face(), Face::Bar);
    assert_eq!(bench.host.escapes.take(), ["b"]);
}

#[gpui::test]
fn holding_escape_asks_once_and_leaves_the_island_open(cx: &mut TestAppContext) {
    let mut bench = opened(cx);
    bench.host.takes_escape.set(true);
    bench.keys("escape");
    bench.host.takes_escape.set(false);
    hold(&mut bench);
    hold(&mut bench);
    assert_eq!(bench.face(), Face::Panel);
    assert_eq!(bench.host.escapes.take(), ["a"]);
}

#[gpui::test]
fn a_folded_island_asks_no_page(cx: &mut TestAppContext) {
    let mut bench = opened(cx);
    bench.ask(|island, window, cx| island.fold(window, cx));
    bench.wait(1_000);
    bench.host.takes_escape.set(true);
    bench.keys("escape");
    assert_eq!(bench.face(), Face::Bar);
    assert!(bench.host.escapes.take().is_empty());
}

#[gpui::test]
fn a_box_with_words_is_emptied_before_the_page_is_asked(cx: &mut TestAppContext) {
    let mut bench = opened(cx);
    bench.ask(|island, window, cx| {
        island.set_pages(vec![page("a"), page("box")], cx);
        island.go("box", window, cx);
    });
    bench.wait(1_000);
    bench.keys("h i");
    bench.keys("escape");
    assert!(bench.host.escapes.take().is_empty());
    assert_eq!(bench.face(), Face::Panel);
    bench.keys("escape");
    assert_eq!(bench.host.escapes.take(), ["box"]);
    assert_eq!(bench.face(), Face::Bar);
}
