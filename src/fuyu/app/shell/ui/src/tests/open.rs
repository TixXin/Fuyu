use app_shell_core::{
    open::{collapse::CollapseMode, session::OpenedBy},
    settings::IslandSettings,
};
use gpui::{Pixels, Point, TestAppContext, point, px};

use super::{AWAY, BAR, Bench, bench, bench_with, notice, page, trail};
use crate::{Deed, Face, PageEntry};

#[gpui::test]
fn hovering_opens_the_island_and_leaving_closes_it(cx: &mut TestAppContext) {
    let mut bench = bench(cx);
    assert_eq!(bench.face(), Face::Bar);
    bench.move_to(BAR);
    bench.wait(1_000);
    assert_eq!(bench.face(), Face::Panel);
    assert!(bench.shows("inside a"));
    bench.move_to(AWAY);
    bench.wait(1_000);
    assert_eq!(bench.face(), Face::Bar);
    assert!(!bench.shows("inside a"));
}

#[gpui::test]
fn the_words_stay_where_they_are_while_the_shell_grows_and_shrinks(cx: &mut TestAppContext) {
    let mut bench = bench(cx);
    bench.ask(|island, window, cx| island.unfold(OpenedBy::Click, window, cx));
    let mut seen = Vec::new();
    for _ in 0..40 {
        bench.wait(16);
        seen.extend(bench.label_left("inside a"));
    }
    bench.ask(|island, window, cx| island.fold(window, cx));
    for _ in 0..10 {
        bench.wait(8);
        seen.extend(bench.label_left("inside a"));
    }
    assert!(seen.len() > 40);
    assert!(seen.iter().all(|left| *left == seen[0]), "{seen:?}");
}

#[gpui::test]
fn a_delay_is_waited_out_and_leaving_early_cancels_it(cx: &mut TestAppContext) {
    let settings = IslandSettings {
        open_delay_ms: 300.0,
        ..IslandSettings::default()
    };
    let mut bench = bench_with(cx, settings);
    bench.move_to(BAR);
    bench.wait(200);
    assert_eq!(bench.face(), Face::Bar);
    bench.move_to(AWAY);
    bench.wait(500);
    assert_eq!(bench.face(), Face::Bar);
    bench.move_to(BAR);
    bench.wait(300);
    bench.redraw();
    assert_eq!(bench.face(), Face::Panel);
}

#[gpui::test]
fn the_click_right_after_a_hover_open_keeps_it_open(cx: &mut TestAppContext) {
    let mut bench = bench(cx);
    let blank = point(px(500.0), px(25.0));
    bench.move_to(BAR);
    bench.wait(300);
    bench.click(blank);
    assert_eq!(bench.face(), Face::Panel);
    bench.click(blank);
    assert_eq!(bench.face(), Face::Bar);
}

#[gpui::test]
fn escape_and_a_press_outside_close_it(cx: &mut TestAppContext) {
    let mut bench = bench(cx);
    for by_key in [true, false] {
        bench.ask(|island, window, cx| island.unfold(OpenedBy::Shortcut, window, cx));
        bench.wait(1_000);
        assert_eq!(bench.face(), Face::Panel);
        if by_key {
            bench.keys("escape");
        } else {
            bench.ask(|island, window, cx| island.pressed_outside(window, cx));
        }
        bench.wait(1_000);
        assert_eq!(bench.face(), Face::Bar);
    }
}

#[gpui::test]
fn closing_by_hand_only_shows_a_button_and_ignores_the_rest(cx: &mut TestAppContext) {
    let settings = IslandSettings {
        collapse: CollapseMode::Manual,
        ..IslandSettings::default()
    };
    let mut bench = bench_with(cx, settings);
    bench.move_to(BAR);
    bench.wait(1_000);
    bench.move_to(AWAY);
    bench.ask(|island, window, cx| island.pressed_outside(window, cx));
    bench.wait(1_000);
    assert_eq!(bench.face(), Face::Panel);
    bench.press("收起");
    bench.wait(1_000);
    assert_eq!(bench.face(), Face::Bar);
}

#[gpui::test]
fn an_item_on_the_bar_opens_the_page_it_belongs_to(cx: &mut TestAppContext) {
    let settings = IslandSettings {
        open_delay_ms: 900.0,
        ..IslandSettings::default()
    };
    let mut bench = bench_with(cx, settings);
    bench.ask(|island, _, cx| {
        island.set_trail(vec![trail("x", Some("b")), trail("y", None)], cx);
    });
    bench.wait(500);
    bench.press("trail y：some words");
    assert_eq!(bench.face(), Face::Bar);
    bench.press("trail x：some words");
    assert_eq!(bench.active().as_deref(), Some("b"));
    let pressed = |key: &'static str| Deed::TrailPressed { key: key.into() };
    let deeds = bench.deeds();
    assert!(deeds.contains(&pressed("x")) && deeds.contains(&pressed("y")));
}

