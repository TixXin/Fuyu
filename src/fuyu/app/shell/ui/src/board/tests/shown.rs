use app_kit::Lang;
use app_shell_core::board::size::WidgetSize;
use gpui::{TestAppContext, size};

use super::{Bench, bench, kind, layout};
use crate::{
    board::{BoardDeed, Word},
    host::Standing,
};

fn ids(bench: &mut Bench) -> Option<Vec<String>> {
    let showing = bench.showing()?;
    Some(showing.iter().map(|piece| piece.id.to_string()).collect())
}

const TWO_PAGES: &[(&str, &str)] = &[("a", "w"), ("b", "w"), ("c", "m"), ("d", "l"), ("e", "l")];

#[gpui::test]
fn the_outside_is_told_which_widgets_show_and_how_big_they_are(cx: &mut TestAppContext) {
    let mut bench = bench(cx, &[("a", "s"), ("b", "l")]);
    let showing = bench.showing().unwrap();
    let rooms: Vec<_> = showing
        .iter()
        .map(|piece| (piece.widget_size, piece.room))
        .collect();
    let expected = [
        (WidgetSize::S, size(96.0, 98.0)),
        (WidgetSize::L, size(224.0, 226.0)),
    ];
    assert_eq!(rooms, expected);
    assert_eq!(showing[0].scale, 1.0);
    bench.redraw();
    assert_eq!(bench.showing(), None);
}

#[gpui::test]
fn only_the_page_in_view_shows_and_a_hidden_board_shows_nothing(cx: &mut TestAppContext) {
    let mut bench = bench(cx, TWO_PAGES);
    assert_eq!(ids(&mut bench).unwrap(), ["1", "2", "3"]);
    assert!(bench.shows("The c, 3 of 5, 2 by 1") && !bench.shows("The d, 4 of 5, 2 by 2"));
    bench.press("Page 2 of 2");
    assert_eq!(ids(&mut bench).unwrap(), ["4", "5"]);
    bench.ask(|board, cx| board.set_shown(false, cx));
    assert_eq!(ids(&mut bench).unwrap(), [""; 0]);
    bench.ask(|board, cx| board.set_shown(true, cx));
    assert_eq!(ids(&mut bench).unwrap(), ["4", "5"]);
}

#[gpui::test]
fn a_widget_whose_plugin_is_away_keeps_its_place_and_is_not_asked_for(cx: &mut TestAppContext) {
    let mut bench = bench(cx, &[("a", "m"), ("gone", "m"), ("b", "m")]);
    assert_eq!(ids(&mut bench).unwrap(), ["1", "3"]);
    assert!(bench.shows("gone, 2 of 3, 2 by 1"));
    assert_eq!(bench.order(), "agoneb");
    let every = ["s", "m", "l", "w"];
    let kinds = ["a", "gone", "b"].map(|name| kind(name, &every));
    bench.ask(|board, cx| board.set_kinds(kinds.into(), cx));
    assert_eq!(ids(&mut bench).unwrap(), ["1", "2", "3"]);
    assert!(bench.saved().is_empty());
}

#[gpui::test]
fn a_stuck_widget_offers_to_start_its_plugin_again(cx: &mut TestAppContext) {
    let mut bench = bench(cx, &[("a", "m"), ("b", "m")]);
    let stuck = super::WidgetKind {
        standing: Standing::Stuck,
        ..kind("a", &["m"])
    };
    bench.ask(|board, cx| board.set_kinds(vec![stuck, kind("b", &["m"])], cx));
    assert_eq!(ids(&mut bench).unwrap(), ["2"]);
    bench.press("Retry");
    let retry = BoardDeed::Retry {
        plugin: "maker".into(),
    };
    assert!(bench.deeds().contains(&retry));
}

#[gpui::test]
fn the_wheel_and_the_page_keys_turn_pages_and_stop_at_the_ends(cx: &mut TestAppContext) {
    let mut bench = bench(cx, TWO_PAGES);
    bench.wheel(120.0);
    assert_eq!(bench.page(), 1);
    bench.wheel(120.0);
    assert_eq!(bench.page(), 1);
    bench.wheel(-120.0);
    assert_eq!(bench.page(), 0);
    bench.edit();
    bench.keys("pagedown");
    assert_eq!((bench.page(), bench.here().as_deref()), (1, Some("d")));
    bench.keys("pagedown pageup pageup");
    assert_eq!(bench.page(), 0);
}

#[gpui::test]
fn the_pages_shrink_with_the_layout_given_from_outside(cx: &mut TestAppContext) {
    let mut bench = bench(cx, TWO_PAGES);
    bench.ask(|board, cx| board.turn_to(1, cx));
    bench.ask(|board, cx| board.set_layout(layout(&[("a", "s")]), cx));
    assert_eq!(bench.page(), 0);
    assert!(bench.saved().is_empty());
}

#[gpui::test]
fn plugins_can_be_pressed_until_the_layout_is_being_edited(cx: &mut TestAppContext) {
    let mut bench = bench(cx, &[("a", "m")]);
    let at = bench.middle("inside 1");
    bench.press("inside 1");
    assert_eq!(bench.presses(), ["1"]);
    bench.edit();
    bench.cx.simulate_click(at, gpui::Modifiers::default());
    bench.redraw();
    assert!(bench.presses().is_empty());
}

#[gpui::test]
fn an_empty_board_says_so_and_adds_its_first_widget(cx: &mut TestAppContext) {
    let mut bench = bench(cx, &[]);
    assert!(bench.shows("No widgets yet"));
    bench.press("Add widget");
    bench.press("The b");
    assert_eq!(bench.order(), "b");
    assert_eq!(bench.sizes(), "m");
    assert!(!bench.shows("No widgets yet"));
}

#[gpui::test]
fn a_board_with_no_plugins_to_add_from_offers_nothing_to_press(cx: &mut TestAppContext) {
    let mut bench = bench(cx, &[]);
    bench.ask(|board, cx| board.set_kinds(Vec::new(), cx));
    assert!(bench.shows("No widgets yet") && !bench.shows("Add widget"));
}

#[test]
fn every_word_is_there_in_both_languages() {
    for word in Word::ALL {
        assert!(!word.text(Lang::Zh).is_ascii(), "{word:?}");
        assert!(word.text(Lang::En).is_ascii(), "{word:?}");
    }
}
