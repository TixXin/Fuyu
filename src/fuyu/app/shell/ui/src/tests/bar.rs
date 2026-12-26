use app_shell_core::{
    bar::{
        items::{Placement, Zone},
        lanes::Side,
        room::WidthMode,
    },
    place::Notch,
    settings::{BarTextAlign, IslandSettings},
};
use gpui::TestAppContext;

use super::{Bench, bench_with, trail};
use crate::TrailEntry;

const WIDE: f64 = 600.0;

fn wide() -> IslandSettings {
    IslandSettings {
        bar_mode: WidthMode::Fixed,
        bar_fixed_width: WIDE,
        ..IslandSettings::default()
    }
}

fn silent(key: &'static str) -> TrailEntry {
    TrailEntry {
        text: "".into(),
        ..trail(key, None)
    }
}

fn only_words(key: &'static str) -> TrailEntry {
    TrailEntry {
        icon: None,
        ..trail(key, None)
    }
}

fn at(bench: &mut Bench<'_>, label: &str) -> (f64, f64) {
    let (left, _, right, _) = bench.sides(label).unwrap_or_else(|| panic!("no {label}"));
    (left, right)
}

fn width(bench: &mut Bench<'_>, label: &str) -> f64 {
    let (left, right) = at(bench, label);
    right - left
}

fn put(bench: &mut Bench<'_>, trail: Vec<TrailEntry>) {
    bench.ask(|island, _, cx| island.set_trail(trail, cx));
    bench.wait(1_000);
}

fn change(bench: &mut Bench<'_>, settings: IslandSettings) {
    bench.ask(|island, _, cx| island.set_settings(settings, cx));
    bench.wait(1_000);
}

#[gpui::test]
fn without_words_icons_stay_and_what_has_only_words_takes_no_room(cx: &mut TestAppContext) {
    let mut bench = bench_with(cx, IslandSettings::default());
    put(&mut bench, vec![trail("a", None), only_words("b")]);
    let (island, item) = (width(&mut bench, "浮屿"), width(&mut bench, "trail a：some words"));
    assert!(bench.shows("trail b：some words"));
    let quiet = IslandSettings {
        shows_text: false,
        ..IslandSettings::default()
    };
    change(&mut bench, quiet);
    assert!(bench.shows("trail a：some words") && !bench.shows("trail b：some words"));
    assert!(width(&mut bench, "trail a：some words") < item / 2.0);
    assert!(width(&mut bench, "浮屿") < island);
    put(&mut bench, vec![only_words("b")]);
    let alone = width(&mut bench, "浮屿");
    put(&mut bench, Vec::new());
    assert_eq!(width(&mut bench, "浮屿"), alone);
}

#[gpui::test]
fn the_name_stands_before_the_words_and_goes_with_them(cx: &mut TestAppContext) {
    let mut bench = bench_with(cx, IslandSettings::default());
    put(&mut bench, vec![trail("a", None)]);
    let plain = width(&mut bench, "浮屿");
    let named = IslandSettings {
        shows_name: true,
        ..IslandSettings::default()
    };
    change(&mut bench, named.clone());
    let (island, item) = (at(&mut bench, "浮屿"), at(&mut bench, "trail a：some words"));
    assert!(island.1 - island.0 > plain + 20.0);
    assert!(item.0 - island.0 > 14.0 + 20.0);
    let quiet = IslandSettings {
        shows_text: false,
        ..named.clone()
    };
    change(&mut bench, quiet.clone());
    let with = at(&mut bench, "浮屿");
    let nameless = IslandSettings {
        shows_name: false,
        ..quiet
    };
    change(&mut bench, nameless);
    assert_eq!(at(&mut bench, "浮屿"), with);
    change(&mut bench, named);
    bench.ask(|island, _, cx| island.set_notch(Some(Notch::real(200.0, 32.0)), cx));
    bench.wait(1_000);
    let with = [
        at(&mut bench, "浮屿"),
        at(&mut bench, "trail a：some words"),
    ];
    change(&mut bench, IslandSettings::default());
    let without = [
        at(&mut bench, "浮屿"),
        at(&mut bench, "trail a：some words"),
    ];
    assert_eq!(with, without);
}

