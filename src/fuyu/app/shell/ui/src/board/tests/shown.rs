use app_kit::Lang;
use app_shell_core::board::size::WidgetSize;
use gpui::{IntoElement, TestAppContext, point, px, size};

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
    assert!(bench.shows("Retry"));
    bench.edit();
    assert!(!bench.shows("Retry"));
    assert!(bench.nodes().iter().any(|node| {
        node.label() == Some("The a, 1 of 2, 2 by 1")
            && node.description() == Some("Not responding")
    }));
    let at = bench.middle("The a, 1 of 2, 2 by 1");
    let to = at + point(px(120.0), px(0.0));
    bench.down(at);
    bench.drag_to(to);
    assert!(!bench.shows("Retry"));
    bench.keys("escape");
    bench.up(to);
    assert!(!bench.shows("Retry"));
    bench.press("Done");
    bench.press("Retry");
    let retry = BoardDeed::Retry {
        plugin: "maker".into(),
    };
    assert!(bench.deeds().contains(&retry));
}

#[gpui::test]
fn only_the_failed_plugin_can_retry_even_when_titles_match(cx: &mut TestAppContext) {
    let initial = [("a", "s"), ("a", "s"), ("gone", "s")];
    let mut bench = bench(cx, &initial);
    let mut items = layout(&initial);
    items.add("other", "a", WidgetSize::S).unwrap();
    let mut other = kind("a", &["s"]);
    other.plugin = "other".into();
    other.standing = Standing::Stuck;
    bench.ask(|board, cx| {
        board.set_room(size(760.0, 286.0), cx);
        board.set_layout(items, cx);
        board.set_kinds(vec![kind("a", &["s"]), other.clone()], cx);
    });
    assert_eq!(ids(&mut bench).unwrap(), ["1", "2"]);
    bench.edit();
    assert!(bench.nodes().iter().any(|node| {
        node.label() == Some("gone, 3 of 4, 1 by 1")
            && node.description() == Some("Plugin missing or off")
    }));
    assert!(!bench.shows("Retry"));
    bench.keys("escape");
    assert_eq!(bench.showing(), None);
    for result in [Standing::Stuck, Standing::Ready] {
        bench.press("Retry");
        assert!(bench.deeds().contains(&BoardDeed::Retry {
            plugin: "other".into(),
        }));
        other.standing = Standing::Starting;
        bench.ask(|board, cx| board.set_kinds(vec![kind("a", &["s"]), other.clone()], cx));
        assert!(!bench.shows("Retry"));
        other.standing = result;
        bench.ask(|board, cx| board.set_kinds(vec![kind("a", &["s"]), other.clone()], cx));
    }
    assert!(!bench.shows("Retry"));
    assert_eq!(ids(&mut bench).unwrap(), ["1", "2", "4"]);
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
fn editing_takes_widget_buttons_out_of_the_keyboard_controls(cx: &mut TestAppContext) {
    struct WithButton;

    impl super::BoardHost for WithButton {
        fn widget(
            &self,
            _: &super::Piece,
            _: &mut gpui::Window,
            _: &mut gpui::App,
        ) -> gpui::AnyElement {
            app_kit::button::Button::new("action", "Widget action").into_any_element()
        }
    }

    let mut bench = bench(cx, &[("a", "m")]);
    bench.ask(|board, cx| {
        board.host = std::rc::Rc::new(WithButton);
        cx.notify();
    });
    let actionable = |bench: &mut Bench| {
        bench.nodes().iter().any(|node| {
            node.role() == gpui::Role::Button && node.label() == Some("Widget action")
        })
    };
    assert!(actionable(&mut bench));
    bench.edit();
    assert!(!actionable(&mut bench));
    assert!(bench.shows("Remove: The a"));
    bench.keys("escape");
    assert!(actionable(&mut bench));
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

const TALL_ONES: &[(&str, &str)] = &[("a", "l"), ("b", "l"), ("c", "l"), ("d", "l")];

fn low<'a>(cx: &'a mut TestAppContext) -> Bench<'a> {
    let mut bench = bench(cx, TALL_ONES);
    bench.ask(|board, cx| board.set_room(size(560.0, 160.0), cx));
    assert!(bench.showing().unwrap()[0].scale >= 0.85);
    bench
}

fn down(bench: &mut Bench) -> f64 {
    bench.ask(|board, _| board.down)
}

