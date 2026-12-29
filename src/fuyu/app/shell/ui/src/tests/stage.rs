use app_kit::Lang;
use app_shell_core::{motion::shape::Shape, open::session::OpenedBy, settings::IslandSettings};
use gpui::TestAppContext;

use super::{bench, bench_with, page, trail};
use crate::{PageEntry, Word, outline::outline};

#[test]
fn every_word_is_there_in_both_languages() {
    for word in Word::ALL {
        assert!(!word.text(Lang::Zh).is_ascii(), "{word:?}");
        assert!(word.text(Lang::En).is_ascii(), "{word:?}");
    }
}

#[test]
fn the_outline_has_shoulders_at_the_top_edge_and_four_round_corners_elsewhere() {
    let shape = Shape {
        width: 200.0,
        height: 30.0,
        radius: 24.0,
    };
    let made = outline(shape, (400.0, 0.0), true, 4.0);
    assert_eq!((made.left, made.top, made.width), (400.0, 0.0, 200.0));
    assert!(made.bottom_radius + made.shoulder <= made.height);
    let floats = outline(shape, (30.0, 90.0), false, 4.0);
    assert_eq!((floats.left, floats.top), (30.0, 90.0));
    assert_eq!((floats.top_radius, floats.bottom_radius), (15.0, 15.0));
    assert_eq!(floats.shoulder, 0.0);
}

#[gpui::test]
fn the_window_is_cut_to_what_is_drawn(cx: &mut TestAppContext) {
    let mut bench = bench(cx);
    bench.redraw();
    assert!(bench.ask(|island, _, _| island.covers((500.0, 10.0))));
    assert!(!bench.ask(|island, _, _| island.covers((500.0, 200.0))));
    bench.ask(|island, window, cx| island.unfold(OpenedBy::Click, window, cx));
    bench.wait(1_000);
    assert!(bench.ask(|island, _, _| island.covers((500.0, 200.0))));
    assert!(!bench.ask(|island, _, _| island.covers((50.0, 200.0))));
}

#[gpui::test]
fn the_panel_follows_the_height_a_page_asks_for_and_stays_on_the_screen(cx: &mut TestAppContext) {
    let mut bench = bench_with(cx, IslandSettings::default());
    let tall = |height| {
        vec![PageEntry {
            height: Some(height),
            ..page("a")
        }]
    };
    bench.ask(|island, window, cx| {
        island.set_pages(tall(412.0), cx);
        island.unfold(OpenedBy::Click, window, cx);
    });
    assert_eq!(bench.ask(|island, _, _| island.panel_size().height), 412.0);
    bench.ask(|island, _, cx| island.set_pages(tall(4_000.0), cx));
    assert_eq!(bench.ask(|island, _, _| island.panel_size().height), 668.0);
}

#[gpui::test]
fn what_does_not_fit_on_the_bar_is_counted(cx: &mut TestAppContext) {
    const KEYS: [&str; 9] = ["1", "2", "3", "4", "5", "6", "7", "8", "9"];
    let mut bench = bench(cx);
    bench.ask(|island, _, cx| {
        island.set_trail(KEYS.map(|key| trail(key, None)).to_vec(), cx);
    });
    let shown = KEYS
        .iter()
        .filter(|key| bench.shows(&format!("trail {key}：some words")))
        .count();
    assert!(shown > 0 && shown < KEYS.len());
    assert!(bench.shows(&format!("还有 {} 项没放下", KEYS.len() - shown)));
}