#[gpui::test]
fn a_key_press_does_not_look_like_the_pointer_leaving(cx: &mut TestAppContext) {
    let mut bench = bench(cx);
    bench.move_to(BAR);
    bench.wait(1_000);
    bench.keys("right");
    bench.wait(1_000);
    assert_eq!(bench.face(), Face::Panel);
}

#[gpui::test]
fn a_page_that_is_smaller_does_not_push_the_pointer_out(cx: &mut TestAppContext) {
    const LOW: Point<Pixels> = point(px(500.0), px(390.0));
    let mut bench = bench(cx);
    let tall = PageEntry {
        height: Some(412.0),
        ..page("a")
    };
    bench.ask(|island, window, cx| {
        island.set_pages(vec![tall, page("b")], cx);
        island.unfold(OpenedBy::Hover, window, cx);
    });
    bench.wait(1_000);
    bench.move_to(LOW);
    bench.ask(|island, window, cx| island.go("b", window, cx));
    bench.wait(1_000);
    assert!(bench.ask(|island, _, _| island.panel_size().height) < 390.0);
    bench.move_to(point(px(505.0), px(385.0)));
    bench.wait(1_000);
    assert_eq!(bench.face(), Face::Panel);
    assert!(!bench.ask(|island, _, _| island.covers((500.0, 390.0))));
    bench.move_to(point(px(500.0), px(450.0)));
    bench.wait(1_000);
    assert_eq!(bench.face(), Face::Bar);
}

#[gpui::test]
fn hiding_the_window_counts_as_leaving(cx: &mut TestAppContext) {
    let mut bench = bench(cx);
    bench.move_to(BAR);
    bench.wait(1_000);
    bench.ask(|island, window, cx| {
        island.show(false, window, cx);
        island.show(false, window, cx);
    });
    bench.wait(1_000);
    assert_eq!(bench.face(), Face::Bar);
    bench.move_to(point(px(505.0), px(12.0)));
    bench.wait(1_000);
    assert_eq!(bench.face(), Face::Panel);
}

#[gpui::test]
fn an_island_hidden_while_open_or_with_a_card_is_at_rest_when_shown_again(cx: &mut TestAppContext) {
    let mut bench = bench(cx);
    bench.ask(|island, window, cx| island.unfold(OpenedBy::Click, window, cx));
    bench.wait(1_000);
    assert!(bench.shows("inside a"));
    let height = |bench: &mut Bench<'_>| bench.ask(|island, _, _| island.covers((500.0, 100.0)));
    assert!(height(&mut bench));
    bench.ask(|island, window, cx| {
        island.show(false, window, cx);
        island.fold(window, cx);
        island.show(true, window, cx);
    });
    assert!(!height(&mut bench) && !bench.shows("inside a"));
    assert_eq!(bench.face(), Face::Bar);

    bench.ask(|island, window, cx| island.notify_user(notice("a", "1"), window, cx));
    bench.wait(1_000);
    assert!(bench.shows("go 1"));
    bench.ask(|island, window, cx| {
        island.show(false, window, cx);
        island.dismiss("a", "1", window, cx);
        island.show(true, window, cx);
    });
    assert!(!bench.shows("go 1"));
    assert_eq!(bench.face(), Face::Bar);
}

#[gpui::test]
fn a_page_can_ask_to_stay_open(cx: &mut TestAppContext) {
    let mut bench = bench(cx);
    bench.ask(|island, _, cx| island.hold_page("a", true, cx));
    bench.move_to(BAR);
    bench.wait(1_000);
    bench.move_to(AWAY);
    bench.wait(1_000);
    assert_eq!(bench.face(), Face::Panel);
    bench.press("收起");
    bench.wait(1_000);
    assert_eq!(bench.face(), Face::Bar);
}

#[gpui::test]
fn reopening_cancels_the_temporary_islands_pending_return(cx: &mut TestAppContext) {
    let mut bench = bench(cx);
    bench.ask(|island, window, cx| {
        island.temporary(true, window, cx);
        island.unfold(OpenedBy::Click, window, cx);
        island.fold(window, cx);
    });
    bench.wait(9_000);
    bench.ask(|island, window, cx| island.unfold(OpenedBy::Click, window, cx));
    bench.wait(2_000);
    assert_eq!(bench.host.visits_ended.get(), 0);
    bench.ask(|island, window, cx| island.fold(window, cx));
    bench.wait(10_000);
    assert_eq!(bench.host.visits_ended.get(), 1);
}