#[gpui::test]
fn a_low_board_scrolls_down_before_it_turns_the_page(cx: &mut TestAppContext) {
    let mut bench = low(cx);
    let first = bench.middle("inside 1");
    bench.wheel(40.0);
    assert_eq!((bench.page(), down(&mut bench)), (0, 40.0));
    assert!(bench.middle("inside 1").y < first.y);
    bench.wheel(400.0);
    let deepest = down(&mut bench);
    assert!(bench.page() == 0 && deepest > 40.0);
    bench.wheel(120.0);
    assert_eq!((bench.page(), down(&mut bench)), (1, 0.0));
    bench.wheel(-120.0);
    assert_eq!((bench.page(), down(&mut bench)), (0, deepest));
    bench.focus();
    bench.keys("pageup");
    assert_eq!((bench.page(), down(&mut bench)), (0, 0.0));
    bench.ask(|board, cx| board.set_room(size(560.0, 400.0), cx));
    bench.wheel(40.0);
    assert_eq!(down(&mut bench), 0.0);
}

#[gpui::test]
fn walking_a_low_board_brings_the_widget_into_view(cx: &mut TestAppContext) {
    let items = [("a", "l"), ("b", "s"), ("c", "s"), ("d", "s")];
    let mut bench = bench(cx, &items);
    bench.ask(|board, cx| board.set_room(size(560.0, 190.0), cx));
    bench.edit();
    bench.keys("right down");
    assert_eq!(bench.here().as_deref(), Some("c"));
    assert!(down(&mut bench) > 0.0);
    bench.keys("up");
    assert_eq!(down(&mut bench), 0.0);
}

#[gpui::test]
fn the_tools_below_scroll_a_barely_tall_board_instead_of_shrinking_it(cx: &mut TestAppContext) {
    let mut bench = bench(cx, &[("a", "l"), ("b", "s")]);
    bench.ask(|board, cx| board.set_room(size(560.0, 222.0), cx));
    assert_eq!(bench.ask(|board, _| board.deepest()), 0.0);
    bench.edit();
    let (scale, deepest) = bench.ask(|board, _| (board.grid().scale, board.deepest()));
    assert!(scale >= 0.85 && deepest > 0.0, "{scale} {deepest}");
}

#[gpui::test]
fn page_dots_support_keyboard_and_drag_turn_to_and_multi_page_push_status(
    cx: &mut TestAppContext,
) {
    let items = &[
        ("a", "l"),
        ("b", "l"),
        ("c", "l"),
        ("d", "l"),
        ("e", "l"),
        ("b", "l"),
        ("a", "l"),
    ];
    let mut bench = bench(cx, items);
    bench.press("Page 1 of 3");
    bench.keys("right");
    assert_eq!(bench.page(), 1);
    bench.keys("end");
    assert_eq!(bench.page(), 2);
    bench.keys("home");
    assert_eq!(bench.page(), 0);

    bench.edit();
    let first = bench.middle("The a, 1 of 7, 2 by 2");
    let away = point(px(900.0), px(60.0));
    bench.down(first);
    bench.drag_to(away);
    bench.ask(|board, cx| board.turn_to(1, cx));
    assert_eq!(bench.page(), 1);
    assert_eq!(bench.ask(|board, _| board.at.clone()).as_deref(), Some("1"));
    bench.up(away);
    assert_eq!(bench.page(), 1);

    bench.ask(|board, cx| {
        board.set_layout(layout(items), cx);
        board.turn_to(2, cx);
    });
    let seventh = bench.middle("The a, 7 of 7, 2 by 2");
    bench.down(seventh);
    bench.drag_to(point(px(300.0), px(60.0)));
    bench.keys("1");
    bench.drag_to(point(px(40.0), px(60.0)));
    let theme = bench.cx.update(|_, cx| app_kit::Theme::of(cx));
    let said = bench.ask(move |board, cx| {
        let scene = board.scene(cx);
        board.status(&scene, &theme)
    });
    assert!(said.contains("The c") && said.contains("page 2"), "{said}");
    assert!(!said.contains("The b"), "{said}");
    bench.keys("escape");
    bench.up(point(px(40.0), px(60.0)));
}

#[gpui::test]
fn reduced_motion_turns_pages_without_fade_delay(cx: &mut TestAppContext) {
    cx.update(|cx| cx.set_reduce_motion(true));
    let mut bench = bench(cx, TWO_PAGES);
    bench.edit();
    bench.deeds();
    bench.ask(|board, cx| board.turn_to(1, cx));
    bench.keys("delete");
    assert_eq!(bench.saved().len(), 1);
    assert_eq!(bench.order(), "abce");
}