#[gpui::test]
fn words_start_right_behind_what_is_on_the_left(cx: &mut TestAppContext) {
    let mut bench = bench_with(cx, wide());
    put(
        &mut bench,
        vec![silent("a"), trail("b", None), silent("c"), trail("d", None)],
    );
    let island = at(&mut bench, "浮屿");
    let (first, second) = (
        at(&mut bench, "trail b：some words"),
        at(&mut bench, "trail d：some words"),
    );
    assert!((first.0 - island.0 - 14.0).abs() < 1.0);
    assert!((second.0 - first.1 - 10.0).abs() < 1.0);
    let (one, other) = (at(&mut bench, "trail a"), at(&mut bench, "trail c"));
    assert!((island.1 - other.1 - 14.0).abs() < 1.0);
    assert!((other.0 - one.1 - 10.0).abs() < 1.0);

    let left = TrailEntry {
        side: Side::Left,
        rank: 9,
        ..silent("z")
    };
    put(&mut bench, vec![trail("b", None), silent("c"), left]);
    let (mark, words) = (
        at(&mut bench, "trail z"),
        at(&mut bench, "trail b：some words"),
    );
    assert!((mark.0 - island.0 - 14.0).abs() < 1.0);
    assert!((words.0 - mark.1 - 10.0).abs() < 1.0);

    let asked = TrailEntry {
        side: Side::Left,
        ..trail("y", None)
    };
    put(&mut bench, vec![trail("b", None), asked]);
    let (asked, words) = (
        at(&mut bench, "trail y：some words"),
        at(&mut bench, "trail b：some words"),
    );
    assert!(asked.0 < words.0);

    let chosen = IslandSettings {
        bar_items: vec![Placement::new("b", Zone::Right)],
        ..wide()
    };
    change(&mut bench, chosen);
    assert!(at(&mut bench, "trail b：some words").0 > island.0 + WIDE / 2.0);
}

#[gpui::test]
fn many_words_still_leave_room_for_the_rest(cx: &mut TestAppContext) {
    let mut bench = bench_with(cx, IslandSettings::default());
    let keys = ["1", "2", "3", "4", "5", "6", "7"];
    let mut items = vec![silent("a")];
    items.extend(keys.map(|key| trail(key, None)));
    put(&mut bench, items);
    let island = at(&mut bench, "浮屿");
    let shown = keys
        .iter()
        .filter(|key| bench.shows(&format!("trail {key}：some words")))
        .count();
    assert!(shown > 0 && shown < keys.len());
    assert!(bench.shows(&format!("还有 {} 项没放下", keys.len() - shown)));
    let icon = at(&mut bench, "trail a");
    assert!(icon.0 > island.0 && icon.1 < island.1);
}

#[gpui::test]
fn words_stay_in_their_wing_beside_a_notch(cx: &mut TestAppContext) {
    let mut bench = bench_with(cx, IslandSettings::default());
    bench.ask(|island, _, cx| island.set_notch(Some(Notch::real(200.0, 32.0)), cx));
    put(&mut bench, vec![trail("b", None)]);
    let (left, right) = at(&mut bench, "浮屿");
    assert!(at(&mut bench, "trail b：some words").0 > (left + right) / 2.0);
}

#[gpui::test]
fn words_in_the_middle_stand_between_the_rest(cx: &mut TestAppContext) {
    let mut bench = bench_with(cx, wide());
    let items = || vec![silent("a"), trail("b", None), silent("c")];
    put(&mut bench, items());
    let before = at(&mut bench, "trail b：some words");
    let centered = IslandSettings {
        text_align: BarTextAlign::Center,
        ..wide()
    };
    change(&mut bench, centered.clone());
    let (island, words) = (at(&mut bench, "浮屿"), at(&mut bench, "trail b：some words"));
    let (first, last) = (at(&mut bench, "trail a"), at(&mut bench, "trail c"));
    assert!(words.0 > before.0 && words.1 < first.0 && first.1 < last.0);
    let room = (island.0 + 14.0, first.0 - 10.0);
    assert!(((words.0 - room.0) - (room.1 - words.1)).abs() < 1.0);

    let on_the_left = IslandSettings {
        bar_items: vec![Placement::new("a", Zone::Left)],
        ..centered.clone()
    };
    change(&mut bench, on_the_left);
    let (first, words, last) = (
        at(&mut bench, "trail a"),
        at(&mut bench, "trail b：some words"),
        at(&mut bench, "trail c"),
    );
    assert!(((words.0 - first.1) - (last.0 - words.1)).abs() < 1.0);

    let chosen = IslandSettings {
        bar_items: vec![Placement::new("b", Zone::Right)],
        ..centered
    };
    change(&mut bench, chosen);
    let (words, last) = (at(&mut bench, "trail b：some words"), at(&mut bench, "trail c"));
    let island = at(&mut bench, "浮屿");
    assert!((island.1 - words.1.max(last.1) - 14.0).abs() < 1.0);
    assert!(words.0.min(last.0) > island.0 + WIDE / 2.0);
}

#[gpui::test]
fn what_a_plugin_put_in_the_middle_keeps_its_place(cx: &mut TestAppContext) {
    let mut bench = bench_with(cx, wide());
    let middle = || TrailEntry {
        center: true,
        ..trail("m", None)
    };
    put(&mut bench, vec![middle(), trail("b", None)]);
    let mut looks = Vec::new();
    for text_align in [BarTextAlign::Left, BarTextAlign::Center] {
        let settings = IslandSettings {
            text_align,
            ..wide()
        };
        change(&mut bench, settings);
        let (island, middle) = (at(&mut bench, "浮屿"), at(&mut bench, "trail m：some words"));
        let words = at(&mut bench, "trail b：some words");
        assert!(((middle.0 + middle.1) - (island.0 + island.1)).abs() < 2.0);
        assert!((words.0 - island.0 - 14.0).abs() < 1.0);
        looks.push((middle, words));
    }
    assert_eq!(looks[0], looks[1]);
}
